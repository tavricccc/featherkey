"""Versioned CI partition plan and evidence ledger. Never authorizes local schema 4."""
from __future__ import annotations
import argparse, copy, functools, json, pathlib
import xml.etree.ElementTree as ET
import release_evidence as evidence
from release_partitions import (SCHEMA, core_suite_names, DATA_CASES, digest, key, environment_matches,
    make_plan, declared_invocation, partition, fixture_closure, actual_inventory_matches)

def load_source(snapshot_root, indexed=False):
    folder=snapshot_root/'ci-reuse'
    if not (folder/'source.json').is_file():return None
    origin=json.loads((folder/'source.json').read_bytes());raw=(folder/'source.zip').read_bytes()
    if origin['artifact_digest']!='sha256:'+evidence.sha256(raw):raise ValueError('Original source artifact digest changed')
    if indexed:
        blob=(folder/'source-index.json').read_bytes();manifest=json.loads((snapshot_root/'snapshot.json').read_bytes())
        if manifest['files']['ci-reuse/source-index.json']!=evidence.sha256(blob):raise ValueError('Sealed source projection changed')
        data=json.loads(blob)
        if data['origin']!=origin:raise ValueError('Source projection has another origin')
        return dict(origin=origin,report=dict(ci=dict(case_evidence=data['cases'])),receipt_hashes=data['receipt_hashes'])
    att,bundle,core,files=evidence.validate_archive(raw)
    for field in ('repository','commit','run_id','run_attempt','snapshot_id','snapshot_sha256','test_input_fingerprint'):
        if origin[field]!=att[field]:raise ValueError('Retained source identity differs from its immutable attestation')
    return dict(origin=origin,att=att,bundle=bundle,core=core,files=files,report=json.loads(files[att['report']]))

def reuse_case(row, bindings, env, source):
    if not source or row['classification']['policy']=='execute' or not bindings.get('complete'):return None
    if source['origin'].get('test_input_fingerprint')!=bindings['code']:return None
    original=source['report'].get('ci',{}).get('case_evidence',{}).get(key(row))
    if not original or original['evidence_mode']!='executed' or original['bindings']!=bindings:return None
    sensitive=row['classification']['category']=='C'
    if not environment_matches(original['environment'],env,timing=sensitive):return None
    filename=original['receipt_file']
    if 'files' in source:
        if json.loads(source['files'][filename])!={k:v for k,v in original.items() if k!='receipt_file'}:
            raise ValueError('Original per-test receipt differs from the attested file')
        receipt_hash=evidence.sha256(source['files'][filename])
    else:receipt_hash=source['receipt_hashes'][filename]
    return dict(source['origin'],case_key=key(row),case_receipt=filename,
                case_receipt_sha256=receipt_hash)

