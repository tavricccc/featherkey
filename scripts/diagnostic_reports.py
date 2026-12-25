"""Read diagnostic reports from artifacts as data; never executes or extracts old inputs."""
from __future__ import annotations

import collections
import io
import json
import pathlib
import re
import tarfile
import zipfile
from xml.etree import ElementTree

MAX_ARTIFACT = 64 * 1024 * 1024
MAX_REPORT = 16 * 1024 * 1024
REPORT = re.compile(r"(?:^|/)verify-(bootstrap|x(?:64|86)-[1-3])/report\.json$")
CORE = re.compile(r"(?:^|/)core/(core-[1-6])/receipt\.json$")


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def write_json(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


def key(row):
    return row["preset"], row["name"]


def native_rows(report):
    bad_parents = {row.get("parent") for row in report.get("subcases", [])
                   if row.get("selected") and row.get("status") != "passed"}
    for row in report.get("results", []):
        if not row.get("name") or not row.get("preset"):
            continue
        status = row.get("status", "not-run")
        if status == "passed" and (row.get("name") in bad_parents
                                   or row.get("evidence_mode") == "reused"
                                   or row.get("core_result_reused")
                                   or row.get("core_reused_binaries")):
            status = "not-run"
        yield {**row, "status": status}
    for row in report.get("diagnostic_skipped", []):
        if row.get("name") and row.get("preset"):
            yield {**row, "status": "prior-pass"}


def core_rows(report):
    for row in report.get("results", []):
        if not row.get("name"):
            continue
        status = row.get("status", "not-run")
        if status == "passed" and (row.get("executed") is not True or row.get("reused")):
            status = "not-run"
        yield {**row, "preset": "core", "status": status}


def artifact_reports(data):
    """Read JSON members only, never extract old archives or execute old inputs."""
    def decode(name, content):
        name = name.replace("\\", "/")
        if REPORT.search(name) or CORE.search(name) or name.endswith("diagnostic-summary.json"):
            if len(content) > MAX_REPORT:
                raise ValueError("Oversized report")
            yield name, json.loads(content.decode("utf-8-sig"))

    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        for member in archive.infolist():
            if member.is_dir():
                continue
            name = member.filename.replace("\\", "/")
            if name.endswith(".tar"):
                if member.file_size > MAX_ARTIFACT:
                    raise ValueError("Oversized diagnostic archive")
                with tarfile.open(fileobj=io.BytesIO(archive.read(member)), mode="r:") as tar:
                    for item in tar:
                        if item.isfile() and (REPORT.search(item.name) or CORE.search(item.name)):
                            if item.size > MAX_REPORT:
                                raise ValueError("Oversized report")
                            with tar.extractfile(item) as stream:
                                yield from decode(item.name, stream.read())
            elif REPORT.search(name) or CORE.search(name) or name.endswith("diagnostic-summary.json"):
                if member.file_size > MAX_REPORT:
                    raise ValueError("Oversized report")
                yield from decode(name, archive.read(member))


def extract_passes(documents, run_id, commit):
    observations = collections.defaultdict(list)
    summaries = [(name, doc) for name, doc in documents
                 if name.endswith("diagnostic-summary.json")
                 and doc.get("schema") == "diagnostic-summary-1"
                 and str(doc.get("run_id")) == str(run_id) and doc.get("commit") == commit]
    if summaries:
        # Most recent complete diagnostic summary is authoritative for progress only.
        _, summary = max(summaries, key=lambda item: int(item[1].get("run_attempt", 0)))
        for row in summary.get("rows", []):
            if row.get("preset") and row.get("name"):
                observations[key(row)].append(row)
    else:
        for name, doc in documents:
            if doc.get("commit") != commit or doc.get("schema") not in (6, "diagnostic-1"):
                continue
            if REPORT.search(name):
                rows = native_rows(doc)
            elif CORE.search(name) and str(doc.get("run_id")) == str(run_id):
                rows = core_rows(doc)
            else:
                continue
            for row in rows:
                # Unresolved skips without the diagnostic summary do not carry forward.
                if row["status"] == "prior-pass":
                    row["status"] = "not-run"
                observations[key(row)].append(row)

    passed = []
    for (preset, name), rows in sorted(observations.items()):
        if any(row.get("status") not in ("passed", "prior-pass") for row in rows):
            continue
        origins = []
        for row in rows:
            if row["status"] == "passed":
                origin = {"run_id": str(run_id), "commit": commit}
                if row.get("fingerprint"):
                    origin.update(fingerprint=row["fingerprint"], evidence=row.get("evidence"))
                origins.append(origin)
            else:
                origin = row.get("origin", {})
                if re.fullmatch(r"[1-9][0-9]*", str(origin.get("run_id", ""))) and re.fullmatch(r"[0-9a-f]{40}", str(origin.get("commit", ""))):
                    carried = {"run_id": str(origin["run_id"]), "commit": origin["commit"]}
                    if origin.get("fingerprint"):
                        carried.update(fingerprint=origin["fingerprint"], evidence=origin.get("evidence"))
                    origins.append(carried)
        if len(origins) == len(rows):
            passed.append({"preset": preset, "name": name, **max(origins, key=lambda x: int(x["run_id"]))})
    return passed


def progress_artifact(item):
    name = item.get("name", "")
    return (not item.get("expired")
            and 0 < item.get("size_in_bytes", 0) <= MAX_ARTIFACT
            and (name.startswith(("release-ci-", "diagnostic-part-", "diagnostic-summary-"))
                 or re.match(r"failed-(?:release-prerequisites|x(?:64|86)-[1-3]|core-[1-6])-", name)))


def release_run(run):
    return (run and run.get("status") == "completed"
            and run.get("path", "").split("@")[0] == ".github/workflows/release.yml")


def run_artifacts(api, run_id):
    for page in range(1, 101):
        payload = api.request("GET", f"/actions/runs/{run_id}/artifacts?per_page=100&page={page}")
        artifacts = (payload or {}).get("artifacts", [])
        yield from artifacts
        if len(artifacts) < 100:
            break


def case_receipt(report, name, preset, row_spec, report_path, read):
    from release_ci import validate_subcases
    from release_partitions import digest
    from release_evidence import sha256

    directory = pathlib.PurePosixPath(report_path).parent
    if preset == "core":
        rows = [row for row in core_rows(report) if row["name"] == name]
    else:
        if report.get("plan_only") or report.get("worktree_dirty") is not False:
            raise ValueError("Native report was planned or did not use a clean checkout")
        rows = [row for row in native_rows(report) if key(row) == (preset, name)]
    if len(rows) != 1 or rows[0]["status"] != "passed":
        raise ValueError("No unique completed passing case receipt")
    row = rows[0]
    if preset == "core":
        if row.get("exit_code") != 0 or row.get("evidence_mode") != "executed":
            raise ValueError("Core test did not execute successfully")
        for stream in ("stdout", "stderr"):
            log_name = row[stream]
            if pathlib.PurePosixPath(log_name).name != log_name or sha256(read(str(directory / log_name))) != row[f"{stream}_sha256"]:
                raise ValueError("Core output hash differs from the receipt")
        binary = row.get("executable_sha256", "")
        bundle = report.get("bundle_sha256", "")
        if not all(re.fullmatch(r"[0-9a-f]{64}", value) for value in (binary, bundle, report["snapshot_sha256"])):
            raise ValueError("Missing sealed Core binary evidence")
        return dict(case_receipt_sha256=digest(row), executable_sha256=binary,
                    bundle_sha256=bundle, snapshot_sha256=report["snapshot_sha256"])

    validate_subcases(row_spec, report["subcases"], "executed")
    run = row["attempts"][-1]
    if run["status"] != "passed":
        raise ValueError("Native case did not execute successfully")
    junit_name = pathlib.PureWindowsPath(run["junit"]).name
    junit = read(str(directory / junit_name))
    tests = [test for test in ElementTree.fromstring(junit).iter("testcase") if test.get("name") == name]
    if (len(tests) != 1 or tests[0].get("status") not in ("run", "passed")
            or any(tests[0].find(tag) is not None for tag in ("failure", "error", "skipped"))):
        raise ValueError("JUnit does not record a completed passing case")
    snapshot = report["release"]["snapshot_sha256"]
    if not re.fullmatch(r"[0-9a-f]{64}", snapshot):
        raise ValueError("Missing sealed native snapshot evidence")
    artifacts = report.get("diagnostic_binaries", {})
    proof = dict(case_receipt_sha256=digest(row), junit_sha256=sha256(junit), snapshot_sha256=snapshot)
    if artifacts:
        from release_partitions import declared_invocation
        harness = artifacts.get("harnesses", {}).get(name)
        if declared_invocation(row_spec)["HarnessPath"] and not re.fullmatch(r"[0-9a-f]{64}", harness or ""):
            raise ValueError("Missing native harness executable hash")
        proof["runtime_binary_hashes"] = artifacts.get("runtime", {})
        if harness:
            proof["executable_sha256"] = harness
    return proof
