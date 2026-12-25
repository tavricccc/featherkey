"""Read-only historical progress and failure summaries, never release evidence."""
from __future__ import annotations

import argparse
import functools
import io
import json
import os
import pathlib
import re
import subprocess
import sys
import tarfile
import urllib.parse
import zipfile
from xml.etree import ElementTree

from diagnostic_inputs import (CASE_SCHEMA, GitInputs, bind_cases, case_environment,
                               core_invocation, fingerprint_catalog)
from diagnostic_reports import (CORE, MAX_ARTIFACT, MAX_REPORT, REPORT, artifact_reports, case_receipt,
                                extract_passes, key, progress_artifact, read_json, release_run,
                                run_artifacts, write_json)
from diagnostic_summary import summarize

SOURCE_ONLY = frozenset(("infrastructure", "upstream-data", "prepare-core", "shared-unit", "windows-unit"))
DATA_ONLY = frozenset(("dist-data", "mixed-regression"))
ENVIRONMENT = (
    "ImageOS", "ImageVersion", "os", "machine", "workspace", "native_toolchain", "rustc", "cargo",
    "cmake", "pwsh", "python_sha256", "pwsh_sha256", "git_sha256", "logical_processors", "system_dlls",
)
ENVIRONMENT_OPTIONS = ("RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "RUST_TEST_THREADS", "TZ", "LANG",
                       "test_environment", "dotnet_sdk")


def diagnostic_environment(env):
    from release_partitions import digest

    if any(not env.get(field) for field in ENVIRONMENT):
        return None
    return digest({field: env.get(field) for field in ENVIRONMENT + ENVIRONMENT_OPTIONS})


def input_fingerprints(root, plan, compiler_environments=None, *, revision="HEAD"):
    inputs = GitInputs(root, revision)
    catalog, builds, native, core, rows = fingerprint_catalog(inputs, plan)
    plan["diagnostic_catalog"] = catalog
    plan["diagnostic_builds"] = builds
    return bind_cases(inputs, plan, native, core, rows, compiler_environments)


def fingerprint_differences(current, historic):
    if current.get("unknown_dependency") or historic.get("unknown_dependency"):
        return [dict(reason="unknown-dependency", inputs=[
            current.get("unknown_dependency") or historic.get("unknown_dependency")])]
    changes = []
    for field, reason in (("product", "product-input-changed"), ("harness", "harness-changed"),
                          ("fixture", "fixture-changed"), ("invocation", "invocation-changed"),
                          ("environment", "environment-changed"), ("toolchain", "toolchain-changed")):
        old, new = historic.get(field), current.get(field)
        if old is None or new is None or old != new:
            changed = sorted(k for k in old.keys() | new.keys() if old.get(k) != new.get(k)) if (
                isinstance(old, dict) and isinstance(new, dict)) else [field]
            changes.append(dict(reason=reason, inputs=changed))
    return changes