def make_bindings(root, snapshot_root, plan, row, env, invocation, binary=None):
    manifest=json.loads((snapshot_root/'snapshot.json').read_bytes());files=manifest['files']
    name=row['name'];architecture=row['preset'].removeprefix('windows-')
    code=plan['source']['test_input_fingerprint']
    # These controllers read no Windows package version. All other native cases
    # include their real executable and the product dependencies they can load.
    data_only=name in DATA_CASES or row['setup']
    prefixes=['payload/data/','payload/profiles/']
    exact=['payload/UPSTREAM.json','payload/MODEL-SOURCES.json','payload/MODEL-CATALOG.json']
    if not data_only and name!='fast.rust.shared':
        prefixes+=['payload/tools/']
        exact += [f'payload/{architecture}/Featherkey.dll']
        if any(t in name for t in ('.mode.','.interaction.','.ui.candidate.')):
            exact += [f'native/{architecture}/featherkey_windows.lib']
        if '.core.' in name:exact += [f'native/{architecture}/shanjie-reliability-check.exe']
        if name.startswith('release.ui.'):prefixes+=['payload/ui/']
    selected={p:h for p,h in files.items() if p in exact or any(p.startswith(prefix) for prefix in prefixes)}
    executable=None
    if binary:
        path=pathlib.Path(binary)
        if path.is_file():executable=evidence.filehash(path) if hasattr(evidence,'filehash') else evidence.sha256(path.read_bytes())
    complete=bool(name=='full.dist-data' and env.get('pwsh_sha256') and env.get('git_sha256') and
                  selected and any(p.startswith('payload/data/') for p in selected))
    args=copy.deepcopy(invocation)
    expected=declared_invocation(row)
    def paths(value):
        if isinstance(value,str):return value.replace('\\','/').replace(str(snapshot_root).replace('\\','/'),'$SNAPSHOT').replace(str(root).replace('\\','/'),'$REPO')
        return value
    if {k:paths(v) for k,v in invocation.items()}!={k:paths(v) for k,v in expected.items()}:
        raise ValueError('Actual CTest case, architecture, parameters or harness differ from the sealed command')
    for field,value in args.items():
        if isinstance(value,str):args[field]=value.replace('\\','/').replace(str(snapshot_root).replace('\\','/'),'$SNAPSHOT').replace(str(root).replace('\\','/'),'$REPO')
    return dict(schema=1,complete=complete,preset=row['preset'],test=name,code=code,invocation=args,
                executable_sha256=executable,dependency_sha256=digest(selected),
                files=selected if complete else None,pwsh_sha256=env.get('pwsh_sha256'),
                git_sha256=env.get('git_sha256') if name in DATA_CASES else None,
                python_sha256=env.get('python_sha256') if name=='fast.infrastructure' else None)

def collect_group(root, snapshot_root, folder, part_id, snapshot_hash):
    plan=json.loads((snapshot_root/'ci-plan.json').read_bytes())
    part=partition(plan,part_id)
    identity=plan['source']
    env=json.loads((folder/'ci-environment.json').read_bytes())
    selection=json.loads((folder/'ci-selection.json').read_bytes())
    report_path=folder/'report.json'
    report=json.loads(report_path.read_bytes())
    rows={row['name']:row for row in plan['rows'] if row['preset']=='windows-'+part['architecture']}
    case_dir=folder/'ci-cases'
    case_dir.mkdir(exist_ok=False)
    cases={}
    log_hash=functools.cache(lambda p:evidence.sha256(p.read_bytes()))
    for result in report['results']:
        name=result['name']
        row=rows[name]
        invocation=declared_invocation(row)
        binary=invocation['HarnessPath']
        if invocation['CaseId']=='core-recovery':
            binary=snapshot_root/'native'/part['architecture']/'shanjie-reliability-check.exe'
        bindings=make_bindings(root,snapshot_root,plan,row,env,invocation,binary)
        reuse=selection['reused'].get(name)
        mode='reused' if reuse else 'executed'
        logs={}
        if not reuse:
            for field in ('log','junit'):
                path=pathlib.Path(result['attempts'][-1][field])
                rel=path.relative_to(root).as_posix()
                logs[rel]=log_hash(path)
        case=dict(schema=SCHEMA,test=name,preset=row['preset'],partition=part_id,status=result['status'],
                  evidence_mode=mode,source=reuse,classification=row['classification'],
                  commit=identity['commit'],version=identity['version'],run_id=identity['run_id'],
                  run_attempt=identity['run_attempt'],snapshot_id=identity['snapshot_id'],snapshot_sha256=snapshot_hash,
                  bindings=bindings,environment=env,logs=logs)
        path=case_dir/(evidence.sha256(name.encode())+'.json')
        path.write_text(json.dumps(case,ensure_ascii=False),encoding='utf-8')
        cases[name]=dict(case,receipt_file=path.relative_to(root).as_posix())
        result['evidence_mode']=mode
    report['ci']=dict(partition=part_id,case_evidence=cases)
    report_path.write_text(json.dumps(report,ensure_ascii=False,indent=2),encoding='utf-8')

