import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { inspectGraph, parsePinnedGraph, readBounded, summarize } from './inspect.mjs';

const node = (all = [], any = [], role = 'reviewer') => ({
  kind: 'fixture', requires_all: all, requires_any: any, role,
  record_required: role !== 'derived', required_outcome: 'PASS',
  scope_slot: 'fixture', artifact_slot: 'fixture', status: 'PASS',
});
function fixture() {
  return { nodes: { root: node(['a'], [['b', 'c']], 'derived'),
    a: node(['leaf']), b: node(['leaf']), c: node([], [], 'owner'), leaf: node() },
    mutually_exclusive_nodes: [['b', 'c']] };
}

test('closure follows every alternative and deduplicates common prerequisites', () => {
  const result = inspectGraph(fixture(), ['root']);
  assert.deepEqual(result.ids, ['a', 'b', 'c', 'leaf', 'root']);
  assert.deepEqual(result.leaves, ['c', 'leaf']);
  assert.deepEqual(result.roles, { derived: 1, owner: 1, reviewer: 3 });
  assert.deepEqual(result.exclusions, [['b', 'c']]);
  assert.deepEqual(result.nodes.find(n => n.id === 'root').requires_any, [['b', 'c']]);
});
test('requested root limits inventory but does not drop any dependencies', () => {
  const result = inspectGraph(fixture(), ['b']);
  assert.deepEqual(result.ids, ['b', 'leaf']);
  assert.deepEqual(result.exclusions, [['b', 'c']]);
});
test('missing roots and referenced nodes fail instead of returning a partial inventory', () => {
  assert.throws(() => inspectGraph(fixture(), ['absent']), /missing node/);
  const graph = fixture(); delete graph.nodes.leaf;
  assert.throws(() => inspectGraph(graph, ['root']), /missing node/);
});
test('cycles fail instead of appearing as satisfied shared dependencies', () => {
  const graph = fixture(); graph.nodes.leaf.requires_all = ['root'];
  assert.throws(() => inspectGraph(graph, ['root']), /cycle/);
});
test('malformed branches and exclusions fail closed', () => {
  for (const any of [[[]], ['b'], [[42]]]) {
    const graph = fixture(); graph.nodes.root.requires_any = any;
    assert.throws(() => inspectGraph(graph, ['root']), /invalid/);
  }
  const graph = fixture(); graph.mutually_exclusive_nodes = [['a', 'absent']];
  assert.throws(() => inspectGraph(graph, ['root']), /missing node/);
});
test('altered graph and oversized input cannot become an accepted C9 graph', () => {
  assert.throws(() => parsePinnedGraph(Buffer.from(JSON.stringify(fixture()))), /digest/);
  assert.throws(() => parsePinnedGraph(Buffer.alloc(64 * 1024 * 1024 + 1)), /size/);
});
test('bounded read returns exact bytes and rejects oversize without truncation', () => {
  const dir = mkdtempSync(join(tmpdir(), 'dakzo-g02-read-'));
  try {
    const path = join(dir, 'graph.json'); writeFileSync(path, '12345');
    assert.equal(readBounded(path, 5).toString(), '12345');
    assert.throws(() => readBounded(path, 4), /size/);
  } finally { rmSync(dir, { recursive: true }); }
});
test('bounded read refuses a FIFO with no writer without hanging', { skip: process.platform === 'win32' }, () => {
  const cli = fileURLToPath(new URL('./inspect.mjs', import.meta.url));
  const dir = mkdtempSync(join(tmpdir(), 'dakzo-g02-fifo-'));
  try {
    const path = join(dir, 'input.fifo');
    const created = spawnSync('mkfifo', [path], { encoding: 'utf8', timeout: 2000 });
    assert.ifError(created.error);
    assert.equal(created.status, 0, created.stderr);
    const result = spawnSync(process.execPath, [cli, path], { encoding: 'utf8', timeout: 2000 });
    assert.ifError(result.error);
    assert.equal(result.status, 1);
    assert.equal(result.stdout, '');
    assert.match(result.stderr, /invalid file size/);
  } finally { rmSync(dir, { recursive: true }); }
});
test('PASS strings are never authenticated gate evidence', () => {
  const graph = fixture();
  graph.nodes.G02_PRE_MAJOR_FEASIBILITY = node(['root'], [], 'derived');
  graph.nodes.G02_PRE_MAJOR = node(['G02_PRE_MAJOR_FEASIBILITY']);
  const result = summarize(graph);
  assert.equal(result.authorizes_execution, false);
  assert.equal(result.proof_admission, 'NOT_IMPLEMENTED');
  assert.equal(result.direct_prerequisites[0].status, 'BLOCKED');
  assert.deepEqual(result.counts, { satisfied: 0, pending: 0, blocked: 1 });
  assert.equal(result.direct_prerequisites[0].dependency_nodes, 5);
});

