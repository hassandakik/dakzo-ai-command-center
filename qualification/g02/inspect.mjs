// Read-only planning support. This is deliberately NOT a decision verifier.
import { createHash } from 'node:crypto';
import { constants, openSync, closeSync, fstatSync, readSync, statSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { resolve } from 'node:path';

const MAX_BYTES = 64 * 1024 * 1024;
export const GRAPH_SHA256 = 'faee008ff16e0d189dbdc6a11f86d1106053c0fde76fb477a958113d6fe8b536';
const DIRECT = 'G02_PRE_MAJOR_FEASIBILITY';
const PREMAJOR = 'G02_PRE_MAJOR';

export function readBounded(path, limit = MAX_BYTES) {
  if (!Number.isSafeInteger(limit) || limit < 1 || limit > MAX_BYTES) throw Error('invalid size limit');
  // Reject non-regular inputs before opening. On POSIX, a path replaced with a
  // FIFO between stat and open must not block before the descriptor check.
  if (!statSync(path).isFile()) throw Error('invalid file size');
  const fd = openSync(path, constants.O_RDONLY | (constants.O_NONBLOCK ?? 0));
  try {
    const stat = fstatSync(fd);
    if (!stat.isFile() || stat.size > limit) throw Error('invalid file size');
    const chunks = [];
    let total = 0;
    // Read one extra byte to detect growth beyond the limit after fstat.
    while (total <= limit) {
      const chunk = Buffer.alloc(Math.min(64 * 1024, limit + 1 - total));
      const count = readSync(fd, chunk, 0, chunk.length, null);
      if (!count) break;
      chunks.push(chunk.subarray(0, count));
      total += count;
    }
    if (total > limit) throw Error('invalid file size');
    return Buffer.concat(chunks, total);
  } finally { closeSync(fd); }
}

export function parsePinnedGraph(bytes) {
  if (!Buffer.isBuffer(bytes)) throw Error('invalid graph size');
  // Bound the actual view before copying. Do not consult caller-owned properties
  // or methods. Hash and decode the same private snapshot, even for shared input.
  const typedArray = Object.getPrototypeOf(Uint8Array.prototype);
  const get = name => Object.getOwnPropertyDescriptor(typedArray, name).get.call(bytes);
  const size = get('byteLength');
  if (size > MAX_BYTES) throw Error('invalid graph size');
  const snapshot = Buffer.from(new Uint8Array(get('buffer'), get('byteOffset'), size));
  if (createHash('sha256').update(snapshot).digest('hex') !== GRAPH_SHA256) throw Error('C9 graph digest mismatch');
  return JSON.parse(snapshot.toString('utf8'));
}

function checkList(list, nonempty = false) {
  if (!Array.isArray(list) || (nonempty && !list.length) ||
      list.some(id => typeof id !== 'string' || !id.length)) throw Error('invalid dependency list');
}

export function inspectGraph(graph, roots) {
  if (!graph || typeof graph.nodes !== 'object' || !graph.nodes || Array.isArray(graph.nodes)) {
    throw Error('invalid graph nodes');
  }
  checkList(roots, true);
  const nodes = graph.nodes;
  const get = id => {
    if (!Object.hasOwn(nodes, id)) throw Error('missing node');
    return nodes[id];
  };
  const state = new Map();
  const stack = roots.map(id => [id, false]);
  while (stack.length) {
    const [id, exiting] = stack.pop();
    if (exiting) { state.set(id, 2); continue; }
    if (state.get(id) === 2) continue;
    if (state.get(id) === 1) throw Error('cycle detected');
    const n = get(id);
    if (!n || typeof n !== 'object' || typeof n.role !== 'string' ||
        typeof n.record_required !== 'boolean' ||
        (Object.hasOwn(n, 'id') && n.id !== id)) throw Error('invalid node');
    checkList(n.requires_all);
    if (!Array.isArray(n.requires_any)) throw Error('invalid alternatives');
    n.requires_any.forEach(group => checkList(group, true));
    state.set(id, 1);
    stack.push([id, true]);
    for (const parent of [...n.requires_all, ...n.requires_any.flat()]) stack.push([parent, false]);
  }
  if (!Array.isArray(graph.mutually_exclusive_nodes)) throw Error('invalid exclusions');
  const exclusions = graph.mutually_exclusive_nodes.filter(group => {
    checkList(group, true);
    group.forEach(get);
    return group.some(id => state.has(id));
  });
  const ids = [...state.keys()].sort();
  const roles = new Map();
  const kinds = new Map();
  for (const id of ids) {
    const n = nodes[id];
    roles.set(n.role, (roles.get(n.role) ?? 0) + 1);
    kinds.set(n.kind, (kinds.get(n.kind) ?? 0) + 1);
  }
  return {
    ids, roles: Object.fromEntries(roles), kinds: Object.fromEntries(kinds), exclusions,
    leaves: ids.filter(id => !nodes[id].requires_all.length && !nodes[id].requires_any.length),
    // Preserve AND lists, alternative groups and exclusion edges verbatim.
    nodes: ids.map(id => ({ id, ...nodes[id] })),
  };
}

export function summarize(graph) {
  const closure = inspectGraph(graph, [PREMAJOR]);
  const direct = graph.nodes[DIRECT];
  if (!graph.nodes[PREMAJOR].requires_all.includes(DIRECT) ||
      !direct || direct.requires_any.length || !direct.requires_all.length ||
      new Set(direct.requires_all).size !== direct.requires_all.length) throw Error('invalid direct gate');
  const rows = direct.requires_all.map(id => {
    const n = graph.nodes[id];
    const dependencies = inspectGraph(graph, [id]);
    return {
      id, kind: n.kind, scope: n.scope_slot, required_role: n.role,
      requires_all: n.requires_all, requires_any: n.requires_any,
      dependency_nodes: dependencies.ids.length, dependency_roles: dependencies.roles,
      root_record_dependencies: dependencies.leaves,
      status: 'BLOCKED',
      reason: 'No authenticated decision admission; required current protected records and independent review unavailable to this inspector.',
    };
  });
  return {
    schema: 1, assessment: 'STRUCTURAL_INVENTORY_WITHOUT_AUTHENTICATED_DECISIONS',
    authorizes_execution: false, proof_admission: 'NOT_IMPLEMENTED',
    note: 'Blocked counts mean no gate credit is asserted here. This inventory cannot determine whether a future external authority has admitted new records. All alternative paths are inventoried, not all required simultaneously.',
    graph_nodes: Object.keys(graph.nodes).length,
    premajor_dependency_nodes: closure.ids.length,
    dependency_roles: closure.roles, dependency_kinds: closure.kinds,
    root_record_dependencies: closure.leaves,
    relevant_exclusions: closure.exclusions,
    additional_premajor_requirements: graph.nodes[PREMAJOR].requires_all.filter(id => id !== DIRECT),
    counts: { satisfied: 0, pending: 0, blocked: rows.length },
    direct_prerequisites: rows,
  };
}

function main(args) {
  if (args.length < 1 || args.length > 3 ||
      (args.length === 2 && args[1] !== '--inventory') ||
      (args.length === 3 && args[1] !== '--node')) {
    throw Error('usage: inspect.mjs GRAPH.json [--inventory | --node EXACT_ID]');
  }
  const graph = parsePinnedGraph(readBounded(args[0]));
  let report;
  if (args[1] === '--inventory') report = inspectGraph(graph, [PREMAJOR]);
  else if (args[1] === '--node') {
    const closure = inspectGraph(graph, [args[2]]);
    report = { node: graph.nodes[args[2]], dependency_nodes: closure.ids.length,
      leaves: closure.leaves, exclusions: closure.exclusions };
  } else report = { graph_sha256: GRAPH_SHA256, ...summarize(graph) };
  process.stdout.write(JSON.stringify(report, null, 2) + '\n');
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  try { main(process.argv.slice(2)); }
  catch (error) {
    // Do not expose local paths or input contents in CLI diagnostics.
    const messages = new Set([
      'invalid size limit', 'invalid file size', 'invalid graph size', 'C9 graph digest mismatch',
      'invalid dependency list', 'invalid graph nodes', 'missing node', 'cycle detected',
      'invalid node', 'invalid alternatives', 'invalid exclusions', 'invalid direct gate',
      'usage: inspect.mjs GRAPH.json [--inventory | --node EXACT_ID]',
    ]);
    const codes = new Set(['ENOENT', 'EACCES', 'EPERM', 'ENOTDIR', 'ELOOP', 'EISDIR']);
    const reason = codes.has(error.code) ? error.code : messages.has(error.message) ? error.message : 'invalid graph or request';
    process.stderr.write(`G02 inspection refused: ${reason}\n`);
    process.exitCode = 1;
  }
}