def validate_subcases(row, observed, mode):
    expected=row.get('subcases',[])
    selected=[c for c in observed if c.get('parent')==row['name'] and c.get('preset')==row['preset'] and c.get('selected')]
    if len(selected)!=len(expected):raise ValueError('Harness combination coverage is incomplete: '+key(row))
    by_name={c['name']:c for c in selected}
    if len(by_name)!=len(selected):raise ValueError('Duplicate harness combination')
    for case in expected:
        actual=by_name.get(case['name'])
        if not actual or actual['parameters']!=case['parameters'] or actual['status']!='passed':raise ValueError('Harness parameters or result differ')
        if mode=='executed' and (not actual.get('attempts') or actual['attempts'][-1]['status']!='passed'):
            raise ValueError('Executed harness combination did not execute')
        if mode=='reused' and (actual.get('evidence_mode')!='reused' or actual.get('attempts')):
            raise ValueError('Reused harness combination cannot claim a new executed attempt')

def validate_group(plan, receipt, read, snapshot_hash):
    identity=plan['source'];part=partition(plan,receipt['partition'])
    if (receipt['schema']!=SCHEMA or receipt['status']!='passed' or receipt['commit']!=identity['commit']
            or receipt['version']!=identity['version'] or receipt['run_id']!=identity['run_id']
            or receipt['run_attempt']!=identity['run_attempt'] or receipt['snapshot_id']!=identity['snapshot_id']
            or receipt['snapshot_sha256']!=snapshot_hash or receipt['architecture']!=part['architecture']):
        raise ValueError('CI partition belongs to another run, attempt, commit or Snapshot')
    prefix=evidence.report_key(receipt['root']).rstrip('/')+'/'
    if json.loads(read(prefix+'evidence.json'))!=receipt:
        raise ValueError('Original partition receipt was rewritten')
    for path,expected in receipt['files'].items():
        if evidence.sha256(read(prefix+path))!=expected:raise ValueError('Partition evidence file changed: '+path)
    report=json.loads(read(prefix+'report.json'))
    if (report['schema']!=SCHEMA or report['status']!='passed' or report['commit']!=identity['commit']
            or not report['release_verify'] or not report['ci_safe'] or report['ci']['partition']!=part['id']):
        raise ValueError('CI partition report is not a passing same-source verification')
    selected=fixture_closure(plan,part)
    cases=report['ci']['case_evidence']
    if sorted(cases)!=selected:raise ValueError('Every selected CTest needs a per-test executed/reused receipt')
    executed=sorted(n for n,c in cases.items() if c['evidence_mode']=='executed')
    actual=[]
    for entry in report['ctest']:
        if entry['snapshot_id']!=receipt['snapshot_id'] or entry['snapshot_sha256']!=receipt['snapshot_sha256']:
            raise ValueError('JUnit belongs to another Snapshot')
        for case in ET.fromstring(read(evidence.report_key(entry['junit']))).iter('testcase'):
            if case.get('status','run') not in ('run','passed') or any(case.find(t) is not None for t in ('failure','error','skipped')):
                raise ValueError('A partition JUnit failed, skipped or did not run')
            actual.append((entry['preset'],case.attrib['name']))
    json_names=[r['name'] for r in report['results'] if r['status']=='passed']
    expected_executed=[('windows-'+part['architecture'],n) for n in executed]
    if (sorted(actual)!=expected_executed or sorted(json_names)!=selected or len(json_names)!=len(report['results'])
            or sorted(r['name'] for r in report['selection']['selected'])!=selected):
        raise ValueError('Partition JUnit/JSON do not cover exactly the executed tests and required fixtures')
    expected_rows={r['name']:r for r in plan['rows'] if r['preset']=='windows-'+part['architecture']}
    for name,case in cases.items():
        if (case['status']!='passed' or case['preset']!=expected_rows[name]['preset'] or case['test']!=name
                or case['partition']!=part['id'] or case['schema']!=SCHEMA):
            raise ValueError('Per-test identity or result differs')
        if case['snapshot_sha256']!=snapshot_hash or case['snapshot_id']!=identity['snapshot_id']:raise ValueError('Per-test Snapshot differs')
        if case['commit']!=identity['commit'] or case['run_id']!=identity['run_id'] or case['run_attempt']!=identity['run_attempt']:
            raise ValueError('Per-test source or attempt differs')
        if case['evidence_mode'] not in ('executed','reused'):raise ValueError('Unknown test evidence mode')
        if expected_rows[name]['classification']['policy']=='execute' and case['evidence_mode']!='executed':raise ValueError('Mandatory new-version or fixture test was reused')
        if case['classification']!=expected_rows[name]['classification']:raise ValueError('Test classification changed')
        result=next(r for r in report['results'] if r['name']==name)
        if result['evidence_mode']!=case['evidence_mode'] or result['preset']!=case['preset']:
            raise ValueError('Per-test evidence and result mode differ')
        if case['evidence_mode']=='reused' and (result.get('attempts') or case['logs'] or result.get('source')!=case['source']):
            raise ValueError('Reused test claims a current execution or a different source')
        if case['evidence_mode']=='executed' and (not result.get('attempts') or not case['logs'] or case['source'] is not None):
            raise ValueError('Executed test has no current attempt or log')
        if not case['receipt_file'].startswith(prefix):raise ValueError('Per-test receipt belongs to a different partition')
        raw=json.loads(read(case['receipt_file']))
        if raw!={k:v for k,v in case.items() if k!='receipt_file'}:raise ValueError('Per-test receipt was rewritten')
        for path,h in case.get('logs',{}).items():
            if evidence.sha256(read(path))!=h:raise ValueError('Per-test log changed')
        validate_subcases(expected_rows[name],report['subcases'],case['evidence_mode'])
    return {name:cases[name] for name in part['tests']},report

