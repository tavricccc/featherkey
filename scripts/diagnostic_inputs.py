"""Source inputs for diagnostic reuse, separate from the sealed test plan."""
from __future__ import annotations

import functools
import pathlib
import posixpath
import re
import subprocess

from release_partitions import declared_invocation, digest
from release_evidence import SERIAL_CORE

CASE_SCHEMA = "case-input-v2"
CATALOG_SCHEMA = "test-catalog-v1"
BUILD_SCHEMA = "build-input-v1"

# These groups follow build.ps1, prepare-core/data/models, and the upstream
# test checkout prepared by test-core.ps1. A directory denotes a source tree.
PIN = ("UPSTREAM.json", "upstream/shanjie")
CARGO = (".cargo/config.toml",)
OVERLAY = (*PIN, *CARGO, "platform/", "scripts/prepare-core.ps1",
           "scripts/export-upstream.ps1", "scripts/prepare-english.ps1",
           "scripts/prepare-lm.ps1", "scripts/prepare-candidates.ps1", "scripts/prepare-keys.ps1",
           "scripts/prepare-smart-input.ps1", "scripts/prepare-selection-learning.ps1",
           "scripts/prepare-resident.ps1", "scripts/prepare-learning-access.ps1",
           "scripts/test-support.psm1", "scripts/preserve-output.ps1")
MODELS = (*PIN, "MODEL-SOURCES.json", "scripts/prepare-models.ps1", "scripts/download-asset.ps1",
          "data/model-v6-classes-v4.json")
DATA = (*MODELS, "MODEL-CATALOG.json", "data/", "LICENSES/", "profiles/", "scripts/prepare-data.ps1",
        "scripts/export-upstream.ps1")
SHARED = (*CARGO, "shared/")
WINDOWS = (*OVERLAY, *SHARED, ".cargo/windows-release-x64.toml", "windows/",
           "assets/mode/chinese.ico", "assets/mode/english.ico", "assets/mode/featherkey.ico",
           "assets/mode/chinese.png", "assets/mode/english.png", "profiles/", "MODEL-CATALOG.json",
           "ui/Assets/", "ui/Themes/Sj.xaml", "scripts/build.ps1", "scripts/msvc-command.ps1")
WINUI = ("ui/", "NuGet.Config", "MODEL-CATALOG.json", "MODEL-SOURCES.json",
         "profiles/", "scripts/update-contributors.ps1")
CORE = (*OVERLAY, "scripts/test-core.ps1", "scripts/core-shards.psm1", "scripts/release-support.psm1",
        "upstream/shanjie/core/src/", "upstream/shanjie/core/Cargo.toml")
CORE_FIXTURES = (*MODELS, "upstream/shanjie/data/", "upstream/shanjie/eval/",
                 "upstream/shanjie/docs/spec/english-mixed.md")
BUILD_GROUPS = {"overlay": OVERLAY, "shared": SHARED, "windows": WINDOWS, "winui": WINUI,
                "runtime-data": DATA, "core": CORE}
BUILD_COMMANDS = {"windows": ("build.ps1",), "runtime-data": ("prepare-models.ps1", "prepare-data.ps1"),
                  "core": ("test-core.ps1",)}

HARNESS = {
    "tsf-smoke-standard": "shanjie_tsf_smoke", "tsf-smoke-cold": "shanjie_tsf_smoke",
    "add-word": "shanjie_add_word_popup", "english-keys": "shanjie_english_keys",
    "submission": "shanjie_submission", "private-tsf": "shanjie_tsf_compat",
    "private-popup": "shanjie_popup_lifecycle", "mode-smoke": "shanjie_mode_smoke",
    "interaction": "shanjie_windows_interaction", "candidate-host": "shanjie_candidate_host",
}
UI_CASES = frozenset(("ui-verify", "ui-setup", "ui-startup", "ui-disabled", "ui-models"))
DRIVER = {
    "upstream-data": "verify-upstream-data.ps1", "prepare-core": "prepare-core.ps1",
    "dist-data": "verify-upstream-data.ps1", "runtime-payload": "prepare-test-payload.ps1",
    "mixed-regression": "test-mixed.ps1", "tsf-smoke-standard": "verify.ps1",
    "tsf-smoke-cold": "verify.ps1", "add-word": "verify-add-word.ps1",
    "english-keys": "verify-english-keys.ps1", "submission": "verify-submission.ps1",
    "private-tsf": "verify-private-desktop.ps1", "private-popup": "verify-private-desktop.ps1",
    "mode-smoke": "verify-mode.ps1", "interaction": "verify-interaction.ps1",
    "candidate-host": "verify-ui.ps1", "core-recovery": "verify-core-recovery.ps1",
    **{case: "verify-ui.ps1" for case in UI_CASES},
}
INFRASTRUCTURE = (".github/", "scripts/", "tests/test_infrastructure.ps1", "tests/release_guard.ps1",
                  "tests/release_parallel.ps1", "CMakeLists.txt", "CMakePresets.json", *PIN)
