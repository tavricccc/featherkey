"""Resume must never skip a case whose inputs or evidence differ, and a diagnostic run never reads as passed."""
import copy
import io
import json
import os
import pathlib
import tempfile
import unittest
import zipfile
from unittest.mock import Mock, patch

import diagnostic_progress as d
import diagnostic_reports as readers
import diagnostic_inputs as inputs
from release_evidence import sha256


class ProgressTests(unittest.TestCase):
    def test_resume_requires_matching_inputs_and_restores_only_needed_fixtures(self):
        def row(preset, name, case, requires=(), setup=()):
            return dict(preset=preset, name=name, command=["pwsh", "-CaseId", case], requires=list(requires),
                        setup=list(setup), cleanup=[], depends=[])

        x64, x86 = "windows-x64", "windows-x86"
        rows = [row(x64, "full.payload", "runtime-payload", setup=["RuntimePayload"]),
                row(x64, "full.keys", "english-keys", requires=["RuntimePayload"]),
                row(x64, "fast.infrastructure", "infrastructure"),
                row(x86, "release.smoke", "tsf-smoke-cold")]
        plan = dict(rows=rows, native=[
            dict(id="bootstrap", phase="Bootstrap", architecture="x64", tests=["fast.infrastructure"]),
            dict(id="x64-1", phase="Verify", architecture="x64", tests=["full.payload", "full.keys"]),
            dict(id="x86-1", phase="Verify", architecture="x86", tests=["release.smoke"])],
            core=[dict(id="core-1", tests=["learn_store_win", "engine_cap"])])
        def fingerprint(name):
            return dict(schema=inputs.CASE_SCHEMA, environment="verified", toolchain="verified",
                        product={}, harness={}, fixture={}, invocation=name)

        fingerprints = {"::".join(readers.key(row)): fingerprint(row["name"]) for row in rows}
        fingerprints.update({"core::" + name: fingerprint(name) for name in ("learn_store_win", "engine_cap")})
        progress = dict(source_run_id="12", warnings=[], passed=[
            dict(preset=preset, name=name, run_id="12", commit="a" * 40,
                 fingerprint=fingerprints[f"{preset}::{name}"], evidence_verified=True,
                 evidence={"report_sha256": "b" * 64})
            for preset, name in ((x64, "full.payload"), (x64, "fast.infrastructure"),
                                 (x86, "release.smoke"), ("core", "engine_cap"))])
        progress["passed"].append(dict(preset="core", name="learn_store_win", run_id="11", commit="c" * 40))
        with patch.object(d, "input_fingerprints", return_value=fingerprints):
            result = d.plan_resume(plan, progress, pathlib.Path.cwd())
        self.assertEqual([p["id"] for p in result["native"]], ["x64-1"])
        self.assertEqual(result["native"][0]["tests"], ["full.keys", "full.payload"])
        self.assertEqual(result["core"][0]["tests"], ["learn_store_win"])
        self.assertEqual([job["id"] for job in result["matrix"]], ["x64", "core-1"])
        self.assertEqual({readers.key(row) for row in progress["passed"]},
                         {(x64, "fast.infrastructure"), (x86, "release.smoke"), ("core", "engine_cap")})
        self.assertEqual(result["diagnostic_reuse"]["reasons"]["windows-x64::full.payload"][0]["reason"],
                         "fixture-required")




    def test_partial_release_results(self):
        commit = "a" * 40
        report = {"schema": 6, "commit": commit, "results": [
            {"preset": "windows-x64", "name": "a", "status": "passed"},
            {"preset": "windows-x64", "name": "b", "status": "failed"},
            {"preset": "windows-x64", "name": "c", "status": "not-run"},
            {"preset": "windows-x64", "name": "d", "status": "passed", "evidence_mode": "reused"},
            {"preset": "windows-x64", "name": "e", "status": "passed"}],
            "subcases": [{"parent": "e", "selected": True, "status": "failed"}]}
        core = {"schema": 6, "commit": commit, "run_id": "12", "results": [
            {"name": "core_a", "status": "passed", "executed": True},
            {"name": "core_b", "status": "failed", "executed": True}]}
        documents = [("verify-x64-1/report.json", report), ("core/core-1/receipt.json", core)]
        self.assertEqual({r["name"] for r in readers.extract_passes(documents, "12", commit)}, {"a", "core_a"})
        self.assertEqual(readers.extract_passes(documents, "12", "b" * 40), [])

    def test_conflicting_duplicate_is_not_skipped(self):
        commit = "a" * 40
        docs = [("verify-x64-1/report.json", {"schema": 6, "commit": commit, "results": [
            {"preset": "windows-x64", "name": "a", "status": status}]})
            for status in ("passed", "failed")]
        self.assertEqual(readers.extract_passes(docs, "12", commit), [])


    def test_archive_does_not_extract_files(self):
        data = io.BytesIO()
        with zipfile.ZipFile(data, "w") as archive:
            archive.writestr("../executable.exe", "ignored")
            archive.writestr("verify-x64-1/report.json", '{"schema":6}')
        self.assertEqual(list(readers.artifact_reports(data.getvalue())), [("verify-x64-1/report.json", {"schema": 6})])



    def test_missing_part_and_failure_keep_summary_red(self):
        commit = "a" * 40
        with tempfile.TemporaryDirectory() as tmp, patch.dict(os.environ, {
                "GITHUB_SHA": commit, "GITHUB_RUN_ID": "12", "GITHUB_RUN_ATTEMPT": "1",
                "JOB_RESULTS": "{}", "GITHUB_STEP_SUMMARY": ""}):
            root = pathlib.Path(tmp)
            control, reports, output = [root / n for n in ("control", "reports", "output")]
            current = control / "diagnostic-control-12-1"
            readers.write_json(control / "diagnostic-control-12-2/plan.json", {"source": {"commit": "future"}})
            readers.write_json(current / "plan.json", {"source": {"commit": commit, "run_id": "12"},
                "native": [{"id": "x64-1", "phase": "Verify", "architecture": "x64", "tests": ["a", "b", "c"]}],
                "core": [{"id": "core-1", "phase": "Core", "tests": ["core_a"]}]})
            readers.write_json(current / "prior.json", {"passed": [{"preset": "windows-x64", "name": "b",
                "run_id": "10", "commit": "b" * 40}]})
            readers.write_json(reports / "diagnostic-part-12-1-x64-1/verify-x64-1/report.json", {
                "schema": "diagnostic-1", "commit": commit, "status": "failed",
                "results": [{"preset": "windows-x64", "name": "a", "status": "failed"},
                            {"preset": "windows-x64", "name": "c", "status": "passed"}],
                "diagnostic_skipped": [{"preset": "windows-x64", "name": "b", "status": "prior-pass"}]})
            self.assertEqual(d.summarize(control, reports, output), 1)
            summary = readers.read_json(output / "diagnostic-summary.json")
            self.assertFalse(summary["release_acceptance"])
            self.assertEqual(summary["counts"], {"failed": 1, "prior-pass": 1, "passed": 1, "not-run": 1})


class FingerprintTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.root = pathlib.Path(__file__).resolve().parents[1]
        cls.git = inputs.GitInputs(cls.root)

    def setUp(self):
        env = {name: name for name in (*inputs.ENVIRONMENT, *inputs.TOOLCHAIN)}
        env["logical_processors"] = 4

        def row(name, case, arch="x64", harness=None, setup=(), requires=(), **fields):
            command = ["pwsh.exe", "-File", "D:/repo/scripts/ctest-case.ps1", "-CaseId", case, "-Architecture", arch]
            if harness:
                command += ["-HarnessPath", f"D:/repo/build/{harness}.exe"]
            return dict(preset=f"windows-{arch}", name=name, command=command, setup=list(setup),
                        requires=list(requires), cleanup=[], depends=[], timeout=90, **fields)

        self.plan = dict(validation_environment=env, rows=[
            row("fast.infrastructure", "infrastructure"),
            row("fast.prepare-core", "prepare-core", setup=["CoreOverlay"]),
            row("mixed.compile", "mixed-regression", setup=["MixedRegressionBinary"], requires=["CoreOverlay"]),
            row("mixed.case", "mixed-regression", requires=["MixedRegressionBinary"]),
            row("full.payload", "runtime-payload", setup=["RuntimePayload"]),
            row("full.english", "english-keys", harness="shanjie_english_keys", requires=["RuntimePayload"]),
            row("full.add-word", "add-word", harness="shanjie_add_word_popup", requires=["RuntimePayload"]),
            row("full.submission", "submission", harness="shanjie_submission", requires=["RuntimePayload"]),
            row("release.payload.x86", "runtime-payload", arch="x86", setup=["RuntimePayload"]),
            row("release.smoke.x86", "tsf-smoke-cold", arch="x86", harness="shanjie_tsf_smoke", requires=["RuntimePayload"]),
        ])
        self.plan["native"] = [
            dict(id=arch, architecture=arch, tests=[row["name"] for row in self.plan["rows"]
                                                     if row["preset"] == f"windows-{arch}"])
            for arch in ("x64", "x86")]
        self.plan["core"] = [dict(id="core-1", tests=["learn_store_win", "engine_cap"])]
        self.baseline = self.fingerprints()

    def fingerprints(self, edits=None, plan=None, source=None):
        original = source or self.git
        git = copy.copy(original)
        git.entries = {**original.entries, **(edits or {})}
        with patch.object(git, "text", side_effect=original.text):
            catalog, _, native, core, rows = inputs.fingerprint_catalog(git, plan or self.plan)
            return catalog, inputs.bind_cases(git, plan or self.plan, native, core, rows)


    def test_product_and_core_changes_affect_their_actual_build_consumers(self):
        _, cases = self.fingerprints({"windows/src/lib.rs": "100644 blob " + "a" * 40})
        self.assertIn("product-input-changed", {d["reason"] for d in d.fingerprint_differences(
            cases["windows-x86::release.smoke.x86"], self.baseline[1]["windows-x86::release.smoke.x86"])})
        self.assertEqual(cases["core::learn_store_win"], self.baseline[1]["core::learn_store_win"])
        _, cases = self.fingerprints({"upstream/shanjie/core/src/lib.rs": "100644 blob " + "b" * 40})
        self.assertNotEqual(cases["core::learn_store_win"]["product"], self.baseline[1]["core::learn_store_win"]["product"])




    def test_unknown_harness_and_fixture_cannot_be_reused(self):
        for field, value in (("command", ["-UnclassifiedDependency", "external.fixture"]), ("requires", ["Unknown"])):
            with self.subTest(field=field):
                plan = copy.deepcopy(self.plan)
                row = next(r for r in plan["rows"] if r["name"] == "full.english")
                if field == "command":
                    row[field].extend(value)
                else:
                    row[field] = value
                _, cases = self.fingerprints(plan=plan)
                self.assertIn("unknown_dependency", cases["windows-x64::full.english"])

    def test_history_rechecks_report_case_receipt_and_attempt(self):
        name, preset = "full.english", "windows-x64"
        commit, snapshot = "a" * 40, "b" * 32
        snapshot_hash = "c" * 64
        recipe = next(row for row in self.plan["rows"] if row["name"] == name)
        binding = self.baseline[1][f"{preset}::{name}"]
        path = f"diagnostic-{snapshot}/verify-x64-1/report.json"
        log_path = str(pathlib.PurePosixPath(path).with_name("junit.xml"))
        report = dict(schema="diagnostic-1", commit=commit, run_id="12", run_attempt=1, worktree_dirty=False,
                      release=dict(candidate_id=snapshot, snapshot_sha256=snapshot_hash), subcases=[],
                      results=[dict(name=name, preset=preset, status="passed", attempts=[
                          dict(status="passed", junit="D:/reports/junit.xml")])],
                      diagnostic_binaries=dict(runtime={"payload/x64/Featherkey.dll": "d" * 64},
                                               harnesses={name: "e" * 64}))
        data = {path: json.dumps(report).encode(),
                log_path: f'<testsuite><testcase name="{name}" status="run"/></testsuite>'.encode(),
                str(pathlib.PurePosixPath(path).with_name("ci-environment.json")):
                    json.dumps(self.plan["validation_environment"]).encode()}
        receipt = readers.case_receipt(report, name, preset, recipe, path, data.__getitem__)
        origin = dict(preset=preset, name=name, run_id="12", commit=commit, fingerprint=binding,
                      evidence=dict(artifact="diagnostic-part-12-1-x64", report=path,
                                    report_sha256=sha256(data[path]), run_attempt=1, snapshot_id=snapshot, **receipt))
        archive = d.HistoricalReports(Mock(), self.root)
        with patch.object(archive, "run", return_value=dict(head_sha=commit, run_attempt=1)), \
             patch.object(archive, "plan", return_value={
                 "rows": [recipe], "diagnostic_fingerprints": {f"{preset}::{name}": binding}}), \
             patch.object(archive, "member", side_effect=lambda _, __, member: data[member]):
            self.assertTrue(archive.verify(origin)["evidence_verified"])
            for field, value, error in (("case_receipt_sha256", "f" * 64, "receipt or binary"),
                                        ("report_sha256", "f" * 64, "report hash"),
                                        ("run_attempt", 2, "attempt differs")):
                with self.subTest(field=field), self.assertRaisesRegex(ValueError, error):
                    archive.verify(dict(origin, evidence=dict(origin["evidence"], **{field: value})))
            data[log_path] = f'<testsuite><testcase name="{name}" status="notrun"/></testsuite>'.encode()
            with self.assertRaisesRegex(ValueError, "JUnit"):
                archive.verify(origin)




if __name__ == "__main__":
    unittest.main()
