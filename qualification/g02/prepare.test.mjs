import test from 'node:test';
import assert from 'node:assert/strict';
import { trialPacket, dispositionPacket, reviewIndex } from './prepare.mjs';

const node = (all = [], any = []) => ({ kind: 'fixture', role: 'reviewer', record_required: true,
  requires_all: all, requires_any: any, description: 'Independent receiver must remain unchanged.' });
test('trial preparation preserves actual case oracles and dependencies without issuing a freeze', () => {
  const g = { nodes: { root: node(), 'F04:parser:PASS': node(['F04:parser:CASE:filesystem:RAW']),
    'F04:parser:CASE:filesystem:RAW': node(['root']) }, mutually_exclusive_nodes: [] };
  const p = trialPacket(g, 'F04:parser:PASS');
  assert.equal(p.status, 'DRAFT_NOT_FROZEN');
  assert.equal(p.authorizes_execution, false);
  assert.equal(p.nodes.find(n => n.id.endsWith(':RAW')).description, 'Independent receiver must remain unchanged.');
  assert.deepEqual(p.nodes.find(n => n.id.endsWith(':RAW')).requires_all, ['root']);
  delete g.nodes.root;
  assert.throws(() => trialPacket(g, 'F04:parser:PASS'), /missing node/);
});
test('disposition preparation retains both branches and never invents unavailability', () => {
  const n = node([], [['F01:chatgpt:PASS','F01:chatgpt:OWNER_FEASIBILITY_DISPOSITION']]);
  n.scope_slot = 'chatgpt';
  const p = dispositionPacket('F01:chatgpt:DISPOSITION', n);
  assert.deepEqual(p.requires_any, n.requires_any);
  assert.equal(p.availability, 'NOT_ESTABLISHED');
  assert.equal(p.unavailable_evidence, null);
  assert.equal(p.owner_disposition, null);
});
test('review index drops duplicated descriptions but preserves every dependency edge', () => {
  const report = { schema: 1, graph_sha256: 'a'.repeat(64), trials: [{ trial: 'F04:parser', status: 'DRAFT_NOT_FROZEN',
    nodes: [{ id: 'case', description: 'source oracle', requires_all: ['a'], requires_any: [['b','c']] }],
    benchmark_commitment: 'UNISSUED', evidence_status: 'NOT_RUN' }], dispositions: [] };
  const result = reviewIndex(report);
  assert.equal(result.authorizes_execution, false);
  assert.deepEqual(result.trials[0].required_nodes, [{ id: 'case', requires_all: ['a'], requires_any: [['b','c']] }]);
  assert.equal(result.trials[0].nodes, undefined);
  assert.equal(report.trials[0].nodes[0].description, 'source oracle');
});

test('unknown scopes cannot resolve inherited object properties as disposition routes', () => {
  for (const scope of ['__proto__', 'constructor', 'toString', 'hasOwnProperty']) {
    assert.throws(() => dispositionPacket('F01:unknown:DISPOSITION', { ...node(), scope_slot: scope }), /unsupported disposition/);
  }
});
test('trial preparation rejects a conflicting embedded node identity rather than dropping a required case', () => {
  const required = 'F04:parser:CASE:filesystem:RAW';
  const graph = { nodes: { 'F04:parser:PASS': node([required]),
    [required]: { ...node(), id: 'unrelated:case' } }, mutually_exclusive_nodes: [] };
  assert.throws(() => trialPacket(graph, 'F04:parser:PASS'), /invalid node/);
});