def validate_core_results(plan, bundle, receipts, snapshot_hash, bundle_hash, source=None):
    expected={b['name']:b for b in bundle['binaries']};found={};source_results={}
    proven={}
    if plan['reused_core']:
        if not source or source['att']['test_input_fingerprint']!=plan['source']['test_input_fingerprint']:
            raise ValueError('Core reuse requires the immutable source with the same input fingerprint')
        proven=evidence.select_core(bundle,source['bundle'],plan['validation_environment'],source['origin'],source['core'],source['files'])
    for name,row in plan['reused_core'].items():
        if proven.get(name)!=row:raise ValueError('Reused Core row differs from the independently proven original')
        found[name]=row
    expected_groups={p['id']:p for p in plan['core']}
    if set(receipts)!=set(expected_groups):raise ValueError('Missing or duplicate Core partition')
    for group,receipt in receipts.items():
        identity=plan['source']
        if (receipt['schema']!=SCHEMA or receipt['status']!='passed' or receipt['commit']!=identity['commit']
                or receipt['run_id']!=identity['run_id'] or receipt['run_attempt']!=identity['run_attempt']
                or receipt['snapshot_id']!=identity['snapshot_id'] or receipt['snapshot_sha256']!=snapshot_hash
                or receipt['bundle_sha256']!=bundle_hash or [r['name'] for r in receipt['results']]!=expected_groups[group]['tests']):
            raise ValueError('Core partition source, execution or assignment differs')
        for row in receipt['results']:
            name=row['name']
            if (name in found or row['status']!='passed' or row['executed'] is not True or row['reused'] is not False
                    or row['evidence_mode']!='executed' or row['exit_code']!=0 or row['processes']!=1
                    or row['executable_sha256']!=bundle['files'][expected[name]['executable']]):
                raise ValueError('Core result is duplicated, unexecuted or has a different binary')
            if row['arguments']!=bundle['skip_arguments']+[f"--test-threads={row['threads']}"] or row['threads']<1 or (name in evidence.SERIAL_CORE and row['threads']!=1):
                raise ValueError('Core parameters or isolated thread count changed')
            found[name]=row
    if set(expected)!=core_suite_names() or len(found)!=len(expected) or set(found)!=set(expected):
        raise ValueError('Every pinned Core binary must be executed or proven reused exactly once')
    return found

