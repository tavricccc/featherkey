"""An in-memory GitHub API for the release self-tests."""
import base64, copy, hashlib, json, urllib.parse
import release as r
import release_evidence as ev


class FakeGitHub:
    def __init__(self):
        self.repository = 'tavricccc/featherkey'
        self.repository_id = 1418506561
        self.release = None
        self.extra = []
        self.assets = []
        self.ref = None
        self.files = {}
        self.commit_pulls = {}
        self.run_jobs = {}
        self.run_artifacts = {}
        self.artifact_zips = {}
        self.git_commits = {}
        self.fail_get = None
        self.fail_download = None
        self.writes = []
        self.uploads = []
        self.fail_upload = None
        self.fail_publish = False
        self.release_runs = []
    def set_commit_files(self, sha, version, prerelease=None, recommended_stable='0.16.0',
                         build_linux=False, extra_cargo='', extra_channel=None, channel_override=None):
        if prerelease is None:
            prerelease = '-beta.' in version
        channel_data = {
            'version': version,
            'prerelease': prerelease,
            'recommended_stable': recommended_stable,
            'build_linux': build_linux,
        }
        if extra_channel:
            channel_data.update(extra_channel)
        if channel_override is not None:
            channel_data = copy.deepcopy(channel_override)
        channel = json.dumps(channel_data, indent=2) + '\n'
        cargo = (f'[package]\nname = "shanjie-windows"\nversion = "{version}"\nedition = "2021"\n\n'
                 f'[features]\ninput-diagnostics = []\n{extra_cargo}')
        lock = f'version = 4\n\n[[package]]\nname = "shanjie-windows"\nversion = "{version}"\n'
        csproj = f'<Project Sdk="Microsoft.NET.Sdk">\n  <PropertyGroup>\n    <Version>{version}</Version>\n  </PropertyGroup>\n</Project>\n'
        self.files[sha] = {
            'RELEASE-CHANNEL.json': channel,
            'windows/Cargo.toml': cargo,
            'windows/Cargo.lock': lock,
            'ui/Shanjie.UI.csproj': csproj,
        }
    def set_merged_pr(self, sha, head_sha, pr_number=138, base_ref='main', base_sha='c' * 40,
                      head_ref='feat/sync-upstream-reading-refills', head_repository='HolyBearTW/featherkey',
                      merged_at='2026-11-27T15:37:17Z'):
        head_files = self.files.setdefault(sha, {})
        for rel_path in ev.VERSION_FILES:
            if rel_path in self.files.get(base_sha, {}):
                head_files.setdefault(rel_path, self.files[base_sha][rel_path])
        self.commit_pulls[sha] = [{
            'number': pr_number,
            'state': 'closed',
            'merged_at': merged_at,
            'merge_commit_sha': sha,
            'base': {'ref': base_ref, 'sha': base_sha},
            'head': {'ref': head_ref, 'sha': head_sha, 'repo': {'full_name': head_repository}},
        }]
    def download_artifact(self, artifact_id, max_bytes=1024 * 1024):
        if self.fail_download and self.fail_download(artifact_id):
            raise self.fail_download(artifact_id)
        return self.artifact_zips.get(artifact_id)
    def request(self, method, path, body=None):
        if method == 'GET':
            if self.fail_get and self.fail_get(path):
                raise self.fail_get(path)
            if path.startswith('/git/trees/'):
                commit = path.split('/git/trees/', 1)[1].split('?', 1)[0]
                files = self.files.get(commit)
                if files is None:
                    return None
                return {'truncated': False, 'tree': [
                    {'path': p, 'mode': '100644', 'type': 'blob',
                     'sha': hashlib.sha1(data.encode() if isinstance(data, str) else data).hexdigest()}
                    for p, data in sorted(files.items())
                ]}
            # GitHub's tag lookup returns only published releases; drafts have no tag yet.
            if '/releases/tags/' in path:
                return copy.deepcopy(self.release) if self.release and not self.release['draft'] else None
            if path.startswith('/releases?'):
                page = int(path.split('page=')[-1]) if '&page=' in path else 1
                items = [copy.deepcopy(r) for r in ([self.release] if self.release else []) + self.extra]
                return items if page == 1 else []
            if '/git/ref/tags/' in path: return self.ref
            if '/assets?' in path: return copy.deepcopy(self.assets)
            if path.startswith('/commits/') and '/pulls' in path:
                parsed = urllib.parse.urlsplit(path)
                sha = parsed.path.removeprefix('/commits/').removesuffix('/pulls')
                pulls = self.commit_pulls.get(sha, [])
                return copy.deepcopy(pulls)
            if path.startswith('/actions/workflows/release.yml/runs'):
                return {'workflow_runs': copy.deepcopy(self.release_runs)}
            if path.startswith('/actions/runs/') and '/jobs' in path:
                parsed = urllib.parse.urlsplit(path)
                run_id = int(parsed.path.removeprefix('/actions/runs/').split('/')[0])
                jobs = self.run_jobs.get(run_id)
                if jobs is None:
                    return None
                if isinstance(jobs, dict):
                    return copy.deepcopy(jobs)
                return {'jobs': copy.deepcopy(jobs)}
            if path.startswith('/actions/runs/') and '/artifacts' in path:
                parsed = urllib.parse.urlsplit(path)
                run_id = int(parsed.path.removeprefix('/actions/runs/').removesuffix('/artifacts'))
                items = self.run_artifacts.get(run_id)
                if items is None:
                    return {'total_count': 0, 'artifacts': []}
                if isinstance(items, dict):
                    return copy.deepcopy(items)
                return {'total_count': len(items), 'artifacts': copy.deepcopy(items)}
            if path.startswith('/git/commits/'):
                sha = path.removeprefix('/git/commits/').split('?', 1)[0]
                commit = self.git_commits.get(sha)
                return copy.deepcopy(commit) if commit is not None else None
            if path.startswith('/contents/'):
                parsed = urllib.parse.urlsplit(path)
                rel = urllib.parse.unquote(parsed.path.removeprefix('/contents/'))
                ref = urllib.parse.parse_qs(parsed.query).get('ref', [''])[0]
                raw = self.files.get(ref, {}).get(rel)
                if raw is None:
                    return None
                if isinstance(raw, dict):
                    return copy.deepcopy(raw)
                raw_bytes = raw.encode('utf-8') if isinstance(raw, str) else raw
                encoded = base64.encodebytes(raw_bytes).decode('ascii')
                return {'type': 'file', 'encoding': 'base64', 'content': encoded}
            raise AssertionError(path)
        self.writes.append((method, path, body))
        if method == 'POST':
            if self.release: raise AssertionError('second draft created')
            self.release = dict(body, id=1)
        elif method == 'PATCH':
            if self.fail_publish: raise OSError('publication failed')
            self.release.update(body)
        else: raise AssertionError(method)
        return copy.deepcopy(self.release)
    def upload(self, release, path):
        if self.fail_upload == path.name: raise OSError('upload failed')
        self.uploads.append(path.name)
        asset = dict(name=path.name, size=path.stat().st_size, digest='sha256:' + r.filehash(path), state='uploaded')
        self.assets.append(asset)
        return copy.deepcopy(asset)
