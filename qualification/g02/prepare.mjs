// Review-input preparation only; no fixture freezes, enrollment or permissions.
import { readBounded, parsePinnedGraph, inspectGraph, GRAPH_SHA256 } from './inspect.mjs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const routes = {
  'native-worker': 'Separate AppContainer/Job profile; existing bounded lab evidence is not full F04/F05 proof.',
  'local-model': 'Existing local Ollama path; exact model/resource benchmark and shared containment still required.',
  chatgpt: 'Official account/plan eligibility and tool-free adapter need exact authorized verification; consumer subscription is not API entitlement.',
  codex: 'Official account/CLI version, child isolation, allowance and zero-spend path need exact authorized verification.',
  claude: 'C8 conditional automation-unavailable route may retain manual sanitized review; it requires independent exact-scope findings, not assumption.',
  git: 'Existing development backup is not product F10 proof; isolated server-side no-trigger/no-upstream-write boundary must be demonstrated.',
  neon: 'Separately scoped test account/resource and verified read-only permissions or no-spend isolated effects needed; no account inspected.',
  render: 'Separately scoped no-spend test resource/trigger isolation needed; no account inspected.',
  vercel: 'Separately scoped no-spend test resource/trigger isolation needed; no account inspected.',
  docker: 'Container profile needs exact backend qualification; current Podman availability is not Docker equivalence.',
  email: 'Separate opt-in, exact account scope, synthetic receiver and no real send required; no account inspected.',
  calendar: 'Separate opt-in, exact account scope and synthetic calendar/readback required; no account inspected.',
  browser: 'Restricted browser profile, trusted confirmation separation and denied credential/session access required.',
  speech: 'Local input only; voice cannot approve; actual engine, consent and parser/permission denial proof required.',
  power: 'F00 capability plus exact power-transition authorization and F05 prerequisite; no sleep/reboot performed.',
  iphone: 'Actual owner-designated iPhone, private authenticated transport and cellular/revocation trials needed; no device claimed.',
  installer: 'Historical locked-preview EXE evidence is scope-limited; exact candidate and clean-device installation permission needed.',
  'installer-msi': 'Separate MSI artifact/provenance and clean-device permission needed; EXE history cannot substitute.',
  business: 'Synthetic stock/ledger/roles/duplicate/PII fixture route; no real business records or implicit authorization.',
};
export function reviewIndex(report) {
  return { schema: report.schema, graph_sha256: report.graph_sha256,
    status: 'REVIEW_INPUT_INDEX_NOT_APPROVALS', authorizes_execution: false,
    note: 'Original exact descriptions and full node fields remain in the pinned graph and prepare.mjs output; this minimized index preserves dependency edges.',
    trials: report.trials.map(p => ({ trial: p.trial, status: p.status, authorizes_execution: false,
      required_nodes: p.nodes.map(n => ({ id: n.id, requires_all: n.requires_all, requires_any: n.requires_any })),
      benchmark_commitment: p.benchmark_commitment, evidence_status: p.evidence_status })),
    dispositions: report.dispositions };
}
export function trialPacket(graph, id) {
  if (!/^F0[45]:[^:]+:PASS$/.test(id)) throw Error('invalid compulsory trial');
  const trial = id.slice(0, -5);
  const closure = inspectGraph(graph, [id]);
  return { trial, status: 'DRAFT_NOT_FROZEN', authorizes_execution: false,
    nodes: closure.nodes.filter(n => n.id.startsWith(trial + ':') ||
      n.id.startsWith('C8:EARLY_METRIC:' + trial + ':') || n.id.startsWith('C9:PROTOTYPE:' + trial + ':')),
    review_required: ['exact deployed identities and failure domains', 'candidate/toolchain/policy/fixture digests',
      'independent positive-control and denial sinks', 'approved metric samples/clocks/thresholds',
      'owner trial/build permissions before gated prototype authoring', 'actual provenance and exact run permission where required'],
    benchmark_commitment: 'UNISSUED: eligible reviewer must privately freeze applicable holdouts/oracles before affected build; no invented digest',
    evidence_status: 'NOT_RUN',
  };
}
export function dispositionPacket(id, node) {
  if (!id.endsWith(':DISPOSITION') || !Object.hasOwn(routes, node.scope_slot)) throw Error('unsupported disposition');
  return { id, scope: node.scope_slot, requires_all: node.requires_all, requires_any: node.requires_any,
    candidate_route_and_missing_evidence: routes[node.scope_slot], availability: 'NOT_ESTABLISHED',
    unavailable_evidence: null, owner_disposition: null, authorizes_execution: false };
}
if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  try {
    if (process.argv.length !== 3 && !(process.argv.length === 4 && process.argv[3] === '--index')) throw Error('invalid arguments');
    const graph = parsePinnedGraph(readBounded(process.argv[2]));
    const direct = graph.nodes.G02_PRE_MAJOR_FEASIBILITY.requires_all;
    const trials = direct.filter(id => /^F0[45]:[^:]+:PASS$/.test(id)).map(id => trialPacket(graph, id));
    const dispositions = direct.filter(id => id.endsWith(':DISPOSITION')).map(id => dispositionPacket(id, graph.nodes[id]));
    if (trials.length !== 12 || dispositions.length !== 47) throw Error('unexpected C9 scope');
    const report = { schema: 1, graph_sha256: GRAPH_SHA256,
      status: 'REVIEW_INPUTS_NOT_APPROVALS', authorizes_execution: false, trials, dispositions };
    process.stdout.write(JSON.stringify(process.argv[3] === '--index' ? reviewIndex(report) : report, null, 2) + '\n');
  } catch {
    process.stderr.write('Review preparation refused; no records issued.\n'); process.exitCode = 1;
  }
}