def validate_coverage(plan, report, read, bundle, snapshot_hash, bundle_hash, source=None, before_package=False, bind_current=None):
    if report['schema']!=SCHEMA or report['level']!='RELEASE' or not report['ci_safe'] or report['status'] not in ('tests-passed','passed'):
        raise ValueError('A completed CI-only partitioned RELEASE record is required')
    if report['commit']!=plan['source']['commit'] or report['version']!=plan['source']['version'] or report['worktree_dirty']:
        raise ValueError('CI release identity changed')
    if (report['release']['candidate_id']!=plan['source']['snapshot_id'] or report['release']['snapshot_sha256']!=snapshot_hash
            or sorted(report['release']['architectures'])!=['x64','x86']
            or report['status']!=('tests-passed' if before_package else 'passed')):
        raise ValueError('CI release Snapshot, architectures or stage differs')
    read=functools.cache(read)
    expected_parts={p['id'] for p in plan['native']}
    groups=report['ci']['groups']
    if len(groups)!=len(expected_parts) or {g['partition'] for g in groups}!=expected_parts:raise ValueError('Every native partition, including FAST, is mandatory')
    cases={};group_reports={};observed_subcases=[]
    inventory={key(row):row for row in plan['rows']}
    for receipt in groups:
        owned,raw=validate_group(plan,receipt,read,snapshot_hash);group_reports[receipt['partition']]=raw
        for name,case in owned.items():
            k=case['preset']+'::'+name
            if k in cases:raise ValueError('Duplicate native test owner')
            row=inventory[k]
            if case['evidence_mode']=='reused':
                if bind_current is None or bind_current(row,case['environment'])!=case['bindings']:
                    raise ValueError('Reused native test does not match the current sealed inputs')
                original=reuse_case(row,case['bindings'],case['environment'],source)
                if original is None or case.get('source')!=original or case['classification']['category']!='A':
                    raise ValueError('Reused native test is not supported by complete equivalent source evidence')
            cases[k]=case
            observed_subcases.extend(c for c in raw['subcases'] if c.get('parent')==name and c.get('preset')==case['preset'] and c.get('selected'))
    required={key(r) for r in plan['rows'] if r['ci_required'] and r['name'] not in ('full.core-suite','release.package')}
    if set(cases)!=required:raise ValueError('Complete native coverage is missing or duplicated')
    if report['ci']['case_evidence']!=cases:raise ValueError('Aggregate case ledger differs from partition evidence')
    if sorted(report['subcases'],key=key)!=sorted(observed_subcases,key=key):
        raise ValueError('Aggregate subcases differ from their original partitions')
    receipts={}
    for path in report['ci']['core_receipts']:
        receipt=json.loads(read(path));group=receipt['shard']
        if group in receipts:raise ValueError('Duplicate Core receipt')
        for row in receipt['results']:
            for stream in ('stdout','stderr'):
                filename=row[stream]
                if pathlib.PurePosixPath(filename).name!=filename:raise ValueError('Invalid Core log path')
                data=read(path.rsplit('/',1)[0]+'/'+filename)
                if evidence.sha256(data)!=row[stream+'_sha256']:raise ValueError('Core assertion log changed')
            log=read(path.rsplit('/',1)[0]+'/'+row['stdout']).decode('utf-8-sig')
            binary=next(b for b in bundle['binaries'] if b['name']==row['name'])
            evidence.validate_core_log(log,binary['cases'])
        receipts[group]=receipt
    core=validate_core_results(plan,bundle,receipts,snapshot_hash,bundle_hash,source)
    if report['ci']['core_evidence']!=core:raise ValueError('Aggregate Core ledger differs from original evidence')
    expected={key(r) for r in plan['rows'] if r['ci_required'] and (not before_package or r['name']!='release.package')}
    listed=[r['preset']+'::'+r['name'] for r in report['results']]
    selected=[r['preset']+'::'+r['name'] for r in report['selection']['selected']]
    if len(listed)!=len(expected) or set(listed)!=expected or len(selected)!=len(expected) or set(selected)!=expected or any(r['status']!='passed' for r in report['results']):
        raise ValueError('Aggregate must contain every current required test exactly once')
    groups_used=[entry for group in group_reports.values() for entry in group['ctest']]
    final_names={'full.core-suite'} if before_package else {'full.core-suite','release.package'}
    final_entries=[entry for entry in report['ctest'] if entry not in groups_used]
    if len(report['ctest'])!=len(groups_used)+len(final_names) or any(entry not in report['ctest'] for entry in groups_used):
        raise ValueError('Aggregate CTest reports do not match their original partitions')
    final_test_names=[]
    for entry in final_entries:
        if entry['preset']!='windows-x64' or entry['snapshot_sha256']!=snapshot_hash or entry['snapshot_id']!=plan['source']['snapshot_id']:
            raise ValueError('Final verification JUnit provenance differs')
        for case in ET.fromstring(read(evidence.report_key(entry['junit']))).iter('testcase'):
            if case.get('status','run') not in ('run','passed') or any(case.find(tag) is not None for tag in ('failure','error','skipped')):
                raise ValueError('Final verification JUnit did not pass')
            final_test_names.append(case.attrib['name'])
    if sorted(final_test_names)!=sorted(final_names):raise ValueError('Missing or duplicate Core/Package CTest result')
    must_be_mixed=any(case['evidence_mode']=='reused' for case in cases.values()) or bool(plan['reused_core'])
    if report['evidence_mode']!=('mixed' if must_be_mixed else 'executed'):
        raise ValueError('Aggregate execution mode differs from recorded evidence')
    modes={k:v['evidence_mode'] for k,v in cases.items()}
    modes['windows-x64::full.core-suite']='mixed' if plan['reused_core'] else 'executed'
    if not before_package:modes['windows-x64::release.package']='executed'
    if {key(r):r['evidence_mode'] for r in report['results']}!=modes:
        raise ValueError('Aggregate result modes contradict the evidence')
    return cases,core

