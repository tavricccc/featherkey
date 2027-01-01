"""Which release tests run on which runner: case classification, partitions and environment matching."""
from __future__ import annotations
import copy, hashlib, json, pathlib, re

SCHEMA = 6
COSTS = json.loads(pathlib.Path(__file__).with_name('release-costs.json').read_bytes())

def _is_non_windows_cfg(line: str) -> bool:
    match = re.match(r'^#!?\[cfg\(([^]]*)\)\]', line)
    if not match:
        return False
    expr = match.group(1)
    if re.search(r'\bnot\s*\(\s*windows\s*\)', expr):
        return True
    if re.search(r'\bwindows\b', expr) or re.search(r'\bnot\s*\(\s*(?:unix|target_os\b)', expr):
        return False
    return bool(re.search(r'\bunix\b|target_os\s*=\s*"(?:macos|linux)"', expr))

def _has_windows_tests(path: pathlib.Path) -> bool:
    attrs: list[str] = []
    test_count = 0
    for raw in path.read_text(encoding='utf-8').splitlines():
        line = raw.strip()
        if line.startswith('#![cfg(') and _is_non_windows_cfg(line):
            return False
        if not line or line.startswith('//'):
            continue
        if line.startswith('#['):
            attrs.append(line)
            continue
        if attrs:
            if any(re.match(r'^#\[test\]', attr) for attr in attrs):
                test_count += 1
                if not any(_is_non_windows_cfg(attr) for attr in attrs):
                    return True
            attrs.clear()
    return test_count == 0

def core_suite_names():
    tests = pathlib.Path(__file__).resolve().parents[1] / 'upstream' / 'shanjie' / 'core' / 'tests'
    # The rule of Get-CoreIntegrationTests in core-shards.psm1; tests/release_parallel.ps1 compares the two lists.
    return {path.stem for path in tests.glob('*.rs') if _has_windows_tests(path)} | {'core'}
TIMING_CORE = frozenset({'engine_fuzzy', 'engine_learn', 'engine_lm', 'engine_mixed',
                         'engine_newword', 'engine_predict', 'engine_replay', 'engine_rerank'})
LATENCY_ORDER = ('engine_lm', 'engine_replay', 'engine_newword')
FAST = ('fast.infrastructure','fast.prepare-core','fast.rust.shared','fast.rust.windows','fast.upstream-data')
DATA_CASES = frozenset({'fast.infrastructure','fast.upstream-data','full.dist-data'})
MIXED_CASES = (pathlib.Path(__file__).resolve().parents[1] / 'tests/mixed_regression_cases.txt').read_text(encoding='utf-8').splitlines()
def mixed_regressions(level, arch):
    return tuple(f'{level}.mixed-regression.{case}.{arch}' for case in ('compile', *MIXED_CASES))

BOOTSTRAP = (*FAST, *mixed_regressions('full', 'x64'))

def digest(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(',', ':'), ensure_ascii=False).encode()).hexdigest()

def key(row):
    return row['preset'] + '::' + row['name']

def properties(test):
    return {p['name']:p['value'] for p in test.get('properties',[])}

def split_property(value):
    if value is None:return []
    if isinstance(value,list):return [part for item in value for part in str(item).split(';') if part]
    return [part for part in str(value).split(';') if part]

def classify(name, props):
    labels=split_property(props.get('LABELS'))
    if props.get('FIXTURES_SETUP'):
        return dict(category='A',policy='execute',reason='Required fixture initialization on each consuming runner')
    if name=='full.dist-data':
        return dict(category='A',policy='equivalence',reason='Pinned data, profiles and static verification under the same PowerShell and Git')
    if name in DATA_CASES or name=='fast.rust.shared':
        return dict(category='A',policy='execute',reason='Always execute as part of the per-run FAST gate')
    if name=='release.package' or 'smoke' in labels or name=='fast.rust.windows' or name.startswith('release.ui.'):
        return dict(category='B',policy='execute',reason='New-version surface, smoke, installer/version contract or UI artifact')
    return dict(category='C',policy='execute',reason='Dependency closure for the new native binaries is not yet proven equivalent')

