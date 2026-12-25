"""Release transactions against an in-memory GitHub API; never contacts GitHub."""
import copy, io, json, os, pathlib, re, shutil, sys, tarfile, tempfile, unittest, urllib.error
from unittest import mock
import release as r
import release_artifacts as artifacts
from fake_github import FakeGitHub


class ReleaseArtifactTests(unittest.TestCase):
    def test_round_trip_preserves_unicode_spaces_and_binary_hashes(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            source, output = root / 'source tree', root / 'restored tree'
            paths = ['dist/setup/安裝輕羽注音.exe', 'dist/ui/語系 file.dll',
                     'dist/data/models/builtin/model', 'native/x64/featherkey_windows.lib',
                     'build/parallel/build-x64.json']
            expected = {}
            for index, name in enumerate(paths):
                file = source / name
                file.parent.mkdir(parents=True, exist_ok=True)
                file.write_bytes(bytes(range(256)) * (index + 1))
                expected[name] = r.filehash(file)
            archive = root / 'release inputs.tar'
            artifacts.main(['pack', str(archive), '--root', str(source), '--paths',
                            'dist', 'native', 'build/parallel/build-x64.json'])
            artifacts.main(['unpack', str(archive), '--root', str(output)])
            actual = {file.relative_to(output).as_posix(): r.filehash(file)
                      for file in output.rglob('*') if file.is_file()}
            self.assertEqual(actual, expected)

    def test_missing_build_input_fails_the_archive(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            with self.assertRaises(FileNotFoundError):
                artifacts.main(['pack', str(root / 'inputs.tar'), '--root', str(root),
                                '--paths', 'missing.dll'])

    def test_invalid_archive_cannot_be_extracted(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            archive = root / 'inputs.tar'
            archive.write_bytes(b'not a release archive')
            with self.assertRaises(tarfile.ReadError):
                artifacts.main(['unpack', str(archive), '--root', str(root / 'output')])

    def test_archive_cannot_write_outside_the_artifact_root(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            archive = root / 'inputs.tar'
            with tarfile.open(archive, 'w') as bundle:
                entry = tarfile.TarInfo('../outside.txt')
                entry.size = 7
                bundle.addfile(entry, io.BytesIO(b'outside'))
            with self.assertRaises(tarfile.OutsideDestinationError):
                artifacts.main(['unpack', str(archive), '--root', str(root / 'output')])
            self.assertFalse((root / 'outside.txt').exists())

class ReleaseTests(unittest.TestCase):

    def test_windows_release_cargo_diagnostics_are_opt_in(self):
        parent = (r.ROOT / '.github/workflows/release.yml').read_text(encoding='utf-8')
        windows = (r.ROOT / '.github/workflows/release-windows.yml').read_text(encoding='utf-8')
        self.assertRegex(parent, r'(?m)^      cargo_diagnostics:\n        description: [^\n]+\n        type: boolean\n        default: false$')
        self.assertRegex(windows, r'(?m)^      cargo_diagnostics:\n        description: [^\n]+\n        type: boolean\n        default: false$')
        call = parent.split('\n  windows:\n', 1)[1].split('\n  resume:\n', 1)[0]
        forwarded = re.search(r"(?m)^      cargo_diagnostics: \$\{\{ github\.event_name == '([^']+)' && inputs\.cargo_diagnostics \}\}$", call)
        self.assertIsNotNone(forwarded)
        build_sections = re.split(r'^  ([a-zA-Z][\w-]*):\n', windows.split('\njobs:\n', 1)[1], flags=re.M)
        jobs = dict(zip(build_sections[1::2], build_sections[2::2]))
        for arch in ('x64', 'x86'):
            job = jobs['build-' + arch]
            build = job.split('      - name: Build ', 1)[1].split('\n      - ', 1)[0]
            gate = r"\$\{\{ inputs\.cargo_diagnostics && '([^']+)' \|\| '' \}\}"
            diagnostic_mode = re.escape("${{ inputs.diagnose && '-DiagnosticRun' || '' }}")
            log = re.search(fr'(?m)^          CARGO_LOG: {gate}$', build)
            option = re.search(fr'(?m)^        run: pwsh -NoProfile -File scripts/release-pipeline\.ps1 -Phase Build -Architecture {arch} {gate} {diagnostic_mode}$', build)
            self.assertIsNotNone(log)
            self.assertIsNotNone(option)
            self.assertNotIn('cargo_diagnostics', job.split('      - name: Build ', 1)[0])
            for event, manual, expected in (
                ('push', True, ('', '')),
                ('workflow_dispatch', False, ('', '')),
                ('workflow_dispatch', True, ('cargo::compiler::fingerprint=trace', '-CargoVerbose')),
            ):
                with self.subTest(arch=arch, event=event, diagnostics=manual):
                    enabled = event == forwarded[1] and manual
                    self.assertEqual((log[1], option[1]) if enabled else ('', ''), expected)

    def setUp(self):
        self.folder = pathlib.Path(tempfile.mkdtemp(prefix='shanjie-release-test-'))
        # Keep scratch recoverable, including failed tests; no permanent deletion.
        self.addCleanup(self.archive)
        self.config = dict(sha='a'*40, version='0.16.0-beta.2', tag='v0.16.0-beta.2',
                           prerelease=True, recommended_stable='0.16.0',
                           build_linux=False, notes='Public release notes')
        self.api = FakeGitHub()
        self.package = self.folder / 'windows' / 'Featherkey-Windows-Setup.exe'
        self.package.parent.mkdir()
        self.package.write_bytes(b'public installer fixture')
        self.package.with_suffix('.exe.sha256').write_text(f'{r.filehash(self.package)}  {self.package.name}\n', encoding='utf-8')
        self.offline = self.package.with_name(r.OFFLINE_PACKAGE)
        self.offline.write_bytes(b'public offline installer fixture')
        self.offline.with_suffix('.exe.sha256').write_text(f'{r.filehash(self.offline)}  {self.offline.name}\n', encoding='utf-8')
        r.manifest(self.config, 'windows', self.package.parent)
    def archive(self):
        # Scratch lives in the system temp folder; failed runs print its path for inspection.
        if any(error for _, error in getattr(self._outcome, 'errors', []) if error):
            print('Kept failed release test scratch:', self.folder)
        else:
            def make_writable(func, path, _exc):
                os.chmod(path, 0o700)
                func(path)
            shutil.rmtree(self.folder, onexc=make_writable)
    def test_verify_does_not_contact_or_mutate_github(self):
        self.api.request = lambda *args: self.fail('verify mode contacted GitHub')
        self.assertFalse(r.plan(self.api, self.config, True))
        decision = r.plan_release(self.api, self.config, verify=True, event_name='workflow_dispatch')
        self.assertEqual(decision, {'run_release': True, 'run_full_tests': True, 'publish': False, 'reason': 'verify_requested'})
    def _write_repo_version_tree(self, root, version, prerelease=None, recommended_stable='0.16.0',
                                 build_linux=False, extra_cargo='', extra_channel=None, channel_override=None):
        if prerelease is None:
            prerelease = '-beta.' in version
        (root / 'windows').mkdir(parents=True, exist_ok=True)
        (root / 'ui').mkdir(parents=True, exist_ok=True)
        (root / 'docs/releases').mkdir(parents=True, exist_ok=True)
        channel_data = {
            'version': version, 'prerelease': prerelease,
            'recommended_stable': recommended_stable, 'build_linux': build_linux,
        }
        if extra_channel:
            channel_data.update(extra_channel)
        if channel_override is not None:
            channel_data = copy.deepcopy(channel_override)
        (root / 'RELEASE-CHANNEL.json').write_text(json.dumps(channel_data, indent=2) + '\n', encoding='utf-8')
        (root / 'windows/Cargo.toml').write_text(
            f'[package]\nname = "shanjie-windows"\nversion = "{version}"\nedition = "2021"\n\n'
            f'[features]\ninput-diagnostics = []\n{extra_cargo}', encoding='utf-8')
        (root / 'windows/Cargo.lock').write_text(
            f'version = 4\n\n[[package]]\nname = "shanjie-windows"\nversion = "{version}"\n', encoding='utf-8')
        (root / 'ui/Shanjie.UI.csproj').write_text(
            f'<Project Sdk="Microsoft.NET.Sdk">\n  <PropertyGroup>\n    <Version>{version}</Version>\n  </PropertyGroup>\n</Project>\n',
            encoding='utf-8')
        (root / f'docs/releases/RELEASE-NOTES-{version}.md').write_text(f'# {version}\n', encoding='utf-8')
    def _run_plan_cli(self, repo_root, sha, argv, api=None):
        output_file = self.folder / f'github-output-{len(list(self.folder.glob("github-output-*")))}.txt'
        env = {
            'GITHUB_SHA': sha,
            'GITHUB_REF_NAME': 'main',  # Simulated branch, independent of the runner's checkout.
            'GITHUB_REPOSITORY': 'tavricccc/featherkey',
            'GH_TOKEN': 'synthetic-token',
            'GITHUB_OUTPUT': str(output_file),
        }
        with mock.patch.dict(os.environ, env, clear=False), \
             mock.patch.object(sys, 'argv', ['release.py', 'plan', '--root', str(repo_root), *argv]), \
             mock.patch.object(r, 'GitHub', return_value=api if api is not None else self.api) as gh_cls:
            r.main()
        parsed = dict(line.split('=', 1) for line in output_file.read_text(encoding='utf-8').splitlines() if '=' in line)
        return parsed, gh_cls
    @staticmethod
    def _eval_workflow_expression(raw, values):
        expr = ' '.join(raw.removeprefix('${{').removesuffix('}}').split())
        expr = expr.replace('always()', 'True')
        expr = re.sub(r'!(?!=)', ' not ', expr.replace('&&', ' and ').replace('||', ' or '))
        for key, value in values.items():
            expr = expr.replace(key, repr(value))
        return eval(expr.strip(), {'__builtins__': {}}, {})

    def _eval_parent_workflow(self, run_release, publish_requested, windows_result=None, resume_run_id=''):
        parent = (r.ROOT / '.github/workflows/release.yml').read_text(encoding='utf-8')
        sections = re.split(r'^  ([A-Za-z][A-Za-z0-9-]*):\n', parent.split('\njobs:\n', 1)[1], flags=re.M)
        callers = dict(zip(sections[1::2], sections[2::2]))
        win_if = re.search(r'^    if: (.+)$', callers['windows'], re.M)[1].strip()
        resume_if = re.search(r'^    if: (.+)$', callers['resume'], re.M)[1].strip()
        pub_if = callers['publish'].split('    if: >-\n', 1)[1].split('\n    runs-on:', 1)[0].strip()
        planned = {"needs.release.outputs.run_release": 'true' if run_release else 'false',
                   "needs.release.outputs.resume_from_run_id": resume_run_id}
        win_runs = self._eval_workflow_expression(win_if, planned)
        resume_runs = self._eval_workflow_expression(resume_if, planned)
        actual_win_result = windows_result if windows_result is not None else ('success' if win_runs else 'skipped')
        # Skipped reusable workflows emit empty strings for all outputs in GitHub Actions.
        win_out_run = ('true' if run_release else 'false') if actual_win_result == 'success' else ''
        win_out_pub = ('true' if publish_requested else 'false') if actual_win_result == 'success' else ''
        pub_runs = self._eval_workflow_expression(pub_if, {
            "needs.windows.outputs.run_release": win_out_run,
            "needs.windows.outputs.publish": win_out_pub,
            "needs.windows.result": actual_win_result,
        })
        return {'windows': win_runs, 'resume': resume_runs, 'publish': pub_runs}
    def test_check_assets_does_not_construct_a_github_client(self):
        with mock.patch.object(sys, 'argv', ['release.py', 'check', '--folder', str(self.folder)]), \
             mock.patch.object(r, 'configuration', return_value=self.config), \
             mock.patch.object(r, 'GitHub', side_effect=AssertionError('Asset readiness must not contact GitHub')):
            r.main()
        self.assertEqual(self.api.writes, [])
    def test_installer_is_also_published_under_the_legacy_name(self):
        files = r.assets_for(self.config, self.folder)
        self.assertEqual(set(files), {self.package.name, self.package.name + '.sha256', r.LEGACY_PACKAGE, r.LEGACY_PACKAGE + '.sha256',
                                      r.OFFLINE_PACKAGE, r.OFFLINE_PACKAGE + '.sha256'})
        legacy = self.package.with_name(r.LEGACY_PACKAGE)
        self.assertEqual(legacy.read_bytes(), self.package.read_bytes())
        # Builds before the rename check that the checksum line names the file they downloaded.
        self.assertEqual(legacy.with_name(r.LEGACY_PACKAGE + '.sha256').read_text(encoding='utf-8').strip(), f'{r.filehash(legacy)}  {r.LEGACY_PACKAGE}')
        legacy.write_bytes(b'changed after packaging')
        with self.assertRaises(ValueError):
            r.assets_for(self.config, self.folder)
    def test_check_assets_rejects_changed_packages(self):
        self.assertEqual(len(r.assets_for(self.config, self.folder)), 6)
        for installer in (self.package, self.offline):
            original = installer.read_bytes()
            installer.write_bytes(b'changed after packaging')
            with self.assertRaises(ValueError):
                r.assets_for(self.config, self.folder)
            installer.write_bytes(original)
    def test_publication_output_requires_successful_required_platform_jobs(self):
        parent = (r.ROOT / '.github/workflows/release.yml').read_text(encoding='utf-8')
        sections = re.split(r'^  ([A-Za-z][A-Za-z0-9-]*):\n', parent.split('\njobs:\n', 1)[1], flags=re.M)
        callers = dict(zip(sections[1::2], sections[2::2]))
        self.assertIn('run_release: ${{ steps.release.outputs.run_release || steps.resume_source.outputs.run_release }}', callers['release'])
        self.assertIn('reason: ${{ steps.release.outputs.reason || steps.resume_source.outputs.reason }}', callers['release'])
        self.assertIn('github.event.before', callers['release'])
        self.assertIn('pull-requests: read', callers['release'])
        self.assertIn('actions: read', callers['release'])
        self.assertIn('needs: release', callers['windows'])
        self.assertIn('uses: ./.github/workflows/release-windows.yml', callers['windows'])
        self.assertNotIn('z-linux', callers)
        self.assertIn("if: needs.release.outputs.run_release == 'true'", callers['windows'])
        self.assertIn("run_release: ${{ needs.release.outputs.run_release == 'true' }}", callers['windows'])
        publish = callers['publish']
        self.assertIn('needs: [windows]', publish)
        self.assertIn('needs.windows.outputs.artifact_name', publish)
        for run_release in [False, True]:
            for publish_requested in [False, True]:
                for windows_result in ['success', 'failure', 'cancelled', 'skipped']:
                    with self.subTest(run_release=run_release, publish=publish_requested, windows=windows_result):
                        flow = self._eval_parent_workflow(run_release, publish_requested, windows_result=windows_result)
                        self.assertEqual(flow['publish'], run_release and publish_requested and windows_result == 'success')
        self.assertEqual(self._eval_parent_workflow(True, True, resume_run_id='12'),
                         {'windows': False, 'resume': True, 'publish': False})
        self.assertEqual(self._eval_parent_workflow(False, False, resume_run_id='12'),
                         {'windows': False, 'resume': False, 'publish': False})
        windows = (r.ROOT / '.github/workflows/release-windows.yml').read_text(encoding='utf-8').split('\njobs:\n', 1)[0]
        self.assertIn('jobs.package.outputs.artifact_name', windows)
        self.assertIn('jobs.package.outputs.run_release', windows)
        self.assertIn('jobs.package.outputs.publish', windows)
        self.assertNotIn('build_linux', windows)
    def test_release_channel_prerelease_change_on_published_tag_fails_closed(self):
        before_sha, head_sha, pr_head_sha = 'c' * 40, 'e' * 40, '1' * 40
        self.api.set_merged_pr(head_sha, pr_head_sha, pr_number=140)
        for label, version, before_pre, head_pre in [
            ('beta_to_non_prerelease', '0.16.1-beta.1', True, False),
            ('stable_to_prerelease', '0.16.0', False, True),
        ]:
            with self.subTest(case=label):
                repo = self.folder / f'channel-prerelease-{label}'
                self._write_repo_version_tree(repo, version, prerelease=head_pre)
                self.api.release = dict(draft=False, id=140, tag_name='v' + version, body='published')
                self.api.set_commit_files(before_sha, version, prerelease=before_pre)
                with self.assertRaisesRegex(ValueError, 'release_channel_policy_conflict'):
                    self._run_plan_cli(repo, head_sha, ['--event-name', 'push', '--before', before_sha])
        # Legacy before commit with mismatched prerelease flag must also fail closed, never skip.
        legacy_repo = self.folder / 'channel-prerelease-legacy'
        self._write_repo_version_tree(legacy_repo, '0.15.3', prerelease=False, recommended_stable='0.15.3')
        self.api.release = dict(draft=False, id=141, tag_name='v0.15.3', body='published')
        self.api.set_commit_files(before_sha, '0.15.3', prerelease=True, recommended_stable='0.15.1')
        with self.assertRaisesRegex(ValueError, 'release_channel_policy_conflict'):
            self._run_plan_cli(legacy_repo, head_sha, ['--event-name', 'push', '--before', before_sha])
        # Direct compare check: prerelease difference cannot be ignored even if suffix validation were bypassed.
        with self.assertRaisesRegex(ValueError, 'release_channel_policy_conflict'):
            r.compare_release_channel_policy(
                {'version': '0.16.1-beta.1', 'prerelease': True, 'recommended_stable': '0.16.0', 'build_linux': False},
                {'version': '0.16.1-beta.1', 'prerelease': False, 'recommended_stable': '0.16.0', 'build_linux': False},
                'v0.16.1-beta.1',
            )
        self.assertEqual(self.api.writes, [])
    def test_same_version_main_push_never_builds_even_with_product_changes(self):
        # PR CI and local FULL/RELEASE cover ordinary merges; Actions builds only a new version.
        before_sha, head_sha = 'c' * 40, 'e' * 40
        repo = self.folder / 'same-version-product-change'
        self._write_repo_version_tree(repo, '0.16.1-beta.1')
        self.api.set_commit_files(before_sha, '0.16.1-beta.1', extra_cargo='old-feature = []\n')
        self.api.fail_get = lambda path: (AssertionError(f'unexpected post-merge verification lookup: {path}')
                                          if path.startswith(('/actions/', '/git/trees/', '/commits/')) else None)
        published = dict(draft=False, id=150, tag_name='v0.16.1-beta.1', body='published')
        draft = dict(published, id=151, draft=True, target_commitish=head_sha, body=r.marker({'sha': head_sha}))
        # Without a Release, or with a draft of this commit, the merge must not publish the version either.
        for self.api.release, reason in ((published, 'existing_published_tag_no_release_needed'),
                                         (None, 'unpublished_version_unchanged'), (draft, 'unpublished_version_unchanged')):
            outputs, _ = self._run_plan_cli(repo, head_sha, ['--event-name', 'push', '--before', before_sha])
            self.assertEqual((outputs['run_release'], outputs['run_full_tests'], outputs['publish'], outputs['reason']),
                             ('false', 'false', 'false', reason))
        self.assertEqual(self.api.writes, [])
    def test_ci_skips_documentation_only_pull_requests(self):
        workflow = (r.ROOT / '.github/workflows/ci.yml').read_text(encoding='utf-8')
        trigger = workflow.split('\non:\n', 1)[1].split('\npermissions:', 1)[0]
        self.assertNotIn('paths', trigger)
        excluded = re.findall(r"':\(exclude,glob\)([^']+)'", workflow)
        self.assertEqual(excluded, ['*.md', 'docs/**', '.github/ISSUE_TEMPLATE/**',
                                    '.github/pull_request_template.md', '.gitignore'])
        self.assertIn("\n  unit-tests:\n    needs: changes\n"
                      "    if: ${{ !cancelled() && needs.changes.outputs.docs_only != 'true' }}\n", workflow)
        self.assertIn('  workflow_dispatch:', trigger)
        self.assertIn('pwsh -File scripts/test.ps1 -Level CI -CiSafe', workflow)
    def test_release_channel_recommended_stable_change_on_published_tag_fails_closed(self):
        repo = self.folder / 'channel-recommended-stable'
        before_sha, head_sha, pr_head_sha = 'c' * 40, 'e' * 40, '1' * 40
        self._write_repo_version_tree(repo, '0.16.1-beta.1', recommended_stable='0.16.1')
        self.api.release = dict(draft=False, id=142, tag_name='v0.16.1-beta.1', body='published beta.1')
        self.api.set_commit_files(before_sha, '0.16.1-beta.1', recommended_stable='0.16.0')
        self.api.set_merged_pr(head_sha, pr_head_sha, pr_number=142)
        with self.assertRaisesRegex(ValueError, r'release_channel_policy_conflict.*recommended_stable.*bump to a new version'):
            self._run_plan_cli(repo, head_sha, ['--event-name', 'push', '--before', before_sha])
        self.assertEqual(self.api.writes, [])
    def test_release_channel_refuses_enabling_linux(self):
        repo = self.folder / 'channel-build-linux'
        self._write_repo_version_tree(repo, '0.16.1-beta.1', build_linux=True)
        with self.assertRaisesRegex(ValueError, r'release_channel_policy_conflict.*build_linux must be false'):
            self._run_plan_cli(repo, 'e' * 40, ['--event-name', 'workflow_dispatch', '--verify'])
        self.assertEqual(self.api.writes, [])
    def test_release_channel_unknown_field_on_published_tag_fails_closed(self):
        before_sha, head_sha, pr_head_sha = 'c' * 40, 'e' * 40, '1' * 40
        self.api.release = dict(draft=False, id=144, tag_name='v0.16.1-beta.1', body='published beta.1')
        self.api.set_merged_pr(head_sha, pr_head_sha, pr_number=144)
        # Unknown field added in current commit.
        repo = self.folder / 'channel-unknown-current'
        self._write_repo_version_tree(repo, '0.16.1-beta.1', extra_channel={'rollout_tier': 'canary'})
        self.api.set_commit_files(before_sha, '0.16.1-beta.1')
        with self.assertRaisesRegex(ValueError, r'release_channel_policy_conflict.*unknown.*rollout_tier'):
            self._run_plan_cli(repo, head_sha, ['--event-name', 'push', '--before', before_sha])
        # Direct plan_release call with extra unknown key must also fail closed.
        config_with_unknown = dict(self.config, rollout_tier='canary')
        with self.assertRaisesRegex(ValueError, r'release_channel_policy_conflict.*unknown.*rollout_tier'):
            r.plan_release(self.api, config_with_unknown, verify=False, event_name='push', before=before_sha)
        # Unknown field present in before commit must also fail closed.
        repo_clean = self.folder / 'channel-unknown-before'
        self._write_repo_version_tree(repo_clean, '0.16.1-beta.1')
        self.api.set_commit_files(before_sha, '0.16.1-beta.1', extra_channel={'legacy_flag': True})
        with self.assertRaisesRegex(ValueError, r'release_channel_policy_conflict.*unknown.*legacy_flag'):
            self._run_plan_cli(repo_clean, head_sha, ['--event-name', 'push', '--before', before_sha])
        self.assertEqual(self.api.writes, [])
    def test_release_channel_other_non_version_setting_changes_fail_closed(self):
        before_sha, head_sha, pr_head_sha = 'c' * 40, 'e' * 40, '1' * 40
        self.api.release = dict(draft=False, id=145, tag_name='v0.16.1-beta.1', body='published beta.1')
        self.api.set_merged_pr(head_sha, pr_head_sha, pr_number=145)
        # Multiple non-version settings changed together.
        repo_multi = self.folder / 'channel-multi-change'
        self._write_repo_version_tree(repo_multi, '0.16.1', prerelease=False, recommended_stable='0.16.1')
        self.api.release = dict(draft=False, id=145, tag_name='v0.16.1', body='published')
        self.api.set_commit_files(before_sha, '0.16.1', prerelease=True, recommended_stable='0.16.0')
        with self.assertRaisesRegex(ValueError, r'release_channel_policy_conflict'):
            self._run_plan_cli(repo_multi, head_sha, ['--event-name', 'push', '--before', before_sha])
        # Missing required non-version field or invalid value fails closed.
        repo_missing = self.folder / 'channel-missing-field'
        self._write_repo_version_tree(repo_missing, '0.16.1-beta.1', channel_override={
            'version': '0.16.1-beta.1', 'prerelease': True, 'build_linux': False,
        })
        with self.assertRaisesRegex(ValueError, r'release_channel_policy_conflict.*missing.*recommended_stable'):
            self._run_plan_cli(repo_missing, head_sha, ['--event-name', 'push', '--before', before_sha])
        # Generic full-object comparison: even if a future non-version policy key is allowlisted, changing it fails closed.
        extended_keys = r.RELEASE_CHANNEL_KEYS | {'update_channel_note'}
        with mock.patch.object(r, 'RELEASE_CHANNEL_KEYS', extended_keys):
            repo_ext = self.folder / 'channel-future-setting'
            self._write_repo_version_tree(repo_ext, '0.16.1-beta.1', extra_channel={'update_channel_note': 'hotfix'})
            self.api.set_commit_files(before_sha, '0.16.1-beta.1', extra_channel={'update_channel_note': 'default'})
            with self.assertRaisesRegex(ValueError, r'release_channel_policy_conflict.*update_channel_note'):
                self._run_plan_cli(repo_ext, head_sha, ['--event-name', 'push', '--before', before_sha])
            # Strict type comparison: False vs 0 must not be treated as equal.
            repo_type = self.folder / 'channel-future-type'
            self._write_repo_version_tree(repo_type, '0.16.1-beta.1', extra_channel={'update_channel_note': 0})
            self.api.set_commit_files(before_sha, '0.16.1-beta.1', extra_channel={'update_channel_note': False})
            with self.assertRaisesRegex(ValueError, r'release_channel_policy_conflict.*update_channel_note'):
                self._run_plan_cli(repo_type, head_sha, ['--event-name', 'push', '--before', before_sha])
        self.assertEqual(self.api.writes, [])
    def test_github_download_artifact_strips_authorization_on_redirect(self):
        client = r.GitHub('tavricccc/featherkey', 'secret-token')
        redirect_url = 'https://pipelines.actions.githubusercontent.com/signed-zip'
        captured_requests = []
        class FakeResponse(io.BytesIO):
            def __enter__(self): return self
            def __exit__(self, *args): self.close()
        class FakeOpener:
            def open(self, req, timeout=60):
                captured_requests.append(('api', req.full_url, dict(req.header_items())))
                raise urllib.error.HTTPError(
                    req.full_url, 302, 'Found', {'Location': redirect_url}, io.BytesIO(b'')
                )
        def fake_urlopen(req, timeout=60):
            captured_requests.append(('blob', req.full_url, dict(req.header_items())))
            return FakeResponse(b'PK-zip-bytes')
        with mock.patch.object(r.urllib.request, 'build_opener', return_value=FakeOpener()), \
             mock.patch.object(r.urllib.request, 'urlopen', side_effect=fake_urlopen):
            data = client.download_artifact(15211522986)
        self.assertEqual(data, b'PK-zip-bytes')
        self.assertEqual(captured_requests[0][1], 'https://api.github.com/repos/tavricccc/featherkey/actions/artifacts/15211522986/zip')
        self.assertIn('Authorization', captured_requests[0][2])
        self.assertEqual(captured_requests[1][1], redirect_url)
        self.assertNotIn('Authorization', captured_requests[1][2])
        class MissingOpener:
            def open(self, req, timeout=60):
                raise urllib.error.HTTPError(req.full_url, 404, 'Not Found', {}, io.BytesIO(b''))
        with mock.patch.object(r.urllib.request, 'build_opener', return_value=MissingOpener()):
            self.assertIsNone(client.download_artifact(15211522986))
        class ForbiddenOpener:
            def open(self, req, timeout=60):
                raise urllib.error.HTTPError(req.full_url, 403, 'Forbidden', {}, io.BytesIO(b''))
        with mock.patch.object(r.urllib.request, 'build_opener', return_value=ForbiddenOpener()):
            with self.assertRaises(urllib.error.HTTPError):
                client.download_artifact(15211522986)
    def test_pr139_version_bump_to_new_tag_runs_full_release_and_publishes(self):
        repo = self.folder / 'pr139'
        before_sha, head_sha = 'e' * 40, 'f' * 40
        self._write_repo_version_tree(repo, '0.16.1-beta.2', extra_cargo='rerank-timing = []\n')
        self.api.set_commit_files(before_sha, '0.16.1-beta.1', extra_cargo='rerank-timing = []\n')
        self.api.set_merged_pr(head_sha, '6'*40, pr_number=139, base_sha=before_sha)
        with mock.patch.dict(os.environ, {'GITHUB_REF_NAME': 'pr/release-workflow-parallelization'}):
            outputs, _ = self._run_plan_cli(repo, head_sha, ['--event-name', 'push', '--before', before_sha])
        self.assertEqual(outputs, {
            'tag': 'v0.16.1-beta.2',
            'run_release': 'true',
            'run_full_tests': 'true',
            'reuse_source_commit': before_sha,
            'publish': 'true',
            'reason': 'new_release_required',
        })
        self.assertEqual(
            self._eval_parent_workflow(True, True),
            {'windows': True, 'resume': False, 'publish': True},
        )
    def test_new_version_direct_push_cannot_publish_without_merged_pr_source(self):
        before='6'*40
        self.api.set_commit_files(before,'0.16.0-beta.1')
        decision=r.plan_release(self.api,self.config,event_name='push',before=before)
        self.assertEqual((decision['run_release'],decision['run_full_tests'],decision['publish']),(True,True,False))
    def test_push_with_unreadable_before_never_publishes(self):
        self.api.set_merged_pr(self.config['sha'],'7'*40,base_sha='e'*40)
        draft=dict(id=7,draft=True,tag_name=self.config['tag'],target_commitish=self.config['sha'],body=r.marker(self.config))
        for before,self.api.release in [('d'*40,None),('0'*40,None),('d'*40,draft)]:
            with self.subTest(before=before,release=self.api.release):
                decision=r.plan_release(self.api,self.config,event_name='push',before=before)
                self.assertEqual((decision['run_full_tests'],decision['publish'],decision['reason']),(True,False,'version_change_unverified'))
                self.assertIn('before_commit_unavailable',decision['detail'])
    def test_push_with_foreign_draft_verifies_without_touching_it(self):
        self.api.release=dict(id=7,draft=True,tag_name=self.config['tag'],target_commitish='9'*40,
                              body='notes\n\n'+r.marker(dict(self.config,sha='9'*40)))
        decision=r.plan_release(self.api,self.config,event_name='push',before='b'*40)
        self.assertEqual((decision['run_release'],decision['run_full_tests'],decision['publish'],decision['reason']),
                         (True,True,False,'draft_source_differs_release_unpublished'))
        self.assertEqual(self.api.writes,[])
        with self.assertRaisesRegex(ValueError,'Draft source is missing or differs'):
            r.plan_release(self.api,self.config,event_name='workflow_dispatch')
    def test_manual_verify_runs_full_acceptance_even_when_tag_is_published(self):
        repo = self.folder / 'manual-verify'
        self._write_repo_version_tree(repo, '0.16.1-beta.2')
        self.api.release = dict(draft=False, id=139, tag_name='v0.16.1-beta.2', body='published beta.2')
        self.api.request = lambda *args: self.fail('verify mode must not contact GitHub')
        outputs, gh_cls = self._run_plan_cli(repo, 'a' * 40, ['--event-name', 'workflow_dispatch', '--verify'])
        gh_cls.assert_not_called()
        self.assertEqual(outputs, {
            'tag': 'v0.16.1-beta.2',
            'run_release': 'true',
            'run_full_tests': 'true',
            'reuse_source_commit': '',
            'publish': 'false',
            'reason': 'verify_requested',
        })
        self.assertEqual(
            self._eval_parent_workflow(True, False),
            {'windows': True, 'resume': False, 'publish': False},
        )
    def test_manual_publish_on_published_tag_does_not_rerun_release(self):
        repo = self.folder / 'manual-publish-existing'
        self._write_repo_version_tree(repo, '0.16.1-beta.2')
        self.api.release = dict(draft=False, id=139, tag_name='v0.16.1-beta.2', body='published beta.2')
        outputs, _ = self._run_plan_cli(repo, 'a' * 40, ['--event-name', 'workflow_dispatch'])
        self.assertEqual(outputs, {
            'tag': 'v0.16.1-beta.2',
            'run_release': 'false',
            'run_full_tests': 'false',
            'reuse_source_commit': '',
            'publish': 'false',
            'reason': 'existing_published_tag_no_release_needed',
        })
    def test_version_change_pointing_to_existing_published_tag_is_refused(self):
        before_sha = 'b' * 40
        self.api.release = dict(draft=False, id=99, tag_name=self.config['tag'], body='already published')
        for before_version in ['0.16.0-beta.1', '0.16.1-beta.1']:
            with self.subTest(before_version=before_version):
                self.api.set_commit_files(before_sha, before_version)
                with self.assertRaisesRegex(ValueError, 'version_tag_conflict'):
                    r.plan_release(self.api, self.config, verify=False, event_name='push', before=before_sha)
        self.assertEqual(self.api.writes, [])
    def test_same_source_draft_release_runs_and_resumes_in_plan(self):
        self.api.release = dict(
            id=7, draft=True, tag_name=self.config['tag'],
            target_commitish=self.config['sha'],
            body='Public release notes\n\n' + r.marker(self.config),
        )
        self.api.set_commit_files('b' * 40, '0.16.0-beta.1')
        for event_name, before in [('push', 'b' * 40), ('workflow_dispatch', '')]:
            with self.subTest(event_name=event_name):
                decision = r.plan_release(self.api, self.config, verify=False, event_name=event_name, before=before)
                self.assertEqual(decision, {'run_release': True, 'run_full_tests': True, 'publish': True, 'reason': 'draft_release_resume_required'})
    def test_plan_api_failure_fails_closed_without_skipping(self):
        http_502 = urllib.error.HTTPError('https://api.github.com/repos/o/r/releases/tags/v0.16.0-beta.2', 502, 'Bad Gateway', {}, None)
        self.api.fail_get = lambda path: http_502 if '/releases/tags/' in path else None
        with self.assertRaises(urllib.error.HTTPError):
            r.plan_release(self.api, self.config, verify=False, event_name='push', before='b' * 40)
        self.api.fail_get = None
        self.api.release = dict(draft=False, id=1, tag_name=self.config['tag'], body='published')
        self.api.fail_get = lambda path: OSError('network down') if path.startswith('/contents/') else None
        with self.assertRaises(OSError):
            r.plan_release(self.api, self.config, verify=False, event_name='push', before='b' * 40)
    def test_unavailable_before_commit_fails_closed_on_published_tag(self):
        self.api.release = dict(draft=False, id=1, tag_name=self.config['tag'], body='published')
        missing_sha = 'd' * 40
        for label, before in [
            ('empty', ''),
            ('zero_sha', '0' * 40),
            ('invalid_sha', 'not-a-commit'),
            ('missing_404', missing_sha),
        ]:
            with self.subTest(case=label):
                with self.assertRaisesRegex(ValueError, 'before_commit_unavailable'):
                    r.plan_release(self.api, self.config, verify=False, event_name='push', before=before)
        # Corrupted or mismatched version metadata at before commit must also fail closed.
        bad_sha = 'e' * 40
        self.api.set_commit_files(bad_sha, self.config['version'])
        self.api.files[bad_sha]['ui/Shanjie.UI.csproj'] = '<Project><PropertyGroup><Version>0.16.9</Version></PropertyGroup></Project>'
        with self.assertRaisesRegex(ValueError, 'before_commit_unavailable'):
            r.plan_release(self.api, self.config, verify=False, event_name='push', before=bad_sha)
        self.api.files[bad_sha]['ui/Shanjie.UI.csproj'] = {'type': 'file', 'encoding': 'none', 'content': 'raw'}
        with self.assertRaisesRegex(ValueError, 'before_commit_unavailable'):
            r.plan_release(self.api, self.config, verify=False, event_name='push', before=bad_sha)
        with self.assertRaisesRegex(ValueError, 'Unsupported release plan event'):
            r.plan_release(self.api, self.config, verify=False, event_name='pull_request', before='b' * 40)
    def test_windows_release_jobs_keep_their_gates(self):
        jobs = {}
        for name in ['release-windows.yml']:
            workflow = (r.ROOT / '.github/workflows' / name).read_text(encoding='utf-8')
            sections = re.split(r'^  ([A-Za-z][A-Za-z0-9-]*):\n', workflow.split('\njobs:\n', 1)[1], flags=re.M)
            platform = dict(zip(sections[1::2], sections[2::2]))
            self.assertFalse(set(jobs) & set(platform))
            jobs.update(platform)
        dependencies = {}
        for name, body in jobs.items():
            match = re.search(r'^    needs: (.+)$', body, re.M)
            dependencies[name] = [job.strip() for job in match[1].strip('[]').split(',')] if match else []
        levels = {}
        while len(levels) < len(jobs):
            ready = {name: 1 + max((levels[parent] for parent in parents), default=0)
                     for name, parents in dependencies.items()
                     if name not in levels and all(parent in levels for parent in parents)}
            self.assertTrue(ready, 'Workflow dependencies must be complete and acyclic')
            levels.update(ready)
        self.assertEqual(levels['package'], 5)
        self.assertNotIn('release-ready', jobs)
        self.assertIn('name: CTest', jobs['seal'])
        self.assertIn('name: ${{ matrix.name }}', jobs['CTest'])
        self.assertIn('fromJSON(needs.seal.outputs.matrix)', jobs['CTest'])
        self.assertIn('max-parallel: 12', jobs['CTest'])
        self.assertIn('Upload FAST and x64 Cargo group evidence', jobs['seal'])
        self.assertIn('fail-fast: ${{ !inputs.diagnose }}', jobs['CTest'])
        self.assertIn('if: ${{ !inputs.diagnose }}', jobs['aggregate'])
        self.assertIn('if: ${{ !inputs.diagnose }}', jobs['package'])
        self.assertIn("matrix.phase == 'Core' && 'Shard' || 'Verify'", jobs['CTest'])
        self.assertEqual(dependencies['aggregate'], ['CTest'])
        self.assertFalse(any(name.startswith('z-linux') for name in jobs))
    def test_first_publication_is_draft_until_both_assets_verify(self):
        r.publish(self.api, self.config, self.folder)
        self.assertEqual(self.api.writes[0][2]['draft'], True)
        self.assertFalse(self.api.release['draft'])
        self.assertTrue(self.api.release['prerelease'])
        self.assertEqual(self.api.writes[-1][2]['make_latest'], 'false')
        self.assertEqual(len(self.api.uploads), len(r.ASSET_NAMES))
    def test_partial_upload_and_whole_workflow_retry_resume(self):
        self.api.fail_upload = self.package.name + '.sha256'
        with self.assertRaises(OSError): r.publish(self.api, self.config, self.folder)
        self.assertTrue(self.api.release['draft'])
        self.assertTrue(r.plan(self.api, self.config, False))
        self.api.fail_upload = None
        r.publish(self.api, self.config, self.folder)
        self.assertEqual(len(self.api.uploads), len(r.ASSET_NAMES))
        self.assertEqual(sum(m == 'POST' for m, _, _ in self.api.writes), 1)
        self.assertFalse(self.api.release['draft'])
    def test_publication_failure_retries_without_reuploading(self):
        self.api.fail_publish = True
        with self.assertRaises(OSError): r.publish(self.api, self.config, self.folder)
        self.assertTrue(self.api.release['draft'])
        self.api.fail_publish = False
        r.publish(self.api, self.config, self.folder)
        self.assertEqual(len(self.api.uploads), len(r.ASSET_NAMES))
    def test_published_release_is_never_modified(self):
        self.api.release = dict(draft=False, id=1, body='existing public release')
        self.assertFalse(r.plan(self.api, self.config, False))
        r.publish(self.api, self.config, self.folder)
        self.assertEqual(self.api.writes, [])
        self.assertEqual(self.api.uploads, [])
    def test_foreign_or_unmarked_draft_cannot_be_resumed(self):
        for body in ['', '<!-- shanjie-release-source:' + 'b'*40 + ' -->']:
            self.api.release = dict(draft=True, body=body, target_commitish=self.config['sha'], tag_name=self.config['tag'])
            with self.assertRaises(ValueError): r.publish(self.api, self.config, self.folder)
        self.assertEqual(self.api.writes, [])
    def test_existing_tag_for_another_source_is_refused(self):
        self.api.ref = {'object': {'type': 'commit', 'sha': 'b'*40}}
        with self.assertRaises(ValueError): r.plan(self.api, self.config, False)
        self.assertEqual(self.api.writes, [])
    def test_incomplete_platforms_do_not_create_a_draft(self):
        (self.package.parent / 'release-source.json').unlink()
        with self.assertRaises(ValueError): r.publish(self.api, self.config, self.folder)
        self.assertEqual(self.api.writes, [])
    def test_changed_artifacts_do_not_create_a_draft(self):
        self.package.write_bytes(b'changed')
        with self.assertRaises(ValueError): r.publish(self.api, self.config, self.folder)
        self.assertEqual(self.api.writes, [])
    def test_conflicting_remote_asset_stays_private_without_overwrite(self):
        self.api.fail_publish = True
        with self.assertRaises(OSError): r.publish(self.api, self.config, self.folder)
        self.api.fail_publish = False
        self.api.assets[0]['digest'] = 'sha256:' + '0'*64
        count = len(self.api.writes)
        with self.assertRaises(ValueError): r.publish(self.api, self.config, self.folder)
        self.assertEqual(len(self.api.writes), count)
        self.assertEqual(len(self.api.uploads), len(r.ASSET_NAMES))
        self.assertTrue(self.api.release['draft'])
    def test_draft_found_only_by_listing_is_resumed_not_recreated(self):
        self.api.fail_upload = self.package.name + '.sha256'
        with self.assertRaises(OSError): r.publish(self.api, self.config, self.folder)
        self.api.fail_upload = None
        r.publish(self.api, self.config, self.folder)  # the fake refuses a second POST
        self.assertEqual(sum(m == 'POST' for m, _, _ in self.api.writes), 1)
        self.assertFalse(self.api.release['draft'])
    def test_two_drafts_for_one_tag_require_review(self):
        body = 'notes ' + r.marker(self.config)
        self.api.release = dict(id=1, draft=True, body=body, target_commitish=self.config['sha'], tag_name=self.config['tag'])
        self.api.extra = [dict(self.api.release, id=2)]
        with self.assertRaises(ValueError): r.publish(self.api, self.config, self.folder)
        self.assertEqual(self.api.writes, [])
    def test_stable_channel_becomes_latest_only_after_verification(self):
        self.config['prerelease'] = False
        r.publish(self.api, self.config, self.folder)
        self.assertEqual(self.api.writes[-1][2]['make_latest'], 'true')

if __name__ == '__main__':
    unittest.main()