def read_local(root, path):
    value=pathlib.Path(path)
    if not value.is_absolute():value=root/value
    if not value.resolve().is_relative_to((root/'build/reports').resolve()):raise ValueError('Test evidence must remain in this worktree reports')
    return value.read_bytes()

def check_core(snapshot_root, evidence_root, snapshot_hash):
    plan=json.loads((snapshot_root/'ci-plan.json').read_bytes())
    bundle_bytes=(snapshot_root/'core-tests/bundle.json').read_bytes()
    bundle=json.loads(bundle_bytes)
    if evidence.sha256((snapshot_root/'snapshot.json').read_bytes())!=snapshot_hash:raise ValueError('Core Snapshot changed')
    receipts={}
    for path in evidence_root.glob('*/receipt.json'):
        row=json.loads(path.read_bytes())
        if row['shard'] in receipts:raise ValueError('Duplicate Core receipt')
        for result in row['results']:
            binary=next(b for b in bundle['binaries'] if b['name']==result['name'])
            log=None
            for stream in ('stdout','stderr'):
                name=result[stream]
                if pathlib.PurePosixPath(name).name!=name:raise ValueError('Invalid Core log name')
                raw=(path.parent/name).read_bytes()
                if evidence.sha256(raw)!=result[stream+'_sha256']:raise ValueError('Core log hash differs')
                if stream=='stdout':log=raw.decode('utf-8-sig')
            evidence.validate_core_log(log,binary['cases'])
        receipts[row['shard']]=row
    return validate_core_results(plan,bundle,receipts,snapshot_hash,evidence.sha256(bundle_bytes),load_source(snapshot_root))