def rows_from_inventories(inventories, require_both=True):
    rows=[]
    for preset, inventory in inventories.items():
        for test in inventory['tests']:
            p=properties(test);labels=split_property(p.get('LABELS'))
            required=('full' in labels or 'release' in labels) if preset=='windows-x64' else 'release' in labels
            if not required:continue
            ci_safe=not ('ui' in labels and 'ci-safe' not in labels)
            rows.append(dict(preset=preset,name=test['name'],command=test['command'],labels=labels,
                             locks=split_property(p.get('RESOURCE_LOCK')),processors=int(p.get('PROCESSORS',1)),timeout=float(p.get('TIMEOUT',0)),
                             requires=split_property(p.get('FIXTURES_REQUIRED')),setup=split_property(p.get('FIXTURES_SETUP')),
                             cleanup=split_property(p.get('FIXTURES_CLEANUP')),depends=split_property(p.get('DEPENDS')),
                             cost=float(p.get('COST',1)),ci_required=ci_safe,classification=classify(test['name'],p),
                             subcases=test.get('subcases',[])))
    if len({key(r) for r in rows})!=len(rows) or (require_both and not all(any(r['preset']==p for r in rows) for p in ('windows-x64','windows-x86'))):
        raise ValueError('Both complete architecture inventories are required without duplicates')
    return rows

def case_cost(row):
    return COSTS['ctest_seconds'].get(key(row),row['cost'])

def native_partitions(rows):
    # Keep x64 unit and mixed tests on the same Cargo target to compile once.
    partitions=[dict(id='bootstrap',architecture='x64',name='FAST',phase='Bootstrap',tests=[r['name'] for r in rows if r['preset']=='windows-x64' and r['name'] in BOOTSTRAP])]
    if sorted(partitions[0]['tests'])!=sorted(BOOTSTRAP):raise ValueError('FAST and the x64 Cargo group are mandatory')
    for architecture in ('x64','x86'):
        remaining=[r for r in rows if r['ci_required'] and r['preset']=='windows-'+architecture and r['name'] not in ('full.core-suite','release.package') and not (architecture=='x64' and r['name'] in BOOTSTRAP)]
        # x86 only carries the payload fixture and two smoke tests: one runner.
        count=3 if architecture=='x64' else 1
        bins=[[] for _ in range(count)];loads=[0.0]*count
        for row in sorted(remaining,key=lambda r:(-case_cost(r),r['name'])):
            i=min(range(count),key=lambda j:(loads[j],j));bins[i].append(row);loads[i]+=case_cost(row)
        if any(not b for b in bins):raise ValueError('A native partition cannot be empty')
        for i,group in enumerate(bins,1):
            partitions.append(dict(id=f'{architecture}-{i}',architecture=architecture,name=f'CTest {architecture} {i}',phase='Verify',
                                   role='native',tests=[r['name'] for r in group]))
    assigned=[('windows-'+p['architecture'],n) for p in partitions for n in p['tests']]
    required=[(r['preset'],r['name']) for r in rows if r['ci_required'] and r['name'] not in ('full.core-suite','release.package')]
    if len(assigned)!=len(required) or set(assigned)!=set(required):raise ValueError('Native ownership must cover every required test exactly once')
    return partitions

def core_partitions(names, weights=None, maximum=6):
    if not names:return []
    weights=weights or COSTS['core_seconds']
    names=list(names)
    latency=[n for n in LATENCY_ORDER if n in names]
    atoms=[[n] for n in names if n not in latency and n!='engine_cap']
    # Preserve both the dedicated cap runner and the original sequential latency order.
    fixed=([['engine_cap']] if 'engine_cap' in names else [])+([latency] if latency else [])
    atom_weight=lambda a:sum(weights.get(n,5) for n in a)
    lower=max([atom_weight(a) for a in atoms+fixed],default=1)
    total=sum(weights.get(n,5) for n in names)
    best=None
    for count in range(max(1,len(fixed)),min(maximum,len(atoms)+len(fixed))+1):
        bins=copy.deepcopy(fixed)+[[] for _ in range(count-len(fixed))]
        available=list(range(len(fixed),count))
        if atoms and not available:continue
        loads=[atom_weight(a) for a in bins]
        for atom in sorted(atoms,key=lambda a:(-atom_weight(a),a[0])):
            i=min(available,key=lambda j:(loads[j],j));bins[i]+=atom;loads[i]+=atom_weight(atom)
        if any(not b for b in bins):continue
        best=bins
        if max(loads)<=lower*1.05:break
    if best is None:raise ValueError('Cannot schedule the Core remainder without empty jobs')
    if sorted(n for b in best for n in b)!=sorted(names):raise ValueError('Core ownership is incomplete or duplicated')
    return [dict(id=f'core-{i}',name=f'Core {i}',phase='Core',architecture='',role='core-run',tests=group) for i,group in enumerate(best,1)]

