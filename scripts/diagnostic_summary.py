"""Summarize one diagnostic run; historical passes are never current acceptance."""
from __future__ import annotations

import collections
import json
import os
import re
from xml.etree import ElementTree

from diagnostic_inputs import case_environment
from diagnostic_reports import (case_receipt, core_rows, key, native_rows, read_json, write_json)


def summarize(control, reports, output, job_details=False):
    from release_evidence import sha256

    commit = os.environ["GITHUB_SHA"]
    run_id = os.environ["GITHUB_RUN_ID"]
    attempt = os.environ["GITHUB_RUN_ATTEMPT"]
    jobs = json.loads(os.environ.get("JOB_RESULTS", "{}"))
    errors = []
    rows = []
    subcases = []
    warnings = []
    build = []
    reuse = None
    catalog = None
    build_inputs = None
    if job_details:
        from release import GitHub
        api = GitHub(os.environ["GITHUB_REPOSITORY"], os.environ["GH_TOKEN"])
        try:
            response = api.request("GET", f"/actions/runs/{run_id}/jobs?filter=latest&per_page=100") or {}
            jobs.update({job["name"]: {"result": job["conclusion"]} for job in response.get("jobs", [])
                         if job["name"].startswith(("Windows Release / ", "Windows Resume / "))
                         and job["conclusion"] not in (None, "skipped")
                         and job["name"].rsplit(" / ", 1)[-1] not in ("Diagnostic Summary", "CTest Merge", "Package")})
        except OSError as error:
            warnings.append(f"Could not read detailed GitHub job results: {error}")
    if not (control / "plan.json").is_file():
        prefix = f"diagnostic-control-{run_id}-"
        candidates = [
            (int(path.name.removeprefix(prefix)), path)
            for path in control.glob(prefix + "*")
            if path.name.removeprefix(prefix).isdigit() and (path / "plan.json").is_file()
        ]
        control = max((item for item in candidates if item[0] <= int(attempt)), default=(0, control))[1]
    plan_path = control / "plan.json"
    if not plan_path.is_file():
        errors.append("No sealed diagnostic plan: build, setup or snapshot creation did not complete.")
    else:
        plan = read_json(plan_path)
        if plan["source"]["commit"] != commit or str(plan["source"]["run_id"]) != run_id:
            raise ValueError("Diagnostic plan does not match this run")
        progress = read_json(control / "prior.json")
        warnings.extend(progress.get("warnings", []))
        historical = {key(row): row for row in progress.get("passed", [])}
        fingerprints = plan.get("diagnostic_fingerprints", {})
        reuse = plan.get("diagnostic_reuse")
        catalog = plan.get("diagnostic_catalog")
        build_inputs = plan.get("diagnostic_builds")
        catalog_rows = {key(row): row for row in plan.get("rows", [])}
        if plan.get("resume"):
            build = plan["matrix"]
            for (preset, name), origin in sorted(historical.items()):
                rows.append(dict(preset=preset, name=name, partition=None, status="prior-pass",
                                 reason="Historical pass with matching diagnostic inputs", origin=origin))
        parts = {p["id"]: p for p in plan["native"] + plan["core"]}
        latest = {}
        for directory in reports.glob(f"diagnostic-part-{run_id}-*"):
            match = re.fullmatch(r"diagnostic-part-" + re.escape(run_id) + r"-(\d+)-(.+)", directory.name)
            if match:
                number, part = int(match[1]), match[2]
                if part not in latest or number > latest[part][0]:
                    latest[part] = number, directory
        # The download action extracts a single artifact directly into reports.
        fallback = reports / "__missing__" if latest else reports
        for part, assignment in parts.items():
            preset = "core" if assignment["phase"] == "Core" else "windows-" + assignment["architecture"]
            owner = assignment["architecture"] if plan.get("resume") and preset != "core" else part
            number, folder = latest.get(owner, (0, fallback))
            pattern = f"**/core/{part}/receipt.json" if preset == "core" else f"**/verify-{part}/report.json"
            candidates = list(folder.glob(pattern))
            observed = {}
            environment = None
            proof = None
            if len(candidates) != 1:
                errors.append(f"{part}: expected one report, found {len(candidates)}")
            else:
                report = read_json(candidates[0])
                if report.get("commit") != commit or report.get("schema") != "diagnostic-1":
                    errors.append(f"{part}: report is not a current diagnostic result")
                else:
                    artifact = folder.name
                    if folder == reports:
                        number = int(report.get("run_attempt") or attempt)
                        artifact = f"diagnostic-part-{run_id}-{number}-{owner}"
                    record_path = candidates[0]
                    env_path = record_path.with_name("ci-environment.json")
                    env = report.get("environment", {}) if preset == "core" else (
                        read_json(env_path) if env_path.is_file() else {})
                    environment = case_environment(env)
                    proof = dict(artifact=artifact, report=record_path.relative_to(folder).as_posix(),
                                 report_sha256=sha256(record_path.read_bytes()), run_attempt=number,
                                 snapshot_id=plan["source"].get("snapshot_id"))
                    for row in (core_rows(report) if preset == "core" else native_rows(report)):
                        if row["preset"] == preset:
                            observed[row["name"]] = row
                    if report.get("status") != "passed":
                        errors.append(f"{part}: {report.get('failure') or report.get('status', 'failed')}")
                    for row in report.get("subcases", []):
                        if row.get("selected") and row.get("status") != "passed":
                            subcases.append({"partition": part, **row})
            for name in sorted(set(assignment["tests"]) | set(observed)):
                item = observed.get(name, {})
                status = item.get("status", "not-run")
                out = {"partition": part, "preset": preset, "name": name, "status": status,
                       "duration_seconds": item.get("duration_seconds"), "failure": item.get("failure"),
                       "reason": item.get("reason")}
                if status == "prior-pass":
                    origin = historical.get((preset, name))
                    if origin:
                        out["origin"] = {k: v for k, v in origin.items() if k not in ("preset", "name")}
                    else:
                        out["status"] = "not-run"
                        out["reason"] = "Missing prior-pass provenance"
                elif status not in ("passed", "failed", "not-run"):
                    out["status"] = "not-run"
                binding = fingerprints.get(f"{preset}::{name}")
                if (status == "passed" and binding and proof and environment
                        and all(value and binding.get(field) == value for field, value in environment.items())):
                    try:
                        receipt = case_receipt(report, name, preset, catalog_rows.get((preset, name)),
                                               proof["report"], lambda path: (folder / path).read_bytes())
                        out.update(fingerprint=binding, evidence={**proof, **receipt})
                    except (ValueError, OSError, KeyError, IndexError, ElementTree.ParseError) as error:
                        warnings.append(f"{preset}/{name} cannot be reused: {error}")
                rows.append(out)
    resume = plan_path.is_file() and plan.get("resume")
    required = ({"resume-tests"} if build else set()) if resume else {
        "build-x64", "build-x86", "prepare-core", "seal", "CTest"}
    job_failures = {name: job.get("result") for name, job in jobs.items()
                    if job.get("result") != "success" and (name in required or job.get("result") != "skipped")}
    counts = dict(collections.Counter(row["status"] for row in rows))
    failed = bool(errors or job_failures or counts.get("failed") or counts.get("not-run") or subcases)
    summary = {"schema": "diagnostic-summary-1", "commit": commit, "run_id": run_id, "run_attempt": attempt,
               "release_acceptance": False, "status": "failed" if failed else "diagnostic-complete",
               "counts": counts, "rows": rows, "subcases": subcases, "errors": errors,
               "job_failures": job_failures, "warnings": warnings, "build": build}
    if reuse is not None:
        summary["reuse"] = reuse
    if catalog is not None:
        summary["catalog_fingerprint"] = catalog
        summary["build_fingerprints"] = build_inputs
    write_json(output / "diagnostic-summary.json", summary)
    lines = ["# RELEASE diagnostic report", "", f"Commit: {commit}",
             "", "**Diagnostic only. Historical passes are not current acceptance. Packaging and publication are disabled.**", "",
             "| Current pass | Historical pass (skipped) | Failed | Not run / blocked |",
             "| ---: | ---: | ---: | ---: |",
             f"| {counts.get('passed', 0)} | {counts.get('prior-pass', 0)} | {counts.get('failed', 0)} | {counts.get('not-run', 0)} |",
             "", "## Failed or blocked cases", ""]
    def clean(value):
        return str(value or "").replace("|", r"\|").replace("\r", " ").replace("\n", " ")[:300]
    if reuse is not None:
        lines += ["", "## Resume input comparison", "",
                  f"- Historical passes {reuse['historical_passes']}",
                  f"- Matching fingerprints {reuse['fingerprint_matches']}, differing fingerprints {reuse['fingerprint_mismatches']}",
                  f"- Missing evidence {reuse['missing_evidence']}, incompatible environments or toolchains {reuse['incompatible_environment']}",
                  f"- Unknown dependencies {reuse['unknown_dependency']}",
                  f"- Execute {reuse['needs_execution']}, prior-pass {reuse['prior_pass']}, matrix runners {reuse['runners']}", "",
                  "Per-case reasons and changed dependencies are in the summary JSON.", ""]
    for row in rows:
        if row["status"] not in ("passed", "prior-pass"):
            lines.append(f"- {clean(row['partition'])}: {clean(row['name'])} ({row['status']}) — {clean(row.get('failure') or row.get('reason'))}")
    lines += ["", "## Failed or incomplete subcases", ""]
    for row in subcases:
        lines.append(f"- {clean(row['partition'])}: {clean(row.get('parent'))} {clean(row.get('parameters'))} ({clean(row.get('status'))})")
    lines += ["", "## Job / infrastructure errors and resume warnings", ""]
    for name, status in job_failures.items():
        lines.append(f"- {clean(name)}: {clean(status)}")
    for message in errors + warnings:
        lines.append("- " + clean(message))
    lines += ["", "Full JSON, JUnit and individual logs are in diagnostic artifacts. Run ordinary verify before release.", ""]
    markdown = "\n".join(lines)
    (output / "diagnostic-summary.md").write_text(markdown, encoding="utf-8")
    if os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as stream:
            stream.write(markdown)
    return 1 if failed else 0