def aggregate(root, snapshot_root, evidence_root, snapshot_hash):
    plan=json.loads((snapshot_root/'ci-plan.json').read_bytes());identity=plan['source']
    groups=[];reports=[]
    for part in plan['native']:
        folder=evidence_root/('verify-'+part['id'])
        receipt=json.loads((folder/'evidence.json').read_bytes());groups.append(receipt)
        reports.append(json.loads((folder/'report.json').read_bytes()))
    case_evidence={}
    ctest=[];subcases=[];results=[];selected=[]
    omitted=[dict(name=r['name'],preset=r['preset'],reason='Existing CI-safe interactive UI exclusion') for r in plan['rows'] if not r['ci_required']]
    for group,report in zip(groups,reports):
        part=partition(plan,group['partition']);preset='windows-'+part['architecture']
        ctest.extend(report['ctest'])
        for name in part['tests']:
            case=report['ci']['case_evidence'][name];case_evidence[preset+'::'+name]=case
            original=next(r for r in report['results'] if r['name']==name)
            results.append(dict(original,evidence_mode=case['evidence_mode']))
            selected.append(dict(name=name,preset=preset))
            subcases.extend(c for c in report['subcases'] if c.get('parent')==name and c.get('preset')==preset and c.get('selected'))
    core_junit=evidence_root/'junit-core-shards.xml';core_log=evidence_root/'ctest-core-shards.log'
    ctest.append(dict(preset='windows-x64',attempt=1,junit=str(core_junit),log=str(core_log),snapshot_id=identity['snapshot_id'],snapshot_sha256=snapshot_hash))
    cases=list(ET.fromstring(core_junit.read_bytes()).iter('testcase'))
    if len(cases)!=1 or cases[0].get('name')!='full.core-suite' or any(cases[0].find(t) is not None for t in ('failure','error','skipped')):raise ValueError('Core aggregate JUnit did not pass')
    selected.append(dict(name='full.core-suite',preset='windows-x64'))
    results.append(dict(name='full.core-suite',preset='windows-x64',status='passed',evidence_mode='mixed' if plan['reused_core'] else 'executed'))
    core_receipts=[str(p.relative_to(root).as_posix()) for p in sorted((evidence_root/'core').glob('*/receipt.json'))]
    core_evidence=dict(plan['reused_core'])
    for path in core_receipts:
        for result in json.loads((root/path).read_bytes())['results']:
            core_evidence[result['name']]=result
    report=dict(schema=SCHEMA,level='RELEASE',ci_safe=True,status='tests-passed',commit=identity['commit'],version=identity['version'],worktree_dirty=False,
                ctest=ctest,results=results,selection=dict(selected=selected,not_selected=omitted),subcases=subcases,
                evidence_mode='mixed' if plan['reused_core'] or any(c['evidence_mode']=='reused' for c in case_evidence.values()) else 'executed',
                ci=dict(groups=groups,core_receipts=core_receipts,case_evidence=case_evidence,core_evidence=core_evidence),
                release=dict(source_start=dict(commit=identity['commit'],version=identity['version'],clean=True),
                             source_end=dict(commit=identity['commit'],version=identity['version'],clean=True),architectures=['x64','x86'],
                             candidate_id=identity['snapshot_id'],snapshot_sha256=snapshot_hash))
    return report

def required_jobs(plan):
    return ['Plan','Windows Release / x64','Windows Release / x86','Windows Release / Core','Windows Release / CTest']+['Windows Release / '+p['name'] for p in plan['matrix']]+['Windows Release / CTest Merge','Windows Release / Package']