def plan_resume(plan, progress, root, compiler_environments=None, *, revision="HEAD"):
    from release_partitions import core_partitions, declared_invocation, fixture_closure

    fingerprints = input_fingerprints(root, plan, compiler_environments, revision=revision)
    resume = bool(progress.get("source_run_id"))
    plan["diagnostic_fingerprints"] = fingerprints
    if not resume:
        return plan
    history = {key(row): row for row in progress["passed"]}
    prior = {}
    reasons = {}
    counts = dict(historical_passes=len(history), fingerprint_matches=0, fingerprint_mismatches=0,
                  missing_evidence=0, incompatible_environment=0, unknown_dependency=0)
    for case, current in fingerprints.items():
        identity = tuple(case.split("::", 1))
        historic = history.get(identity, {})
        recorded = historic.get("fingerprint", {})
        if current.get("unknown_dependency"):
            differences = fingerprint_differences(current, current)
            counts["unknown_dependency"] += 1
        elif not historic.get("evidence_verified") or recorded.get("schema") != CASE_SCHEMA:
            differences = [dict(reason="missing-evidence", inputs=[historic.get("evidence_error", "No verified historical pass")])]
            counts["missing_evidence"] += 1
        else:
            differences = fingerprint_differences(current, recorded)
            counts["fingerprint_matches" if not differences else "fingerprint_mismatches"] += 1
            counts["incompatible_environment"] += any(d["reason"] in ("environment-changed", "toolchain-changed")
                                                      for d in differences)
        if differences:
            reasons[case] = differences
        else:
            prior[identity] = historic

    active = []
    executed = set()
    rows = {key(row): row for row in plan["rows"]}
    for part in plan["native"]:
        preset = "windows-" + part["architecture"]
        pending = {name for name in part["tests"] if (preset, name) not in prior}
        if not pending:
            continue
        # Restore transitive explicit dependencies as well as CTest fixtures.
        while True:
            expanded = set(pending)
            fixtures = {f for name in pending for f in rows[preset, name]["requires"]}
            expanded.update(name for name in pending for name in rows[preset, name]["depends"])
            expanded.update(name for p, name in rows if p == preset and fixtures.intersection(
                rows[p, name]["setup"] + rows[p, name]["cleanup"]))
            if expanded == pending:
                break
            pending = expanded
        selected = dict(part, tests=sorted(pending))
        executed.update((preset, name) for name in fixture_closure(plan, selected))
        active.append(selected)
    core = core_partitions([name for part in plan["core"] for name in part["tests"] if ("core", name) not in prior])
    executed.update(("core", name) for part in core for name in part["tests"])
    plan["native"] = active
    plan["core"] = core
    plan["resume"] = True
    build = []
    for arch in ("x64", "x86"):
        preset = "windows-" + arch
        selected = [rows[p, name] for p, name in sorted(executed) if p == preset]
        if not selected:
            continue
        cases = {declared_invocation(row)["CaseId"] for row in selected}
        build.append(dict(id=arch, name=f"CTest {arch}", role="resume-native", phase="Verify", architecture=arch,
                          product=bool(cases - SOURCE_ONLY - DATA_ONLY),
                          ui=any(row["name"].startswith("release.ui.") for row in selected),
                          data=bool(cases - SOURCE_ONLY)))
    build.extend(dict(part, architecture="x64") for part in core)
    plan["matrix"] = build
    progress["passed"] = [row for identity, row in prior.items() if identity not in executed]
    for identity in executed & prior.keys():
        reasons["::".join(identity)] = [dict(reason="fixture-required", inputs=[identity[1]])]
    plan["diagnostic_reuse"] = dict(counts, needs_execution=len(executed),
                                    prior_pass=len(progress["passed"]), runners=len(build), reasons=reasons)
    return plan


