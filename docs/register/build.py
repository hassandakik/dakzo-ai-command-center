"""Builds the registers from assessment.txt, ui.txt, evidence.json and the unchanged original crosswalk.
Usage: python3 docs/register/build.py <verified commit>"""
import csv, json, pathlib, re, sys
here = pathlib.Path(__file__).parent; root = here.parent.parent
STATUS = {'I': 'implemented', 'P': 'partial', 'O': 'not_implemented', 'X': 'needs_outside_input', 'R': 'review_or_release'}
commit = sys.argv[1]; assert re.fullmatch('[0-9a-f]{40}', commit), 'full commit needed'
evidence = json.loads((here / 'evidence.json').read_text('utf8'))
rust = ''.join(p.read_text('utf8') for p in (root / 'src-tauri/src').rglob('*.rs'))
for key, (files, tests) in evidence.items():
    for f in files.split():
        assert f == 'src-tauri' or f == 'tests' or (root / f).exists(), (key, f)
    for name in re.findall(r'\b[a-z0-9]+(?:_[a-z0-9]+){4,}\b', tests): assert f'fn {name}(' in rust, (key, name)
def rows(name, parts): return [l.split('|', parts) for l in (here / name).read_text('utf8').splitlines() if l and l[0] != '#']
def proof(keys):
    keys = [] if keys == '-' else keys.split()
    return sorted({f for k in keys for f in evidence[k][0].split()}), [evidence[k][1] for k in keys]
original = list(csv.DictReader(open(root / 'docs/batch1-roadmap-crosswalk.csv', encoding='utf8')))
mine = {r[0]: r for r in rows('assessment.txt', 3)}
assert len(original) == 235 and set(mine) == {o['Requirement ID'] for o in original}, 'IDs differ from the original 235'
out = []
for o in original:
    _, s, keys, left = mine[o['Requirement ID']]; files, tests = proof(keys)
    assert s == 'I' or left or s == 'O', o['Requirement ID']; assert s != 'I' or files, o['Requirement ID']
    out.append({'id': o['Requirement ID'], 'acceptance_id': o['Original acceptance ID'], 'phase': o['Working completion phase'], 'requirement': o['Original approved requirement'], 'acceptance': o['Original acceptance assertion'],
                'status': STATUS[s], 'sources': files, 'tests': tests, 'remaining': left or ('No implementation yet.' if s == 'O' else 'Confirm on the owner’s computer; independent review.'),
                'depends_on': 'Owner’s run and independent review' if s in 'IPO' else 'Owner, reviewer or outside service', 'qualification': 'NOT_QUALIFIED', 'verified_commit': commit if files else None})
ui = [{'id': i, 'requirement': t, 'status': STATUS[s], 'sources': proof(k)[0], 'tests': proof(k)[1], 'remaining': n, 'verified_commit': commit} for i, t, s, k, n in rows('ui.txt', 4)]
count = lambda a: {v: sum(r['status'] == v for r in a) for v in STATUS.values()}
note = ('Development status. The automatic tests pass on Linux and, except for those that need Linux, on a Windows Server 2025 machine of GitHub '
        '(run 51717747498, commit cdd3129: program tests, whole app with a stand-in for the AI model, installer). That machine has no real AI model, battery '
        'or microphone. Nothing here is a gate decision, an independent review or proof on the owner’s computer.')
for name, data in (('requirements', out), ('ui-requirements', ui)):
    (here / f'{name}.json').write_text(json.dumps({'schema': 2, 'note': note, 'commit': commit, 'counts': count(data), 'requirements': data}, ensure_ascii=False, indent=1) + '\n', 'utf8')
    lines = [f'# {"Original 235 requirements" if name == "requirements" else "New interface requirements"}', '', note, '', f'Commit `{commit}`. ' + ', '.join(f'{v.replace("_", " ")}: {n}' for v, n in count(data).items()) + '.', '', '| ID | Requirement | Status | Tests | Still missing |', '| --- | --- | --- | --- | --- |']
    lines += [f'| {r["id"]} | {r["requirement"]} | {r["status"].replace("_", " ")} | {"; ".join(r["tests"])} | {r["remaining"]} |' for r in data]
    (here / f'{name}.md').write_text('\n'.join(lines) + '\n', 'utf8')
print(count(out), count(ui))