def validate_attested_full(att, files, bundle):
    plan=json.loads(files['source-plan.json']);snapshot=json.loads(files['source-snapshot.json'])
    if snapshot['files']['ci-plan.json']!=evidence.sha256(files['source-plan.json']):raise ValueError('Attested partition plan differs from its Snapshot')
    report=json.loads(files[att['report']])
    if att['required_jobs']!=required_jobs(plan) or plan['source']['commit']!=att['commit'] or plan['source']['run_id']!=str(att['run_id']) or plan['source']['run_attempt']!=str(att['run_attempt']):
        raise ValueError('Attested source plan or required jobs differ')
    if report.get('evidence_mode')!='executed' or plan['reused_core']:raise ValueError('Only a full executed run can create a new source baseline')
    original_permit=json.loads(files[evidence.report_key(report['release']['packaging_permit'])])
    if original_permit['ci']!=report['ci'] or original_permit['status']!='tests-passed' or original_permit['schema']!=SCHEMA:
        raise ValueError('Attested Package did not use the original accepted CI permit')
    cases,core=validate_coverage(plan,report,lambda p:files[evidence.report_key(p)],bundle,
                                 att['snapshot_sha256'],evidence.sha256(files['source-bundle.json']))
    if any(c['evidence_mode']!='executed' for c in cases.values()) or any(not c['executed'] or c['reused'] for c in core.values()):raise ValueError('A reused run cannot establish a full baseline')
    results={}
    for path in report['ci']['core_receipts']:
        path=evidence.report_key(path);receipt=json.loads(files[path])
        for row in receipt['results']:
            logs={s:files[path.rsplit('/',1)[0]+'/'+row[s]] for s in ('stdout','stderr')}
            results[row['name']]=(row,receipt,path,logs)
    return results

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('mode',choices=['plan','selection','collect','core-check','coverage','aggregate'])
    parser.add_argument('--root',type=pathlib.Path,default=pathlib.Path(__file__).resolve().parents[1])
    parser.add_argument('--input',type=pathlib.Path);parser.add_argument('--output',type=pathlib.Path)
    parser.add_argument('--snapshot-root',type=pathlib.Path);parser.add_argument('--partition')
    parser.add_argument('--evidence-root',type=pathlib.Path);parser.add_argument('--snapshot-hash')
    parser.add_argument('--env-file',type=pathlib.Path)
    parser.add_argument('--before-package',action='store_true')
    a=parser.parse_args()
    if a.mode=='plan':
        payload=json.loads(a.input.read_bytes())
        plan=make_plan(payload['inventories'],payload['source'],payload['bundle'],payload.get('reused_core'))
        plan['validation_environment']=payload['validation_environment']
        a.output.write_text(json.dumps(plan,indent=2,ensure_ascii=False),encoding='utf-8')
    elif a.mode=='selection':
        plan=json.loads((a.snapshot_root/'ci-plan.json').read_bytes());part=partition(plan,a.partition)
        if a.input:
            payload=json.loads(a.input.read_bytes());actual_inventory_matches(plan,payload['preset'],payload['inventory'])
        selection=fixture_closure(plan,part)
        rows=[r for r in plan['rows'] if r['preset']=='windows-'+part['architecture'] and r['name'] in selection]
        reused={}
        for row in rows:
            if row['classification']['policy']!='equivalence':continue
            env=json.loads(a.env_file.read_bytes())
            try:
                bindings=make_bindings(a.root,a.snapshot_root,plan,row,env,declared_invocation(row))
                proof=reuse_case(row,bindings,env,load_source(a.snapshot_root,indexed=True))
            except (ValueError,OSError,KeyError,TypeError) as error:
                print(f"{row['name']} will execute: {error}")
                proof=None
            if proof:reused[row['name']]=proof
        fixtures=sorted({f for row in rows for f in row['requires']+row['setup']})
        a.output.write_text(json.dumps(dict(canonical=part['tests'],selected=selection,fixtures=fixtures,reused=reused)),encoding='utf-8')
    elif a.mode=='collect':
        collect_group(a.root,a.snapshot_root,a.evidence_root,a.partition,a.snapshot_hash)
    elif a.mode=='core-check':
        core=check_core(a.snapshot_root,a.evidence_root,a.snapshot_hash)
        print(f"Verified all {len(core)} Core binaries: {sum(r['executed'] for r in core.values())} executed, {sum(r['reused'] for r in core.values())} reused")
    elif a.mode=='aggregate':
        a.output.write_text(json.dumps(aggregate(a.root,a.snapshot_root,a.evidence_root,a.snapshot_hash),indent=2,ensure_ascii=False),encoding='utf-8')
    else:
        plan=json.loads((a.snapshot_root/'ci-plan.json').read_bytes());report=json.loads(a.input.read_bytes())
        bundle=(a.snapshot_root/'core-tests/bundle.json').read_bytes()
        cases,core=validate_coverage(plan,report,lambda p:read_local(a.root,p),json.loads(bundle),
                                     a.snapshot_hash,evidence.sha256(bundle),load_source(a.snapshot_root),a.before_package,
                                     bind_current=lambda row,env:make_bindings(a.root,a.snapshot_root,plan,row,env,declared_invocation(row)))
        print(f'Complete CI RELEASE coverage: {len(cases)} native tests and {len(core)} Core binaries')

if __name__=='__main__':main()