class HistoricalReports:
    """Read only authenticated diagnostic reports from the originals of prior passes."""
    def __init__(self, api, root):
        self.api = api
        self.root = root

    @functools.cache
    def run(self, run_id):
        data = self.api.request("GET", f"/actions/runs/{run_id}")
        if not release_run(data) or str(data.get("id")) != str(run_id):
            raise ValueError("Origin is not a completed release run")
        return data

    @functools.cache
    def artifacts(self, run_id):
        return {item["name"]: item for item in run_artifacts(self.api, run_id)}

    @functools.cache
    def archive_bytes(self, run_id, name):
        from release_evidence import sha256

        item = self.artifacts(run_id)[name]
        if item.get("expired") or not 0 < item.get("size_in_bytes", 0) <= MAX_ARTIFACT:
            raise ValueError(f"Unavailable artifact {name}")
        data = self.api.download_artifact(item["id"], max_bytes=MAX_ARTIFACT)
        if not data or item.get("digest") != "sha256:" + sha256(data):
            raise ValueError(f"Missing or invalid artifact digest for {name}")
        return data

    @functools.cache
    def archive(self, run_id, name):
        return zipfile.ZipFile(io.BytesIO(self.archive_bytes(run_id, name)))

    @functools.cache
    def member(self, run_id, name, path):
        archive = self.archive(run_id, name)
        if archive.getinfo(path).file_size > MAX_REPORT:
            raise ValueError("Oversized diagnostic report")
        return archive.read(path)

    @functools.cache
    def plan(self, run_id, attempt, snapshot, commit):
        for number in range(attempt, 0, -1):
            name = f"diagnostic-control-{run_id}-{number}"
            if name not in self.artifacts(run_id):
                continue
            plan = json.loads(self.member(run_id, name, "plan.json"))
            source = plan["source"]
            if (source["commit"] == commit and str(source["run_id"]) == run_id
                    and str(source["run_attempt"]) == str(number) and source["snapshot_id"] == snapshot):
                return plan
        raise ValueError("Missing original control plan for this snapshot")

    @functools.cache
    def legacy_bindings(self, run_id, attempt, snapshot, commit):
        check = subprocess.run(["git", "-C", str(self.root), "cat-file", "-e", f"{commit}^{{commit}}"],
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        if check.returncode:
            subprocess.run(["git", "-C", str(self.root), "fetch", "--no-tags", "--no-recurse-submodules",
                            "--no-write-fetch-head", "--depth=1", "origin", commit],
                           env={**os.environ, "GIT_TERMINAL_PROMPT": "0"}, check=True)
        plan = self.plan(run_id, attempt, snapshot, commit).copy()
        return input_fingerprints(self.root, plan, revision=commit)

    def verify(self, candidate):
        from release_partitions import digest
        from release_evidence import sha256

        run_id, commit = candidate["run_id"], candidate["commit"]
        evidence = candidate["evidence"]
        attempt = int(evidence["run_attempt"])
        artifact, path, snapshot = evidence["artifact"], evidence["report"], evidence["snapshot_id"]
        run = self.run(run_id)
        if (run["head_sha"] != commit or not re.fullmatch(r"[0-9a-f]{40}", commit)
                or not 0 < attempt <= int(run["run_attempt"])
                or not artifact.startswith(f"diagnostic-part-{run_id}-{attempt}-")):
            raise ValueError("Origin commit, run or attempt differs")
        data = self.member(run_id, artifact, path)
        if sha256(data) != evidence["report_sha256"]:
            raise ValueError("Origin report hash differs")
        report = json.loads(data)
        if report.get("commit") != commit or report.get("schema") != "diagnostic-1":
            raise ValueError("Origin report source or schema differs")
        preset, name = key(candidate)
        if preset == "core":
            if not CORE.search(path) or (str(report["run_id"]), int(report["run_attempt"]), report["snapshot_id"]) != (
                    run_id, attempt, snapshot):
                raise ValueError("Core receipt run, attempt or snapshot differs")
            env, spec = report["environment"], None
        else:
            if not REPORT.search(path) or report["release"]["candidate_id"] != snapshot:
                raise ValueError("Native case snapshot differs")
            if report.get("run_id") and (str(report["run_id"]), int(report["run_attempt"])) != (run_id, attempt):
                raise ValueError("Native case run or attempt differs")
            env = json.loads(self.member(run_id, artifact, str(pathlib.PurePosixPath(path).with_name("ci-environment.json"))))
            spec = None
        plan = self.plan(run_id, attempt, snapshot, commit)
        case = f"{preset}::{name}"
        recorded = plan["diagnostic_fingerprints"][case]
        if recorded["sha256"] != digest({k: v for k, v in recorded.items() if k != "sha256"}):
            raise ValueError("Original plan fingerprint hash differs")
        if preset == "core":
            if not any(name in part["tests"] for part in plan["core"] if part["id"] == report["shard"]):
                raise ValueError("Core case did not belong to the recorded assignment")
        else:
            spec = next(row for row in plan["rows"] if key(row) == (preset, name))
        receipt = case_receipt(report, name, preset, spec, path,
                               functools.partial(self.member, run_id, artifact))
        if preset == "core":
            actual = next(row for row in report["results"] if row["name"] == name)
            if actual["arguments"] != core_invocation(name, env)["arguments"]:
                raise ValueError("Core execution arguments differ from the recorded suite")
        if recorded.get("schema") == CASE_SCHEMA or "case_receipt_sha256" in evidence:
            if any(evidence.get(field) != value for field, value in receipt.items()):
                raise ValueError("Per-test receipt or binary evidence differs")
        if recorded.get("schema") == CASE_SCHEMA:
            binding = recorded
            if preset != "core" and (str(report.get("run_id")), str(report.get("run_attempt"))) != (run_id, str(attempt)):
                raise ValueError("Missing native report run or attempt")
        else:
            if not recorded.get("environment") or recorded["environment"] != diagnostic_environment(env):
                raise ValueError("Legacy execution environment could not be verified")
            binding = self.legacy_bindings(run_id, int(plan["source"]["run_attempt"]), snapshot, commit)[case]
        if candidate["fingerprint"] not in (recorded, binding):
            raise ValueError("Carried fingerprint differs from the original plan")
        if any(not binding.get(field) or binding[field] != value for field, value in case_environment(env).items()):
            raise ValueError("Origin toolchain or environment differs from its plan")
        return dict(candidate, fingerprint=binding, evidence={**evidence, **receipt}, evidence_verified=True)


def resolve_resume_run(api, branch, current_run_id, requested=""):
    """Choose an explicit run or the latest completed same-branch run with reports.

    Metadata only here: prior() still validates and reads the actual historical
    results. Never use a build/snapshot artifact or an empty Plan failure as progress.
    """
    requested = requested.strip()
    if requested:
        if not re.fullmatch(r"[1-9][0-9]*", requested) or requested == str(current_run_id):
            raise ValueError("Resume requires a different, numeric previous run ID")
        if not release_run(api.request("GET", f"/actions/runs/{requested}")):
            raise ValueError("Resume source must be a completed release workflow in this repository")
        return requested
    if not branch:
        raise ValueError("Automatic resume requires the current branch")
    for page in range(1, 4):
        query = urllib.parse.urlencode({"branch": branch, "status": "completed", "per_page": 100, "page": page})
        payload = api.request("GET", f"/actions/runs?{query}")
        runs = (payload or {}).get("workflow_runs", [])
        for run in runs:
            run_id = str(run.get("id", ""))
            if (not re.fullmatch(r"[1-9][0-9]*", run_id)
                    or run_id == str(current_run_id) or run.get("head_branch") != branch
                    or not release_run(run)):
                continue
            if any(progress_artifact(item) for item in run_artifacts(api, run_id)):
                return run_id
        if len(runs) < 100:
            break
    raise ValueError("No recent completed release run with available reports on this branch. Run diagnose first or supply an explicit run ID.")


def prior(run_id, root=None):
    progress = {"schema": "diagnostic-prior-1", "source_run_id": run_id, "passed": [], "warnings": []}
    if not run_id:
        return progress
    from release import GitHub
    if not re.fullmatch(r"[1-9][0-9]*", run_id) or run_id == os.environ.get("GITHUB_RUN_ID"):
        raise ValueError("Resume needs a different, completed numeric run ID")
    api = GitHub(os.environ["GITHUB_REPOSITORY"], os.environ["GH_TOKEN"])
    history = HistoricalReports(api, root or pathlib.Path.cwd())
    run = history.run(run_id)
    commit = run["head_sha"]
    progress["source_commit"] = commit
    documents = []
    summary_name = f"diagnostic-summary-{run_id}-{run['run_attempt']}"
    if summary_name in history.artifacts(run_id):
        try:
            summary = json.loads(history.member(run_id, summary_name, "diagnostic-summary.json"))
            if str(summary.get("run_attempt")) != str(run["run_attempt"]):
                raise ValueError("Summary attempt differs from the selected run")
            documents.append(("diagnostic-summary.json", summary))
        except (ValueError, OSError, KeyError, zipfile.BadZipFile) as exc:
            progress["warnings"].append(f"Unreadable artifact {summary_name}: {exc}")
    if not documents:
        # Raw reports still describe progress if the summary was never created.
        # Only a candidate with original per-case evidence can qualify for reuse.
        for name, item in history.artifacts(run_id).items():
            if name == summary_name or not progress_artifact(item):
                continue
            try:
                documents.extend((path, report) for path, report in
                                 artifact_reports(history.archive_bytes(run_id, name))
                                 if not path.endswith("diagnostic-summary.json"))
            except (ValueError, OSError, KeyError, zipfile.BadZipFile, tarfile.TarError) as exc:
                progress["warnings"].append(f"Unreadable artifact {name}: {exc}")
    for candidate in extract_passes(documents, run_id, commit):
        try:
            progress["passed"].append(history.verify(candidate))
        except (ValueError, OSError, KeyError, TypeError, IndexError, StopIteration,
                subprocess.CalledProcessError, zipfile.BadZipFile, ElementTree.ParseError) as exc:
            progress["passed"].append(dict(candidate, evidence_verified=False, evidence_error=str(exc)))
    if not progress["passed"]:
        progress["warnings"].append("No usable historical passes; all planned cases will run.")
    return progress


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    resolve = sub.add_parser("resolve")
    resolve.add_argument("--branch", required=True)
    resolve.add_argument("--run-id", default="")
    load = sub.add_parser("prior")
    load.add_argument("--run-id")
    load.add_argument("--output", type=pathlib.Path, required=True)
    bind = sub.add_parser("bind")
    bind.add_argument("--catalog", type=pathlib.Path, required=True)
    bind.add_argument("--control", type=pathlib.Path, required=True)
    bind.add_argument("--run-id")
    report = sub.add_parser("summarize")
    report.add_argument("--control", type=pathlib.Path, required=True)
    report.add_argument("--reports", type=pathlib.Path, required=True)
    report.add_argument("--output", type=pathlib.Path, required=True)
    report.add_argument("--job-details", action="store_true")
    args = parser.parse_args()
    if args.command == "resolve":
        from release import GitHub
        api = GitHub(os.environ["GITHUB_REPOSITORY"], os.environ["GH_TOKEN"])
        try:
            print(resolve_resume_run(api, args.branch, os.environ["GITHUB_RUN_ID"], args.run_id))
        except ValueError as exc:
            print(str(exc), file=sys.stderr)
            return 1
        return 0
    if args.command == "prior":
        write_json(args.output, prior(args.run_id))
        return 0
    if args.command == "bind":
        progress = prior(args.run_id)
        builder_path = args.control / "build-environments.json"
        builders = read_json(builder_path) if builder_path.is_file() else None
        plan = plan_resume(read_json(args.catalog), progress, pathlib.Path.cwd(), builders)
        write_json(args.control / "plan.json", plan)
        write_json(args.control / "prior.json", progress)
        return 0
    return summarize(args.control, args.reports, args.output, args.job_details)


if __name__ == "__main__":
    sys.exit(main())