SELECTORS = ("CMakeLists.txt", "CMakePresets.json", "scripts/release_ci.py", "scripts/release_partitions.py", "scripts/release-ci.psm1",
             "scripts/test-plan.psm1", "scripts/test-ctest.ps1", "scripts/diagnostic_progress.py", "scripts/diagnostic_reports.py",
             "scripts/release-costs.json")
TOOLCHAIN = ("native_toolchain", "rustc", "cargo", "cmake", "pwsh", "python_sha256", "pwsh_sha256", "git_sha256")
ENVIRONMENT = ("ImageOS", "ImageVersion", "os", "machine", "workspace", "logical_processors", "system_dlls")
ENV_OPTIONS = ("RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "RUST_TEST_THREADS", "TZ", "LANG", "test_environment")


def case_environment(env):
    return {
        "environment": digest({key: env.get(key) for key in (*ENVIRONMENT, *ENV_OPTIONS)})
        if all(env.get(key) for key in ENVIRONMENT) else None,
        "toolchain": digest({key: env.get(key) for key in (*TOOLCHAIN, "dotnet_sdk")})
        if all(env.get(key) for key in TOOLCHAIN) else None,
    }


class GitInputs:
    def __init__(self, root, revision="HEAD"):
        self.root = pathlib.Path(root)
        self.entries = self.tree(self.root, revision)
        pin = self.entries.get("upstream/shanjie", "").split()
        if pin and self.root.joinpath("upstream/shanjie", ".git").exists():
            try:
                upstream = self.tree(self.root / "upstream/shanjie", pin[-1])
            except subprocess.CalledProcessError:
                upstream = {}
            self.entries.update({f"upstream/shanjie/{name}": entry for name, entry in upstream.items()})

    @staticmethod
    def tree(root, revision):
        records = subprocess.check_output(["git", "-C", str(root), "ls-tree", "-r", "-z", revision],
                                          stderr=subprocess.DEVNULL).decode().split("\0")
        return {path: entry for entry, path in (record.split("\t", 1) for record in records if record)}

    @functools.cache
    def text(self, path):
        if path not in self.entries:
            return ""
        root = self.root / "upstream/shanjie" if path.startswith("upstream/shanjie/") else self.root
        return subprocess.check_output(["git", "-C", str(root), "cat-file", "blob",
                                        self.entries[path].split()[-1]]).decode("utf-8")

    @functools.cache
    def inputs(self, paths):
        found = {}
        for path in paths:
            if path.endswith("/"):
                entries = {p: blob for p, blob in self.entries.items() if p.startswith(path)}
                if not entries:
                    raise ValueError(path)
                found[path] = digest(entries)
            elif path in self.entries:
                found[path] = self.entries[path]
            else:
                raise ValueError(path)
        return found

    @functools.cache
    def build_inputs(self, group):
        result = self.inputs(BUILD_GROUPS[group]).copy()
        if group in BUILD_COMMANDS:
            # Hash the build commands, keeping dispatch, summaries and artifact
            # transport out of the case's build-input identity.
            commands = BUILD_COMMANDS[group]
            dispatch = ("scripts/release-resume.ps1", "scripts/release-pipeline.ps1")
            for file in dispatch:
                calls = [line.strip() for line in self.text(file).splitlines()
                         if line.lstrip().startswith("& ") and any(f"/{script}\"" in line for script in commands)]
                if calls:
                    result[file + "#build-invocation"] = digest(calls)
        return result

    @functools.cache
    def harness(self, target):
        config = self.text("CMakeLists.txt")
        build, marker, tests = config.partition("\nfunction(shanjie_case ")
        if (not marker or "target_sources(" in build
                or re.search(r"(?m)^\s*(?:add_executable|add_library|target_sources|shanjie_harness)\(", tests)):
            raise ValueError("CMake harness declarations")
        pending = [target]
        sources = set()
        while pending:
            name = pending.pop()
            match = re.search(rf"\b(?:add_executable|add_library|shanjie_harness)\({re.escape(name)}\s+([^)]*)\)", build)
            if not match:
                raise ValueError(name)
            declaration = match[1]
            pending.extend(re.findall(r"\$<TARGET_OBJECTS:([\w-]+)>", declaration))
            source_path = r'"\$\{(SHANJIE_TESTS|SHANJIE_SUPPORT)\}/([^"]+)"'
            paths = re.findall(source_path, declaration)
            other = re.sub(source_path + r"|\$<TARGET_OBJECTS:[\w-]+>|\b(?:EXCLUDE_FROM_ALL|OBJECT)\b",
                           "", declaration)
            if not paths or other.strip():
                raise ValueError(name)
            sources.update(("tests/support/" if base == "SHANJIE_SUPPORT" else "tests/") + path
                           for base, path in paths)
        pending = list(sources)
        while pending:
            source = pending.pop()
            if source not in self.entries:
                raise ValueError(source)
            for quoted, system in re.findall(r'(?m)^\s*#\s*include\s*(?:"([^"]+)"|<([^>]+)>)', self.text(source)):
                include = quoted or system
                candidates = [posixpath.normpath(posixpath.join(base, include)) for base in
                              (posixpath.dirname(source), "tests/support", "upstream/shanjie/core/include")]
                found = next((p for p in candidates if p in self.entries), None)
                if not found and quoted:
                    raise ValueError(include)
                if found and found not in sources:
                    sources.add(found)
                    pending.append(found)
        return {**self.inputs(tuple(sorted(sources)) + ("CMakePresets.json",)),
                "CMakeLists.txt#harness-build": digest(build)}


def ctest_spec(row):
    return {name: value for name, value in row.items() if name not in ("cost", "classification")}


def fixture_dependencies(preset, names, rows):
    """Use the same dependency closure for selection and recorded fixture inputs."""
    selected = set(names)
    while True:
        expansion = set(selected)
        for name in selected:
            row = rows[preset, name]
            expansion.update(row["depends"])
            for fixture in row["requires"]:
                providers = {n for (p, n), entry in rows.items() if p == preset and fixture in entry["setup"]}
                if not providers:
                    raise ValueError(f"Missing fixture {fixture}")
                expansion.update(providers)
                expansion.update(n for (p, n), entry in rows.items() if p == preset and fixture in entry["cleanup"])
        if expansion == selected:
            return selected
        selected = expansion


def core_invocation(name, env):
    return {"name": name, "target": "lib" if name == "core" else "test", "profile": "release", "arch": "x64",
            "arguments": ["--skip", "junction_and_symlink_defenses",
                          f"--test-threads={1 if name in SERIAL_CORE else env.get('logical_processors')}"]}


def native_inputs(inputs, row):
    invocation = declared_invocation(row)
    case = invocation["CaseId"]
    command = row["command"]
    flags = {"-NoLogo", "-NoProfile", "-File", "-TestName"} | {"-" + name for name in invocation}
    if (posixpath.basename(command[0].replace("\\", "/")).casefold() not in ("pwsh", "pwsh.exe")
            or not command[command.index("-File") + 1].replace("\\", "/").endswith("/scripts/ctest-case.ps1")
            or any(arg.startswith("-") and arg not in flags for arg in command)):
        raise ValueError("CTest launcher")
    if case not in DRIVER and case not in ("infrastructure", "shared-unit", "windows-unit"):
        raise ValueError(case)
    product = {}
    fixture = {}
    launch = ("scripts/ctest-case.ps1", "scripts/test-support.psm1")
    if case in DRIVER:
        launch += (f"scripts/{DRIVER[case]}",)
    harness = inputs.inputs(launch).copy()
    builders = set()
    arch = row["preset"].removeprefix("windows-")
    if case == "infrastructure":
        harness.update(inputs.inputs(INFRASTRUCTURE))
    if case in {"prepare-core", "shared-unit"}:
        product["overlay"] = inputs.inputs(OVERLAY)
        if case == "shared-unit":
            product["shared"] = inputs.inputs(SHARED)
    if case in {"windows-unit", "mixed-regression", "runtime-payload", "core-recovery"} | HARNESS.keys() | UI_CASES:
        product[arch] = inputs.build_inputs("windows")
    if case not in {"infrastructure", "upstream-data", "prepare-core", "shared-unit", "windows-unit"}:
        builders.update(("x64", arch))
        fixture["runtime-data"] = inputs.build_inputs("runtime-data")
    if case == "upstream-data":
        fixture["shipping-inputs"] = inputs.inputs(DATA)
        harness.update(inputs.inputs(("tests/model_sources_fixture.py",)))
    if case == "mixed-regression":
        harness.update(inputs.inputs(("tests/mixed_regression_cases.txt",)))
    if case == "core-recovery":
        harness.update(inputs.inputs(("scripts/release-support.psm1",)))
    if case in UI_CASES or invocation["Scenario"] == "learning-status-ui":
        product["winui"] = inputs.inputs(WINUI)
    if case in HARNESS:
        executable = posixpath.basename((invocation["HarnessPath"] or "").replace("\\", "/"))
        if executable.casefold() != HARNESS[case] + ".exe":
            raise ValueError("Unclassified native harness")
        harness.update(inputs.harness(HARNESS[case]))
        harness.update(inputs.inputs(("scripts/msvc-command.ps1",)))
    elif invocation["HarnessPath"]:
        raise ValueError("Unclassified native harness")
    return product, harness, fixture, builders


def fingerprint_catalog(inputs, plan):
    rows = {(r["preset"], r["name"]): r for r in plan["rows"]}
    native = [(p, name) for p in plan["native"] for name in p["tests"]]
    core = [name for part in plan["core"] for name in part["tests"]]
    selection = {"native": plan["native"], "core": plan["core"],
                 "rows": [ctest_spec(row) for row in rows.values()], "rules": inputs.inputs(SELECTORS)}
    builds = {}
    for kind in BUILD_GROUPS:
        try:
            builds[kind] = {"schema": BUILD_SCHEMA, "sha256": digest(inputs.build_inputs(kind))}
        except ValueError as error:
            builds[kind] = {"schema": BUILD_SCHEMA, "unknown_dependency": str(error)}
    return {"schema": CATALOG_SCHEMA, "sha256": digest(selection)}, builds, native, core, rows


def bind_cases(inputs, plan, native, core, rows, compiler_environments=None):
    env = plan["validation_environment"]
    identity = case_environment(env)
    compatible = {arch for arch, old in (compiler_environments or {}).items()
                  if case_environment(old or {}) == identity}
    bindings = {}
    for part, name in native:
        preset = "windows-" + part["architecture"]
        case = f"{preset}::{name}"
        row = rows[preset, name]
        try:
            product, harness, fixture, builders = native_inputs(inputs, row)
            for dep in sorted(fixture_dependencies(preset, [name], rows) - {name}):
                dependency = rows[preset, dep]
                dp, dh, df, db = native_inputs(inputs, dependency)
                fixture[dep] = {"product": dp, "harness": dh, "fixture": df, "invocation": ctest_spec(dependency)}
                builders.update(db)
            binding = dict(product={f"{component}:{path}": value for component, files in product.items()
                                    for path, value in files.items()}, harness=harness,
                           fixture={k: digest(v) for k, v in fixture.items()}, invocation=digest(ctest_spec(row)))
        except (KeyError, ValueError, IndexError) as error:
            bindings[case] = dict(schema=CASE_SCHEMA, unknown_dependency=str(error))
            continue
        bindings[case] = {**binding, **identity}
        if compiler_environments is not None and not builders <= compatible:
            bindings[case]["toolchain"] = None
    for name in core:
        case = f"core::{name}"
        try:
            source = ("upstream/shanjie/core/src/",) if name == "core" else (f"upstream/shanjie/core/tests/{name}.rs",)
            # Upstream test fixtures and helpers are shared by the pinned Core suite.
            fixtures = {p: blob for p, blob in inputs.entries.items()
                        if p.startswith(("upstream/shanjie/core/tests/fixtures/", "upstream/shanjie/core/tests/support/"))}
            optional = tuple(p for p in ("upstream/shanjie/core/Cargo.lock", "upstream/shanjie/core/build.rs")
                             if p in inputs.entries)
            bindings[case] = dict(product={**inputs.build_inputs("core"), **inputs.inputs(optional)},
                                  harness=inputs.inputs(source), fixture={"core": digest({**fixtures, **inputs.inputs(CORE_FIXTURES)})},
                                  invocation=digest(core_invocation(name, env)), **identity)
            if compiler_environments is not None and "core" not in compatible:
                bindings[case]["toolchain"] = None
        except (KeyError, ValueError) as error:
            bindings[case] = dict(schema=CASE_SCHEMA, unknown_dependency=str(error))
    return {case: {"schema": CASE_SCHEMA, **binding, "sha256": digest({"schema": CASE_SCHEMA, **binding})}
            for case, binding in bindings.items()}
