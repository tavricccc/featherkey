"""Release evidence, reuse and CI partitions against offline fixtures; never contacts GitHub."""
import copy, io, json, os, pathlib, tempfile, unittest, zipfile
from unittest import mock
import release_ci as ci
import release_evidence as ev
import release_partitions as partitions
from fake_github import FakeGitHub

class ReleaseEvidenceTests(unittest.TestCase):
    """Offline provenance/equivalence fixtures; these are not product acceptance."""
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix='release-evidence-')
        self.addCleanup(self.temp.cleanup)
        self.root = pathlib.Path(self.temp.name)
        self.old_commit, self.new_commit = '1'*40, '2'*40
        self.snapshot_id = 'a'*32
        event=self.root/'event.json';event.write_text(json.dumps(dict(before=self.old_commit)))
        event_env=mock.patch.dict(os.environ,dict(GITHUB_EVENT_PATH=str(event)))
        event_env.start();self.addCleanup(event_env.stop)
        self.api = FakeGitHub()
        self.api.set_commit_files(self.old_commit, '0.16.1-beta.1')
        self.api.set_commit_files(self.new_commit, '0.16.1-beta.2')
        workflow=b'trusted release workflow\n'
        for commit in (self.old_commit,self.new_commit):
            self.api.files[commit]['.github/workflows/release.yml']=workflow
        (self.root/'.github/workflows').mkdir(parents=True)
        (self.root/'.github/workflows/release.yml').write_bytes(workflow)
        self.fp = ev.remote_fingerprint(self.api, self.old_commit)
        self.assertEqual(self.fp, ev.remote_fingerprint(self.api, self.new_commit))
        self.environment = {
            'ImageVersion': '20261128.1', 'ImageOS': 'win2025', 'os': '10.0.26100',
            'machine': 'AMD64', 'workspace': 'D:/a/shanjie/shanjie', 'rustc': 'rustc fixture',
            'cargo': 'cargo fixture', 'cmake': 'cmake fixture', 'pwsh': 'pwsh fixture',
            'logical_processors': 4, 'native_toolchain': 'one toolchain',
            'system_dlls': {'ntdll.dll': 'd'*64},
            'cpu_id':'cpu-id', 'cpu_name':'CPU virtualized', 'cpu_max_clock_mhz':3000,
            'memory_total_bytes':16*1024**3, 'memory_available_bytes':10*1024**3,
            'background_cpu_percent':8, 'timing_runner_class':None,
        }
        names = ['core','engine_pred_async','engine_cap','engine_lm','engine_replay','engine_newword','kn_tiny'] + [f'suite_{i}' for i in range(33)]
        binaries = [{'name': n, 'executable': f'test/core/{n}.exe', 'cases': [n+'::case']} for n in names]
        shards = [{'id':'cap','tests':['engine_cap']},
                  {'id':'mixed','tests':['core','engine_pred_async'] + [n for n in names if n.startswith('suite_')]},
                  {'id':'share','tests':['kn_tiny']},
                  {'id':'latency','tests':['engine_lm','engine_replay','engine_newword']}]
        self.bundle = dict(schema=1, commit=self.old_commit, source_fingerprint='f'*64,
                           toolchain='same Rust, MSVC, SDK and Cargo build settings',
                           source_key='e'*64, manifest_directory='D:/a/shanjie/build/test/core',
                           skip_arguments=['--skip','online_only'], binaries=binaries, shards=shards,
                           files={b['executable']: ev.sha256(b['name'].encode()) for b in binaries})
        self.files = {'source-bundle.json': json.dumps(self.bundle).encode()}
        snapshot = dict(schema=1, id=self.snapshot_id,
                        source=dict(commit=self.old_commit, version='0.16.1-beta.1', clean=True),
                        files={'core-tests/'+p: d for p,d in self.bundle['files'].items()})
        snapshot['files']['core-tests/bundle.json'] = ev.sha256(self.files['source-bundle.json'])
        self.files['source-snapshot.json'] = json.dumps(snapshot).encode()
        seal = ev.sha256(self.files['source-snapshot.json'])
        prefix = f'build/reports/release-parallel-{self.snapshot_id}'
        for shard in shards:
            rows = []
            for name in shard['tests']:
                stdout = f'test {name}::case ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\n'.encode()
                self.files[f'{prefix}/core/{shard["id"]}/{name}.txt'] = stdout
                self.files[f'{prefix}/core/{shard["id"]}/{name}.err'] = b''
                threads = 1 if name.startswith(('engine_lm','engine_replay','engine_newword')) else 4
                rows.append(dict(name=name, status='passed', exit_code=0, executed=True, reused=False,
                                 evidence_mode='executed', duration_seconds=1.25, threads=threads, processes=1,
                                 arguments=self.bundle['skip_arguments']+[f'--test-threads={threads}'],
                                 executable_sha256=self.bundle['files'][f'test/core/{name}.exe'],
                                 stdout=name+'.txt', stderr=name+'.err', stdout_sha256=ev.sha256(stdout), stderr_sha256=ev.sha256(b'')))
            receipt = dict(schema=1, shard=shard['id'], status='passed', commit=self.old_commit,
                           snapshot_id=self.snapshot_id, snapshot_sha256=seal,
                           bundle_sha256=ev.sha256(self.files['source-bundle.json']), run_id='100',
                           environment=self.environment, results=rows)
            self.files[f'{prefix}/core/{shard["id"]}/receipt.json'] = json.dumps(receipt).encode()
        ctest, selection, results, verification = [], [], [], []
        for preset, name, directory in [('windows-x64','full.dist-data','verify-x64'),
                                        ('windows-x86','release.rust.windows.x86','verify-x86'),
                                        ('windows-x64','full.core-suite','core-junit'),
                                        ('windows-x64','release.package','package-junit')]:
            key = f'{prefix}/{directory}/junit.xml'
            self.files[key] = f'<testsuite><testcase name="{name}" status="run" time="1"/></testsuite>'.encode()
            ctest.append(dict(preset=preset, junit=key, snapshot_id=self.snapshot_id, snapshot_sha256=seal))
            selection.append(dict(preset=preset, name=name))
            results.append(dict(preset=preset, name=name, status='passed', evidence_mode='executed'))
            if directory.startswith('verify-'):
                verification.append(dict(architecture=directory.split('-')[1], root=f'{prefix}/{directory}',
                                         status='passed', commit=self.old_commit, snapshot_id=self.snapshot_id,snapshot_sha256=seal, run_id='100',
                                         files={'junit.xml':ev.sha256(self.files[key])}))
                self.files[f'{prefix}/{directory}/evidence.json']=json.dumps(verification[-1]).encode()
        permit = dict(schema=4, status='tests-passed', release=dict(snapshot_sha256=seal,candidate_id=self.snapshot_id),selection=dict(selected=selection[:-1]))
        self.files[f'{prefix}/packaging-permit.json'] = json.dumps(permit).encode()
        report = dict(schema=4, level='RELEASE', ci_safe=True, status='passed', commit=self.old_commit, version='0.16.1-beta.1',worktree_dirty=False,
                      parallel=dict(run_id='100', core_evidence=f'{prefix}/core', verification=verification),
                      release=dict(candidate_id=self.snapshot_id, snapshot_sha256=seal, architectures=['x64','x86'],packaging_permit=f'{prefix}/packaging-permit.json'),
                      subcases=[dict(name='synthetic-harness',status='passed',attempts=[dict(status='passed')])],
                      ctest=ctest, results=results, selection=dict(selected=selection))
        self.report_key = f'{prefix}/report.json'
        self.files[self.report_key] = json.dumps(report).encode()
        self.att = dict(schema=1, scope='complete-ci-safe-release', evidence_mode='executed',
                        version='0.16.1-beta.1',workflow_sha256=ev.sha256(workflow),
                        test_inventory=[dict(preset=r['preset'],name=r['name'],evidence_mode='executed') for r in results],
                        repository=self.api.repository, commit=self.old_commit, tree='b'*40,
                        test_input_fingerprint=self.fp, snapshot_id=self.snapshot_id, snapshot_sha256=seal,
                        run_id=100, run_attempt=1, required_jobs=list(ev.REQUIRED_JOBS), report=self.report_key)
        self.api.release_runs = [dict(id=100, run_attempt=1, event='push', head_branch='main', head_sha=self.old_commit,
                                     repository=dict(full_name=self.api.repository, id=self.api.repository_id),
                                     head_repository=dict(full_name=self.api.repository), path='.github/workflows/release.yml',
                                     status='completed', conclusion='success')]
        self.api.run_jobs[100] = [dict(name=n, status='completed', conclusion='success', run_attempt=1) for n in ev.REQUIRED_JOBS]
        self.api.git_commits[self.old_commit] = dict(sha=self.old_commit, tree=dict(sha='b'*40))
        self.repack()

    def repack(self):
        self.att['files'] = {p: ev.sha256(data) for p,data in self.files.items()}
        buffer=io.BytesIO()
        with zipfile.ZipFile(buffer,'w',zipfile.ZIP_DEFLATED) as archive:
            for p,data in self.files.items(): archive.writestr(p,data)
            archive.writestr('attestation.json',json.dumps(self.att))
        self.raw=buffer.getvalue()
        self.api.artifact_zips[1000]=self.raw
        self.api.run_artifacts[100]=[dict(id=1000,name='release-test-attestation-100-1',expired=False,
                                        digest='sha256:'+ev.sha256(self.raw),workflow_run=dict(
                                            id=100,repository_id=self.api.repository_id,head_repository_id=self.api.repository_id,
                                            head_sha=self.old_commit,head_branch='main'))]

    def prepare(self):
        self.new_bundle = copy.deepcopy(self.bundle);self.new_bundle['commit']=self.new_commit
        bundle_root=self.root/'current-core';bundle_root.mkdir(exist_ok=True)
        (bundle_root/'bundle.json').write_text(json.dumps(self.new_bundle))
        (self.root/'RELEASE-CHANNEL.json').write_text(json.dumps(dict(version='0.16.1-beta.2',build_linux=False)))
        with mock.patch.dict(os.environ,dict(GITHUB_EVENT_NAME='push',GITHUB_REF='refs/heads/main')), \
             mock.patch.object(ev,'local_fingerprint',return_value=self.fp), \
             mock.patch.object(ev.subprocess,'check_output',return_value=self.new_commit):
            eligible=ev.prepare(self.api,self.root,self.old_commit,bundle_root,self.root/'snapshot/ci-reuse')
        dest=self.root/'snapshot/core-tests';dest.mkdir(parents=True,exist_ok=True)
        (dest/'bundle.json').write_text(json.dumps(self.new_bundle))
        return eligible

    def test_future_version_full_source_and_exact_inputs_permit_only_proven_reuse(self):
        self.assertEqual(self.prepare(), sorted(b['name'] for b in self.bundle['binaries']))
        source=self.root/'snapshot/ci-reuse/source.zip'
        self.assertEqual(source.read_bytes(),self.raw)
        output=self.root/'current-results';output.mkdir()
        row=ev.reuse_row(self.root/'snapshot','kn_tiny',self.environment,output)
        self.assertEqual((row['evidence_mode'],row['executed'],row['reused']),('reused',False,True))
        self.assertEqual((row['source']['run_id'],row['source']['run_attempt'],row['source']['commit']),(100,1,self.old_commit))
        self.assertEqual(row['source']['artifact_digest'],'sha256:'+ev.sha256(self.raw))
        self.assertEqual(source.read_bytes(),self.raw)
        evidence=self.root/'core/share';evidence.mkdir(parents=True)
        (evidence/'receipt.json').write_text(json.dumps(dict(environment=self.environment,results=[row])))
        ev.check_current_core(self.root,self.root/'snapshot',evidence.parent)
        row['source']['run_attempt']=2
        (evidence/'receipt.json').write_text(json.dumps(dict(environment=self.environment,results=[row])))
        with self.assertRaises(ValueError):ev.check_current_core(self.root,self.root/'snapshot',evidence.parent)

    def test_full_main_attestation_writer_preserves_original_receipts_and_rejects_local(self):
        for path,data in self.files.items():
            if path.startswith('build/reports/'):
                dest=self.root/path;dest.parent.mkdir(parents=True,exist_ok=True);dest.write_bytes(data)
        snapshot=self.root/'build/release-snapshots'/self.snapshot_id
        (snapshot/'core-tests').mkdir(parents=True)
        (snapshot/'snapshot.json').write_bytes(self.files['source-snapshot.json'])
        (snapshot/'core-tests/bundle.json').write_bytes(self.files['source-bundle.json'])
        (self.root/'UPSTREAM.json').write_text(json.dumps(dict(commit='3'*40)))
        (self.root/'MODEL-SOURCES.json').write_text('{}')
        env=dict(GITHUB_ACTIONS='true',GITHUB_EVENT_NAME='push',GITHUB_REF='refs/heads/main',
                 GITHUB_REPOSITORY=self.api.repository,GITHUB_RUN_ID='100',GITHUB_RUN_ATTEMPT='1')
        output=self.root/'written'
        with mock.patch.dict(os.environ,env),mock.patch.object(ev,'local_fingerprint',return_value=self.fp),mock.patch.object(ev.subprocess,'check_output',return_value='b'*40):
            self.assertTrue(ev.create(self.root,self.snapshot_id,output))
        for path,data in self.files.items():self.assertEqual((output/path).read_bytes(),data)
        with mock.patch.dict(os.environ,dict(env,GITHUB_ACTIONS='false')):
            with self.assertRaises(ValueError):ev.create(self.root,self.snapshot_id,self.root/'local-rejected')

    def test_pr139_historical_source_without_new_attestation_requires_full(self):
        self.api.run_artifacts[100]=[]
        with self.assertRaisesRegex(ValueError,'attestation missing'):self.prepare()
        self.assertFalse((self.root/'snapshot/ci-reuse/source.json').exists())

    def test_source_run_identity_attempt_status_and_jobs_are_mandatory(self):
        original=copy.deepcopy(self.api.release_runs[0])
        for field,value in [('event','pull_request'),('head_branch','feature'),('head_sha',self.new_commit),
                            ('status','in_progress'),('conclusion','failure'),('conclusion','cancelled'),
                            ('path','.github/workflows/ci.yml'),('repository',dict(full_name='foreign/fork')),
                            ('head_repository',dict(full_name='foreign/fork')),('run_attempt',2)]:
            with self.subTest(field=field,value=value):
                self.api.release_runs[0]=dict(original,**{field:value})
                with self.assertRaises((ValueError,KeyError)):ev.fetch_source(self.api,self.old_commit)
        self.api.release_runs[0]=original
        for conclusion in ('skipped','failure','cancelled'):
            self.api.run_jobs[100][-1]['conclusion']=conclusion
            with self.assertRaises(ValueError):ev.fetch_source(self.api,self.old_commit)
        self.api.run_jobs[100][-1]['conclusion']='success'
        self.api.run_jobs[100].pop(1)
        with self.assertRaises(ValueError):ev.fetch_source(self.api,self.old_commit)

    def test_artifact_provenance_expiry_and_digest_are_mandatory(self):
        original=copy.deepcopy(self.api.run_artifacts[100][0])
        mutations=[dict(expired=True),dict(digest=None),dict(digest='sha256:'+'0'*64),dict(name='old-format'),
                   dict(workflow_run=dict(original['workflow_run'],id=99)),
                   dict(workflow_run=dict(original['workflow_run'],repository_id=99)),
                   dict(workflow_run=dict(original['workflow_run'],head_repository_id=99)),
                   dict(workflow_run=dict(original['workflow_run'],head_sha=self.new_commit))]
        for change in mutations:
            with self.subTest(change=change):
                self.api.run_artifacts[100]=[dict(original,**change)]
                with self.assertRaises(ValueError):ev.fetch_source(self.api,self.old_commit)

    def test_incomplete_failed_reused_or_altered_original_results_are_rejected(self):
        original=copy.deepcopy(self.files)
        for case in ('missing_architecture','failed_junit','missing_package','wrong_snapshot','reused_core','missing_assertion','log_hash','core_count'):
            with self.subTest(case=case):
                self.files=copy.deepcopy(original)
                report=json.loads(self.files[self.report_key])
                if case=='missing_architecture':report['parallel']['verification'].pop()
                elif case=='failed_junit':self.files[report['ctest'][-1]['junit']]=b'<testsuite><testcase name="release.package"><skipped/></testcase></testsuite>'
                elif case=='missing_package':report['ctest'].pop()
                elif case=='wrong_snapshot':report['release']['snapshot_sha256']='0'*64
                else:
                    key=ev.report_key(report['parallel']['core_evidence'])+'/share/receipt.json'
                    receipt=json.loads(self.files[key])
                    if case=='reused_core':receipt['results'][0]['reused']=True
                    elif case=='log_hash':receipt['results'][0]['stdout_sha256']='0'*64
                    elif case=='core_count':receipt['results']=[]
                    else:
                        log=key.rsplit('/',1)[0]+'/'+receipt['results'][0]['stdout']
                        self.files[log]=b'test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\n'
                        receipt['results'][0]['stdout_sha256']=ev.sha256(self.files[log])
                    self.files[key]=json.dumps(receipt).encode()
                self.files[self.report_key]=json.dumps(report).encode();self.repack()
                with self.assertRaises(ValueError):ev.fetch_source(self.api,self.old_commit)

    def test_version_normalization_preserves_all_other_product_and_policy_inputs(self):
        baseline=ev.remote_fingerprint(self.api,self.new_commit)
        files=copy.deepcopy(self.api.files[self.new_commit])
        for path,change in [('windows/src/engine.rs','new behavior'),('windows/Cargo.toml','\n[features]\nnew-feature=[]\n'),
                            ('windows/Cargo.lock','\n[[package]]\nname="dependency"\nversion="2"\n'),
                            ('CMakeLists.txt','\nadd_test(...)'),('scripts/test.ps1','\n# changed controller'),
                            ('scripts/release.py','\n# changed CI generator'),('UPSTREAM.json','new pin'),
                            ('MODEL-SOURCES.json','new model'),('RELEASE-CHANNEL.json','policy')]:
            with self.subTest(path=path):
                self.api.files[self.new_commit]=copy.deepcopy(files)
                if path=='RELEASE-CHANNEL.json':
                    channel=json.loads(files[path]);channel['build_linux']=True
                    self.api.files[self.new_commit][path]=json.dumps(channel)
                else:self.api.files[self.new_commit][path]=files.get(path,'')+change
                self.assertNotEqual(ev.remote_fingerprint(self.api,self.new_commit),baseline)
        self.api.files[self.new_commit]=copy.deepcopy(files)
        self.api.files[self.new_commit]['docs/releases/RELEASE-NOTES-0.16.1-beta.2.md']='approved notes'
        self.api.files[self.new_commit]['Changelog.md']='approved changelog'
        self.assertEqual(ev.remote_fingerprint(self.api,self.new_commit),baseline)
        for field,value in [('prerelease',False),('recommended_stable','0.16.1'),('unknown',True)]:
            self.api.files[self.new_commit]=copy.deepcopy(files)
            channel=json.loads(files['RELEASE-CHANNEL.json']);channel[field]=value
            self.api.files[self.new_commit]['RELEASE-CHANNEL.json']=json.dumps(channel)
            if field=='unknown':
                with self.assertRaises(ValueError):ev.remote_fingerprint(self.api,self.new_commit)
            else:self.assertNotEqual(ev.remote_fingerprint(self.api,self.new_commit),baseline)

    def test_changed_new_binary_source_or_test_inputs_require_full(self):
        bundle_root=self.root/'bundle';bundle_root.mkdir()
        (self.root/'RELEASE-CHANNEL.json').write_text('{"build_linux":false,"version":"0.16.1-beta.2"}')
        for field,value in [('files',{}),('source_key','changed'),('manifest_directory','other root'),('skip_arguments',[]),('toolchain','different MSVC/SDK'),('toolchain','')]:
            changed=dict(self.bundle,**{field:value})
            (bundle_root/'bundle.json').write_text(json.dumps(changed))
            with self.subTest(field=field),mock.patch.dict(os.environ,dict(GITHUB_EVENT_NAME='push',GITHUB_REF='refs/heads/main')),mock.patch.object(ev,'local_fingerprint',return_value=self.fp),mock.patch.object(ev.subprocess,'check_output',return_value=self.new_commit):
                with self.assertRaises(ValueError):ev.prepare(self.api,self.root,self.old_commit,bundle_root,self.root/'candidate')
        self.assertFalse((self.root/'candidate/source.json').exists())

    def test_environment_mismatch_and_unproven_timing_suites_execute(self):
        self.prepare()
        for environment in [dict(self.environment,ImageVersion='new image'),dict(self.environment,logical_processors=8),dict(self.environment,rustc='other rustc'),{}]:
            self.assertIsNone(ev.reuse_row(self.root/'snapshot','kn_tiny',environment,None))
        for name in ('engine_lm','engine_replay','engine_newword'):
            self.assertIsNone(ev.reuse_row(self.root/'snapshot',name,self.environment,None))
        for name in ('core','engine_cap'):
            self.assertIsNotNone(ev.reuse_row(self.root/'snapshot',name,self.environment,None))

    def test_single_core_executable_mismatch_only_removes_its_own_reuse(self):
        self.prepare()
        snapshot=self.root/'snapshot'
        before=ev.core_candidates(snapshot/'ci-reuse',self.new_bundle,self.environment)
        changed=copy.deepcopy(self.new_bundle)
        changed['files']['test/core/engine_cap.exe']='0'*64
        after=ev.core_candidates(snapshot/'ci-reuse',changed,self.environment)
        self.assertIn('engine_cap',before)
        self.assertEqual(set(after),set(before)-{'engine_cap'})
        changed['files']['test/data/fixture']='1'*64
        with self.assertRaisesRegex(ValueError,'input'):ev.core_candidates(snapshot/'ci-reuse',changed,self.environment)

    def test_timing_evidence_requires_cpu_load_memory_and_dedicated_runner(self):
        proven=dict(self.environment,timing_runner_class='dedicated-isolated')
        self.assertTrue(partitions.environment_matches(proven,proven,timing=True))
        for changed in (dict(proven,cpu_name='different'),dict(proven,background_cpu_percent=50),
                        dict(proven,memory_available_bytes=1),dict(proven,timing_runner_class=None)):
            self.assertFalse(partitions.environment_matches(proven,changed,timing=True))

    def test_manual_verify_linux_and_reused_baselines_cannot_authorize_reuse(self):
        with mock.patch.dict(os.environ,dict(GITHUB_EVENT_NAME='workflow_dispatch',GITHUB_REF='refs/heads/main')):
            with self.assertRaises(ValueError):ev.prepare(self.api,self.root,self.old_commit,self.root,self.root/'output')
        self.files[self.report_key]=json.dumps(dict(json.loads(self.files[self.report_key]),schema=5)).encode();self.repack()
        with self.assertRaises(ValueError):ev.fetch_source(self.api,self.old_commit)
        (self.root/'RELEASE-CHANNEL.json').write_text('{"build_linux":true}')
        with mock.patch.dict(os.environ,dict(GITHUB_EVENT_NAME='push',GITHUB_REF='refs/heads/main')):
            with self.assertRaisesRegex(ValueError,'Linux is no longer released'):ev.prepare(self.api,self.root,self.old_commit,self.root,self.root/'output')