def environment_matches(old, current, timing=False):
    fields=('ImageVersion','ImageOS','os','machine','workspace','rustc','cargo','cmake','pwsh','native_toolchain',
            'NUMBER_OF_PROCESSORS','logical_processors','RUSTFLAGS','CARGO_ENCODED_RUSTFLAGS','RUST_TEST_THREADS',
            'TZ','LANG','system_dlls','test_environment')
    required=('ImageVersion','ImageOS','os','machine','workspace','rustc','cargo','cmake','pwsh','native_toolchain','logical_processors','system_dlls')
    if not old or not current or any(not old.get(k) or not current.get(k) for k in required):
        return False
    if any(old.get(k)!=current.get(k) for k in fields):return False
    if not timing:return True
    # Same hardware and a recorded idle/load envelope. No old measurements means execution.
    for k in ('cpu_id','cpu_name','cpu_max_clock_mhz','memory_total_bytes','timing_runner_class'):
        if not old.get(k) or old.get(k)!=current.get(k):return False
    for e in (old,current):
        load=e.get('background_cpu_percent');free=e.get('memory_available_bytes')
        if type(load) not in (int,float) or not 0<=load<=20 or type(free) not in (int,float) or free<8*1024**3:
            return False
    return True

def make_plan(inventories, identity, bundle, reused_core=None):
    rows=rows_from_inventories(inventories);reused_core=reused_core or {}
    names=[b['name'] for b in bundle['binaries']]
    name_set=set(names)
    if len(names)!=len(name_set) or name_set!=core_suite_names() or not set(reused_core)<=name_set:
        raise ValueError('Core binaries must match the pinned upstream suite')
    native=native_partitions(rows)
    core=core_partitions([n for n in names if n not in reused_core])
    return dict(schema=SCHEMA,source=identity,rows=rows,native=native,core=core,reused_core=reused_core,
                full_counts={p:sum(r['preset']==p for r in rows) for p in inventories},
                matrix=[{k:p.get(k,'') for k in ('id','name','phase','architecture','role')} for p in native if p['id']!='bootstrap']+
                       [{k:p[k] for k in ('id','name','phase','architecture','role')} for p in core])

def declared_invocation(row):
    result=dict(CaseId=None,Architecture=row['preset'].removeprefix('windows-'),Interaction='windows',Scenario=None,Mode=None,HarnessPath=None,PayloadRoot=None)
    command=row['command']
    for i,arg in enumerate(command):
        if not isinstance(arg,str) or not arg.startswith('-') or arg[1:] not in result:continue
        if i+1<len(command):result[arg[1:]]=command[i+1]
    return result

def partition(plan, name):
    matches=[p for p in plan['native']+plan['core'] if p['id']==name]
    if len(matches)!=1:raise ValueError('Unknown or duplicate CI partition')
    return matches[0]

def fixture_closure(plan, part):
    preset='windows-'+part['architecture'];lookup={r['name']:r for r in plan['rows'] if r['preset']==preset}
    selected=set(part['tests'])
    while True:
        required={f for n in selected for f in lookup[n]['requires']}
        added={r['name'] for r in lookup.values() if required.intersection(r['setup']+r['cleanup'])}
        if added<=selected:break
        selected|=added
    if any(set(lookup[n]['depends'])-selected for n in selected):
        raise ValueError('CTest dependency crosses a runner boundary')
    return sorted(selected)

def actual_inventory_matches(plan, preset, inventory):
    current=rows_from_inventories({preset:inventory},require_both=False)
    actual=[r for r in current if r['preset']==preset]
    expected=[r for r in plan['rows'] if r['preset']==preset]
    fields=('name','command','labels','locks','processors','requires','setup','cleanup','depends','timeout')
    def normalize(rows):
        return sorted([{k:r[k] for k in fields} for r in rows],key=lambda r:r['name'])
    if normalize(actual)!=normalize(expected):raise ValueError('Current CTest parameters, inventory, locks, timeout or processor contract differs from the sealed plan')

def simulate_wave(rows):
    todo=copy.deepcopy(rows);done=set();active=[];clock=0.0
    while todo or active:
        used=sum(r['processors'] for r in active)
        for row in sorted(todo,key=lambda r:(-r['cost'],r['name'])):
            if used+row['processors']>4 or any(f not in done for f in row['requires']):continue
            if any(set(row['locks']).intersection(r['locks']) for r in active):continue
            todo.remove(row);active.append(dict(row,end=clock+row['duration']));used+=row['processors']
        if not active:raise ValueError('Unsatisfied CTest fixture or processor contract')
        clock=min(r['end'] for r in active)
        for row in active:
            if row['end']<=clock+1e-7:done.update(row['setup'])
        active=[r for r in active if r['end']>clock+1e-7]
    return clock