test('CLI rejects invalid arguments and unpinned input without disclosing contents', () => {
  const cli = fileURLToPath(new URL('./inspect.mjs', import.meta.url));
  const dir = mkdtempSync(join(tmpdir(), 'dakzo-g02-cli-'));
  try {
    const path = join(dir, 'private-input.json');
    writeFileSync(path, 'synthetic-private-marker');
    for (const args of [[], [path, '--approve'], [path]]) {
      const result = spawnSync(process.execPath, [cli, ...args], { encoding: 'utf8', timeout: 10000 });
      assert.ifError(result.error);
      assert.equal(result.status, 1);
      assert.equal(result.stdout, '');
      assert.match(result.stderr, /G02 inspection refused:/);
      assert.ok(!result.stderr.includes(path));
      assert.ok(!result.stderr.includes('synthetic-private-marker'));
    }
  } finally { rmSync(dir, { recursive: true }); }
});

test('invalid node identifiers are not echoed into diagnostics', () => {
  const secret = 'synthetic-private-path/\nprivate-marker';
  const check = (action, expected) => assert.throws(action, error => {
    assert.equal(error.message, expected);
    return true;
  });
  check(() => inspectGraph(fixture(), [secret]), 'missing node');
  const cycle = fixture();
  cycle.nodes[secret] = node([secret]);
  check(() => inspectGraph(cycle, [secret]), 'cycle detected');
  const invalid = fixture();
  invalid.nodes[secret] = null;
  check(() => inspectGraph(invalid, [secret]), 'invalid node');
});

test('structural counts preserve literal role and kind names even when they collide with object properties', () => {
  const graph = fixture();
  graph.nodes.a.role = '__proto__';
  graph.nodes.b.role = 'constructor';
  graph.nodes.a.kind = 'toString';
  graph.nodes.b.kind = 'toString';
  const report = JSON.parse(JSON.stringify(inspectGraph(graph, ['root'])));
  assert.equal(Object.hasOwn(report.roles, '__proto__'), true);
  assert.equal(report.roles['__proto__'], 1);
  assert.equal(report.roles.constructor, 1);
  assert.equal(report.kinds.toString, 2);
  assert.equal(Object.values(report.roles).reduce((a, b) => a + b, 0), report.ids.length);
  assert.equal(Object.values(report.kinds).reduce((a, b) => a + b, 0), report.ids.length);
});

test('pre-major inventory refuses a detached or optional feasibility gate', () => {
  for (const required of [node(['root']), node([], [['G02_PRE_MAJOR_FEASIBILITY', 'root']])]) {
    const graph = fixture();
    graph.nodes.G02_PRE_MAJOR_FEASIBILITY = node(['root'], [], 'derived');
    graph.nodes.G02_PRE_MAJOR = required;
    assert.throws(() => summarize(graph), /invalid direct gate/);
  }
});

test('graph size checks use actual view length, not caller-controlled properties', () => {
  const oversized = Buffer.alloc(64 * 1024 * 1024 + 1);
  Object.defineProperties(oversized, { length: { value: 1 }, byteLength: { value: 1 } });
  assert.throws(() => parsePinnedGraph(oversized), /invalid graph size/);
});

test('unpinned graph bytes do not invoke caller-controlled view accessors', () => {
  const bytes = Buffer.from('{}');
  for (const key of ['length', 'byteLength', 'byteOffset', 'buffer', 'toString']) {
    Object.defineProperty(bytes, key, { get() { throw Error('caller accessor invoked'); } });
  }
  assert.throws(() => parsePinnedGraph(bytes), /C9 graph digest mismatch/);
});