class PartitionedReleaseTests(unittest.TestCase):
    """Exercise the schema 6 producer and consumer against isolated CTest-shaped data."""

    def setUp(self):
        directory = tempfile.TemporaryDirectory(prefix='partitioned-release-')
        self.addCleanup(directory.cleanup)
        self.root = pathlib.Path(directory.name)
        self.snapshot = self.root / 'build/release-snapshots' / ('a' * 32)
        self.snapshot.mkdir(parents=True)
        self.evidence = self.root / 'build/reports/release-parallel-fixture'
        self.evidence.mkdir(parents=True)
        self.identity = dict(commit='1'*40,version='0.16.1-beta.2',snapshot_id=self.snapshot.name,
                             run_id='123',run_attempt='2',test_input_fingerprint='c'*64)
        suite=sorted(partitions.core_suite_names())
        self.bundle = dict(binaries=[dict(name=n, executable=f'test/{n}.exe',
                                          cases=['pass','parent_case'] if n=='core' else ['pass']) for n in suite],
                           files={f'test/{n}.exe': ev.sha256(n.encode()) for n in suite},
                           skip_arguments=['--skip','platform_exception'],commit=self.identity['commit'])
        x64 = [self.row(n, 'ci;fast;full') for n in partitions.FAST]
        x64 += self.mixed_rows('full', 'x64')
        x64 += [self.row('full.dist-data','full;data', case='dist-data'),
                self.row('full.payload','full;fixture',FIXTURES_SETUP='RuntimePayload'),
                self.row('full.native.x64','full;tsf',FIXTURES_REQUIRED='RuntimePayload',RESOURCE_LOCK='model-runtime-0',
                         PROCESSORS=2, subcases=[dict(name='full.native.x64/keyboard1',parameters={'keyboard':1})]),
                self.row('full.cleanup','full;fixture',FIXTURES_CLEANUP='RuntimePayload'),
                self.row('full.core-suite','full;core'), self.row('release.package','release;package'),
                self.row('release.ui.verify','release;ui')]
        x86 = [self.row('release.payload.x86','release;fixture',FIXTURES_SETUP='RuntimePayload'),
               self.row('release.native.x86','release;tsf',FIXTURES_REQUIRED='RuntimePayload'),
               self.row('release.other.x86','release;tsf',FIXTURES_REQUIRED='RuntimePayload')]
        self.inventories = {'windows-x64':{'tests':x64},'windows-x86':{'tests':x86}}
        self.plan = partitions.make_plan(self.inventories,self.identity,self.bundle)
        self.plan['validation_environment']={}
        self.put(self.snapshot/'ci-plan.json', self.plan)
        self.put(self.snapshot/'core-tests/bundle.json',self.bundle)
        self.bundle_hash=ev.sha256((self.snapshot/'core-tests/bundle.json').read_bytes())
        self.put(self.snapshot/'snapshot.json',dict(schema=1,id=self.snapshot.name,
                 source=dict(commit=self.identity['commit'],version=self.identity['version'],clean=True),
                 files={'payload/data/model':'a'*64,'payload/profiles/windows.ini':'b'*64,
                        'core-tests/bundle.json':self.bundle_hash,
                        'ci-plan.json':ev.sha256((self.snapshot/'ci-plan.json').read_bytes()),
                        **{'core-tests/'+p:h for p,h in self.bundle['files'].items()}}))
        self.snapshot_hash=ev.sha256((self.snapshot/'snapshot.json').read_bytes())

    @staticmethod
    def row(name,labels,case='fixture',subcases=None,**properties):
        return dict(name=name,command=['pwsh.exe','-File','ctest-case.ps1','-CaseId',case,'-TestName',name],
                    properties=[dict(name=k,value=v) for k,v in dict(properties,LABELS=labels).items()],
                    subcases=subcases or [])

    def mixed_rows(self, level, arch):
        setup, *cases = partitions.mixed_regressions(level, arch)
        return [self.row(setup, f'{level};rust', case='mixed-regression',
                         FIXTURES_SETUP='MixedRegressionBinary', TIMEOUT=900),
                *(self.row(n, f'{level};rust', case='mixed-regression',
                           FIXTURES_REQUIRED='MixedRegressionBinary', TIMEOUT=300) for n in cases)]

    def test_partition_keeps_mixed_regression_cases_and_their_deadlines(self):
        for level, arch in (('full', 'x64'),):
            expected=set(partitions.mixed_regressions(level, arch))
            owner=next(p for p in self.plan['native'] if expected.intersection(p['tests']))
            self.assertEqual(arch, owner['architecture'])
            self.assertTrue(expected.issubset(owner['tests']))
            self.assertTrue(expected.issubset(partitions.fixture_closure(self.plan, owner)))
            preset=f'windows-{arch}'
            changed=copy.deepcopy(self.inventories[preset])
            row=next(r for r in changed['tests'] if r['name'] in expected and '.compile.' not in r['name'])
            next(p for p in row['properties'] if p['name']=='TIMEOUT')['value']=301
            with self.assertRaisesRegex(ValueError, 'timeout'):
                partitions.actual_inventory_matches(self.plan, preset, changed)
            missing=copy.deepcopy(self.inventories)
            missing[preset]['tests']=[r for r in missing[preset]['tests'] if r['name']!=row['name']]
            with self.assertRaisesRegex(ValueError, 'mandatory'):
                partitions.make_plan(missing,self.identity,self.bundle)

    @staticmethod
    def put(path,value):
        path.parent.mkdir(parents=True,exist_ok=True)
        path.write_text(json.dumps(value),encoding='utf-8')

    def write_evidence(self, reused=None, environment=None):
        reused=reused or {}
        for part in self.plan['native']:
            folder=self.evidence/('verify-'+part['id'])
            folder.mkdir()
            preset='windows-'+part['architecture']
            names=partitions.fixture_closure(self.plan,part)
            reused_here={name:reused[name] for name in names if name in reused}
            self.put(folder/'ci-selection.json',{'reused':reused_here})
            self.put(folder/'ci-environment.json',environment or {})
            junit=folder/'junit.xml'
            log=folder/'ctest.log'
            junit.write_text('<testsuite>'+''.join(f'<testcase name="{n}" status="run"/>' for n in names if n not in reused_here)+'</testsuite>')
            log.write_text('actual fixture run')
            subcases=[dict(sub,preset=preset,parent=row['name'],selected=True,status='passed',attempts=[dict(status='passed')])
                      for row in self.plan['rows'] if row['preset']==preset and row['name'] in names for sub in row['subcases']]
            report=dict(schema=6,status='passed',commit=self.identity['commit'],release_verify=True,ci_safe=True,subcases=subcases,
                        results=[dict(name=n,preset=preset,status='passed',
                                      source=reused_here.get(n),
                                      attempts=[] if n in reused_here else [dict(log=str(log),junit=str(junit),status='passed')]) for n in names],
                        selection=dict(selected=[dict(name=n,preset=preset) for n in names],not_selected=[]),
                        ctest=[dict(preset=preset,junit=str(junit),log=str(log),snapshot_id=self.snapshot.name,snapshot_sha256=self.snapshot_hash)])
            self.put(folder/'report.json',report)
            ci.collect_group(self.root,self.snapshot,folder,part['id'],self.snapshot_hash)
            receipt=dict(schema=6,architecture=part['architecture'],partition=part['id'],status='passed',
                         run_id=self.identity['run_id'],run_attempt=self.identity['run_attempt'],
                         version=self.identity['version'],commit=self.identity['commit'],root=str(folder),
                         snapshot_id=self.snapshot.name,snapshot_sha256=self.snapshot_hash,
                         files={p.relative_to(folder).as_posix():ev.sha256(p.read_bytes()) for p in folder.rglob('*') if p.is_file()})
            self.put(folder/'evidence.json',receipt)
        for part in self.plan['core']:
            folder=self.evidence/'core'/part['id']
            folder.mkdir(parents=True)
            results=[]
            for name in part['tests']:
                stdout=f'{name}.txt'
                stderr=f'{name}.err'
                log=b'test pass ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\n'
                if name == 'core':
                    log = (b'running 2 tests\ntest pass ... ok\n'
                           b'running 1 test\ntest parent_case ... ok\n'
                           b'running 1 test\ntest pass ... ok\n'
                           b'test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 3 filtered out\n'
                           b'test pass ... ok\n'
                           b'test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out\n'
                           b'test result: ok. 2 passed; 0 failed; 0 ignored; 1 measured; 1 filtered out\n')
                (folder/stdout).write_bytes(log)
                (folder/stderr).write_bytes(b'')
                threads=1 if name in ev.SERIAL_CORE else 4
                results.append(dict(name=name, status='passed', executed=True, reused=False, evidence_mode='executed',
                                    processes=1, exit_code=0, threads=threads, duration_seconds=1.0,
                                    arguments=self.bundle['skip_arguments']+[f'--test-threads={threads}'],
                                    executable_sha256=self.bundle['files'][f'test/{name}.exe'],
                                    stdout=stdout,stderr=stderr,stdout_sha256=ev.sha256(log),stderr_sha256=ev.sha256(b'')))
            self.put(folder/'receipt.json',dict(schema=6,shard=part['id'],status='passed',commit=self.identity['commit'],
                     run_id=self.identity['run_id'],run_attempt=self.identity['run_attempt'],snapshot_id=self.snapshot.name,
                     snapshot_sha256=self.snapshot_hash,bundle_sha256=self.bundle_hash,results=results,environment={}))
        (self.evidence/'junit-core-shards.xml').write_text('<testsuite><testcase name="full.core-suite" status="run"/></testsuite>')
        (self.evidence/'ctest-core-shards.log').write_text('validated complete Core fixture')
        return ci.aggregate(self.root,self.snapshot,self.evidence,self.snapshot_hash)

    def verify(self,report):
        return ci.validate_coverage(self.plan,report,lambda p:ci.read_local(self.root,p),self.bundle,
                                    self.snapshot_hash,self.bundle_hash,before_package=True)

    def test_full_fallback_partitions_exact_coverage_and_keeps_local_fixture_and_latency_order(self):
        self.assertEqual(len(self.plan['core']),6)
        planned = [n for p in self.plan['core'] for n in p['tests']]
        suite=partitions.core_suite_names()
        self.assertEqual(len(planned),len(suite))
        self.assertEqual(planned.count('learn_store'),1)
        holders=[p for p in self.plan['core'] if set(partitions.LATENCY_ORDER)&set(p['tests'])]
        self.assertEqual([p['tests'] for p in holders],[list(partitions.LATENCY_ORDER)])
        part=next(p for p in self.plan['native'] if 'full.native.x64' in p['tests'])
        self.assertTrue({'full.payload','full.cleanup','full.native.x64'}<=set(partitions.fixture_closure(self.plan,part)))
        self.assertEqual(len([p for p in self.plan['matrix'] if p['phase']=='Verify']),4)
        report=self.write_evidence()
        native,core=self.verify(report)
        self.assertEqual(len(core),len(suite))
        self.assertTrue(core['learn_store']['executed'])
        self.assertEqual(len(report['subcases']),1)
        self.assertIn('windows-x64::fast.infrastructure',native)
        self.assertNotIn('windows-x64::release.ui.verify',native)
        self.assertEqual(report['evidence_mode'],'executed')

    def test_core_plan_rejects_a_bundle_that_is_not_the_pinned_suite(self):
        bundle=copy.deepcopy(self.bundle)
        renamed=next(b for b in bundle['binaries'] if b['name']=='learn_store')
        renamed['name']='unexpected_suite'
        with self.assertRaisesRegex(ValueError,'pinned upstream suite'):
            partitions.make_plan(self.inventories,self.identity,bundle)

    def test_aggregate_refuses_missing_duplicate_wrong_snapshot_attempt_and_changed_log(self):
        report=self.write_evidence()
        self.assertIn('core',ci.check_core(self.snapshot,self.evidence/'core',self.snapshot_hash))
        self.verify(report)
        for defect in ('missing','duplicate','wrong_attempt','wrong_snapshot','missing_subcase','forged_core_mode'):
            bad=copy.deepcopy(report)
            if defect=='missing':bad['ci']['groups'].pop()
            if defect=='duplicate':bad['ci']['groups'][-1]=bad['ci']['groups'][0]
            if defect=='wrong_attempt':bad['ci']['groups'][1]['run_attempt']='1'
            if defect=='wrong_snapshot':bad['ci']['groups'][1]['snapshot_sha256']='0'*64
            if defect=='missing_subcase':bad['subcases']=[]
            if defect=='forged_core_mode':bad['results'][-1]['evidence_mode']='reused'
            with self.subTest(defect=defect),self.assertRaises(ValueError):self.verify(bad)
        (self.evidence/'verify-x86-1/ctest.log').write_text('changed after receipt')
        with self.assertRaisesRegex(ValueError,'evidence file changed'):self.verify(report)

    def test_reuse_keeps_binary_partition_nonempty_and_never_schedules_an_empty_job(self):
        names={b['name'] for b in self.bundle['binaries']}
        reused=names-partitions.TIMING_CORE
        # The reused set is every pinned binary except the timing cores. A fixed count
        # goes stale whenever upstream adds or removes a core test file.
        self.assertEqual(reused, partitions.core_suite_names()-partitions.TIMING_CORE)
        self.assertTrue(partitions.TIMING_CORE < names)
        plans=partitions.make_plan(self.inventories,self.identity,self.bundle,{n:{'evidence_mode':'reused'} for n in reused})
        self.assertCountEqual([n for p in plans['core'] for n in p['tests']],partitions.TIMING_CORE)
        self.assertLess(len(plans['core']),6)
        plans=partitions.make_plan(self.inventories,self.identity,self.bundle,{n:{'evidence_mode':'reused'} for n in names})
        self.assertEqual(plans['core'],[])
        self.assertEqual(len(plans['matrix']),4)

    def test_native_static_data_reuse_has_original_receipt_and_no_current_junit(self):
        environment=dict(ImageOS='win2025',ImageVersion='fixture',os='fixture',machine='AMD64',workspace=str(self.root),
                         rustc='rustc',cargo='cargo',cmake='cmake',pwsh='pwsh',
                         native_toolchain='native',logical_processors=4,system_dlls={'ntdll.dll':'a'*64},
                         pwsh_sha256='b'*64,git_sha256='c'*64)
        row=next(row for row in self.plan['rows'] if row['name']=='full.dist-data')
        bindings=ci.make_bindings(self.root,self.snapshot,self.plan,row,environment,partitions.declared_invocation(row))
        name='build/reports/original/ci-data.json'
        original=dict(bindings=bindings,environment=environment,evidence_mode='executed')
        source=dict(origin=dict(run_id=100,run_attempt=1,commit='6'*40,snapshot_id='a'*32,
                                snapshot_sha256='b'*64,artifact_digest='sha256:'+'d'*64,
                                test_input_fingerprint=self.identity['test_input_fingerprint']),
                    report=dict(ci=dict(case_evidence={partitions.key(row):dict(original,receipt_file=name)})),
                    files={name:json.dumps(original).encode()})
        proof=ci.reuse_case(row,bindings,environment,source)
        self.assertIsNotNone(proof)
        self.assertIsNone(ci.reuse_case(row,dict(bindings,dependency_sha256='0'*64),environment,source))
        self.assertIsNone(ci.reuse_case(row,bindings,dict(environment,ImageVersion='different'),source))
        version_sensitive=next(r for r in self.plan['rows'] if r['name']=='release.ui.verify')
        self.assertIsNone(ci.reuse_case(version_sensitive,bindings,environment,source))
        report=self.write_evidence({row['name']:proof},environment)
        bind=lambda r,e:ci.make_bindings(self.root,self.snapshot,self.plan,r,e,partitions.declared_invocation(r))
        cases,_=ci.validate_coverage(self.plan,report,lambda p:ci.read_local(self.root,p),self.bundle,
                   self.snapshot_hash,self.bundle_hash,source,before_package=True,bind_current=bind)
        self.assertEqual(cases[partitions.key(row)]['evidence_mode'],'reused')
        self.assertEqual(cases[partitions.key(row)]['logs'],{})
        with self.assertRaisesRegex(ValueError,'current sealed inputs'):
            ci.validate_coverage(self.plan,report,lambda p:ci.read_local(self.root,p),self.bundle,
                   self.snapshot_hash,self.bundle_hash,source,before_package=True,bind_current=lambda r,e:{})

    def test_schema_six_attests_full_release_after_packaging_and_uses_dynamic_job_list(self):
        report=self.write_evidence()
        permit=self.evidence/'packaging-permit.json'
        self.put(permit,report)
        junit=self.evidence/'junit-package.xml'
        junit.write_text('<testsuite><testcase name="release.package" status="run"/></testsuite>')
        report['status']='passed'
        report['release']['packaging_permit']=str(permit)
        report['selection']['selected'].append(dict(preset='windows-x64',name='release.package'))
        report['results'].append(dict(preset='windows-x64',name='release.package',status='passed',evidence_mode='executed'))
        report['ctest'].append(dict(preset='windows-x64',junit=str(junit),snapshot_id=self.snapshot.name,snapshot_sha256=self.snapshot_hash))
        report_path=self.evidence/'report.json'
        self.put(report_path,report)
        files={p.relative_to(self.root).as_posix():p.read_bytes() for p in self.evidence.rglob('*') if p.is_file()}
        files.update({'source-plan.json':(self.snapshot/'ci-plan.json').read_bytes(),
                      'source-bundle.json':(self.snapshot/'core-tests/bundle.json').read_bytes(),
                      'source-snapshot.json':(self.snapshot/'snapshot.json').read_bytes()})
        att=dict(schema=2,scope='complete-ci-safe-release',evidence_mode='executed',
                 version=self.identity['version'],commit=self.identity['commit'],run_id=123,run_attempt=2,
                 snapshot_id=self.snapshot.name,snapshot_sha256=self.snapshot_hash,
                 required_jobs=ci.required_jobs(self.plan),report=report_path.relative_to(self.root).as_posix())
        att['files']={p:ev.sha256(data) for p,data in files.items()}
        buffer=io.BytesIO()
        with zipfile.ZipFile(buffer,'w',zipfile.ZIP_DEFLATED) as archive:
            for path,data in files.items():archive.writestr(path,data)
            archive.writestr('attestation.json',json.dumps(att))
        restored=ev.validate_archive(buffer.getvalue())
        self.assertEqual(len(restored[2]),len(partitions.core_suite_names()))
        self.assertTrue(restored[2]['learn_store'][0]['executed'])
        self.assertIn('Windows Release / CTest x86 1',restored[0]['required_jobs'])

if __name__ == '__main__':
    unittest.main()
