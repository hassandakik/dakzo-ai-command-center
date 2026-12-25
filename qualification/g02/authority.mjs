// Offline review primitives only. Caller context is NOT authenticated authority.
// No private keys, signing, persistence, enrollment, networking or admission here.
import { createHash, createPublicKey, verify } from 'node:crypto';

const LIMIT = 1024 * 1024;
const fail = code => { throw Error(code); };
const requireThat = (condition, code) => { if (!condition) fail(code); };
const isObject = v => v !== null && typeof v === 'object' && !Array.isArray(v);
const hash = bytes => createHash('sha256').update(bytes).digest('hex');
const sha = v => typeof v === 'string' && /^[0-9a-f]{64}$/.test(v);
const id = v => typeof v === 'string' && v.length > 0 && v.length <= 256 && !/[\u0000-\u001f\u007f]/.test(v);
const integer = v => Number.isSafeInteger(v) && v >= 0;
function unicode(s) {
  for (const c of s) { const p = c.codePointAt(0); if (p >= 0xd800 && p <= 0xdfff) fail('invalid surrogate'); }
  return s;
}
function fields(value, expected) {
  requireThat(isObject(value) && Object.keys(value).length === expected.length &&
    expected.every(k => Object.hasOwn(value, k)), 'invalid fields');
}

function snapshotBytes(bytes) {
  requireThat(Buffer.isBuffer(bytes) && ArrayBuffer.isView(bytes), 'invalid size');
  // Read intrinsic view metadata before allocating; caller properties are not bounds.
  const typedArray = Object.getPrototypeOf(Uint8Array.prototype);
  const get = name => Object.getOwnPropertyDescriptor(typedArray, name).get.call(bytes);
  const size = get('byteLength');
  requireThat(size <= LIMIT, 'invalid size');
  return Buffer.from(new Uint8Array(get('buffer'), get('byteOffset'), size));
}

export function parseStrict(bytes) {
  return parseSnapshot(snapshotBytes(bytes));
}

function parseSnapshot(bytes) {
  const s = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(bytes);
  let p = 0, count = 0;
  const ws = () => { while (/[ \t\r\n]/.test(s[p] ?? 'x')) p++; };
  function string() {
    const start = p++;
    while (p < s.length) {
      if (s[p] === '\\') { p += 2; continue; }
      if (s[p++] === '"') {
        try { return unicode(JSON.parse(s.slice(start, p))); }
        catch { fail('invalid string or surrogate'); }
      }
    }
    fail('invalid string');
  }
  function value(depth) {
    requireThat(depth <= 64, 'invalid depth');
    requireThat(++count <= 100000, 'invalid node count');
    ws();
    if (s[p] === '"') return string();
    if (s[p] === '{') {
      p++; ws(); const result = Object.create(null);
      if (s[p] === '}') { p++; return result; }
      while (true) {
        requireThat(s[p] === '"', 'invalid key'); const key = string();
        requireThat(!Object.hasOwn(result, key), 'duplicate key');
        ws(); requireThat(s[p++] === ':', 'invalid object');
        result[key] = value(depth + 1); ws();
        const next = s[p++]; if (next === '}') return result;
        requireThat(next === ',', 'invalid object'); ws();
      }
    }
    if (s[p] === '[') {
      p++; ws(); const result = [];
      if (s[p] === ']') { p++; return result; }
      while (true) {
        result.push(value(depth + 1)); ws();
        const next = s[p++]; if (next === ']') return result;
        requireThat(next === ',', 'invalid array');
      }
    }
    for (const [literal, v] of [['true', true], ['false', false], ['null', null]]) {
      if (s.startsWith(literal, p)) { p += literal.length; return v; }
    }
    const token = /^-?(?:0|[1-9][0-9]*)/.exec(s.slice(p));
    requireThat(token !== null, 'invalid value'); p += token[0].length;
    const n = Number(token[0]);
    requireThat(Number.isSafeInteger(n) && !/[.eE0-9]/.test(s[p] ?? 'x'), 'invalid number');
    return n;
  }
  const result = value(0); ws(); requireThat(p === s.length, 'invalid trailing data');
  return result;
}

// RFC8785 serialization for the bounded integer-only decision profile. Floats
// are refused, not rounded. Emit sorted keys directly so JS integer-key
// enumeration cannot override the required UTF16 lexical order.
export function canonical(value) {
  let count = 0, size = 0;
  const chunks = [];
  function append(text) {
    size += Buffer.byteLength(text, 'utf8');
    requireThat(size <= LIMIT, 'invalid size');
    chunks.push(text);
  }
  function quoted(s) {
    // Every UTF16 code unit contributes at least one output byte, and quotes
    // add two. Reject oversized input before escaping or scanning it.
    requireThat(s.length + 2 <= LIMIT - size, 'invalid size');
    append(JSON.stringify(unicode(s)));
  }
  function encode(v, depth) {
    requireThat(depth <= 64 && ++count <= 100000, 'invalid depth or node count');
    if (v === null || typeof v === 'boolean') { append(JSON.stringify(v)); return; }
    if (typeof v === 'string') { quoted(v); return; }
    if (typeof v === 'number') { requireThat(Number.isSafeInteger(v), 'invalid number'); append(JSON.stringify(v)); return; }
    if (Array.isArray(v)) {
      requireThat(v.length <= 100000, 'invalid array size');
      append('[');
      for (let i = 0; i < v.length; i++) {
        requireThat(Object.hasOwn(v, i), 'invalid array hole');
        if (i) append(',');
        encode(v[i], depth + 1);
      }
      append(']');
      return;
    }
    requireThat(isObject(v) && [null, Object.prototype].includes(Object.getPrototypeOf(v)), 'invalid object');
    const keys = Object.keys(v);
    requireThat(keys.length <= 100000 - count, 'invalid node count');
    keys.sort();
    append('{');
    for (let i = 0; i < keys.length; i++) {
      if (i) append(',');
      const k = keys[i];
      quoted(k);
      append(':');
      encode(v[k], depth + 1);
    }
    append('}');
  }
  encode(value, 0);
  return Buffer.from(chunks.join(''), 'utf8');
}
function timestamp(s) {
  requireThat(typeof s === 'string' && /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d{3})?Z$/.test(s), 'invalid UTC timestamp');
  const ms = Date.parse(s);
  requireThat(Number.isFinite(ms) && new Date(ms).toISOString() === s.replace(/(?<!\.\d{3})Z$/, '.000Z'), 'invalid UTC timestamp');
  return ms;
}
function signature(body, encoded, publicKey, domain) {
  requireThat(typeof domain === 'string' && /^[\x20-\x7e]{1,128}\x00$/.test(domain), 'invalid signature domain');
  requireThat(typeof encoded === 'string' && /^[A-Za-z0-9+/]{86}==$/.test(encoded), 'invalid signature');
  const bytes = Buffer.from(encoded, 'base64');
  requireThat(bytes.length === 64 && bytes.toString('base64') === encoded, 'invalid signature');
  requireThat(typeof publicKey === 'string' && publicKey.length <= 4096 && publicKey.startsWith('-----BEGIN PUBLIC KEY-----'), 'invalid public key');
  const key = createPublicKey(publicKey);
  requireThat(key.asymmetricKeyType === 'ed25519', 'invalid key algorithm');
  requireThat(verify(null, Buffer.concat([Buffer.from(domain), canonical(body)]), key, bytes), 'signature mismatch');
}
const HASH_FIELDS = ['candidate','source_tree','graph','artifact','definition','fixture','scope_binding','policy','authorization','observed_result','raw_evidence_manifest','reviewer_eligibility_record'].map(k => `${k}_sha256`);
const EXPECTED = [...HASH_FIELDS, 'deployment_id','subject','scope_slot','issuer_role','author_id','outcome','decision_epoch','witness_sequence','supersedes'];
const DECISION_FIELDS = [...EXPECTED, 'schema','decision_id','parent_proofs','signer_key_epoch','issued_utc','expires_utc','issuer_id','nonce','signature_algorithm','signature_base64'];
const result = extra => ({ ...extra, authorizes_execution: false, trust: 'CALLER_CONTEXT_NOT_AUTHENTICATED' });

export function checkDecision(bytes, context) {
  // Bound the copy first, then parse and identify the same private snapshot.
  // Caller-owned buffers can change while the supplied context is inspected.
  const snapshot = snapshotBytes(bytes);
  const e = parseSnapshot(snapshot); fields(e, DECISION_FIELDS);
  requireThat(e.schema === 6 && e.signature_algorithm === 'Ed25519', 'unsupported envelope profile');
  HASH_FIELDS.forEach(k => requireThat(sha(e[k]), 'invalid digest'));
  ['deployment_id','decision_id','subject','scope_slot','issuer_id','issuer_role','author_id','nonce'].forEach(k => requireThat(id(e[k]), 'invalid identifier'));
  ['decision_epoch','witness_sequence','signer_key_epoch'].forEach(k => requireThat(integer(e[k]), 'invalid epoch'));
  requireThat(['reviewer','owner','runner','claude'].includes(e.issuer_role), 'invalid role');
  requireThat(['PASS','FAIL','UNKNOWN','NOT_RUN','UNAVAILABLE','DEFER_DISABLED','APPROVED_DISABLED'].includes(e.outcome), 'invalid outcome');
  requireThat(e.supersedes === null || id(e.supersedes), 'invalid supersession');
  fields(context.expected, EXPECTED);
  EXPECTED.forEach(k => requireThat(e[k] === context.expected[k], 'binding mismatch'));
  const now = timestamp(context.now);
  requireThat(timestamp(e.issued_utc) <= now && now < timestamp(e.expires_utc), 'expired or future decision');
  requireThat(Array.isArray(context.registry) && context.registry.length <= 1024, 'invalid registry');
  const entries = context.registry.filter(k => k.issuer_id === e.issuer_id);
  requireThat(entries.length === 1, 'ambiguous or missing issuer'); const entry = entries[0];
  requireThat(entry.revoked === false && entry.role === e.issuer_role && entry.key_epoch === e.signer_key_epoch &&
    entry.eligibility_sha256 === e.reviewer_eligibility_record_sha256 && Array.isArray(entry.subjects) && entry.subjects.includes(e.subject), 'issuer not eligible');
  requireThat(timestamp(entry.valid_from) <= timestamp(e.issued_utc) && now < timestamp(entry.expires) && timestamp(e.expires_utc) <= timestamp(entry.expires), 'issuer validity');
  if (['reviewer','claude'].includes(e.issuer_role)) requireThat(e.issuer_id !== e.author_id, 'self review');
  requireThat(Array.isArray(context.consumed_nonces) && Array.isArray(context.decision_ids) &&
    !context.consumed_nonces.includes(e.nonce) && !context.decision_ids.includes(e.decision_id), 'replay');
  requireThat(isObject(context.parents) && Array.isArray(e.parent_proofs) && e.parent_proofs.length <= 10000, 'invalid parents');
  const parents = Object.create(null);
  for (const parent of e.parent_proofs) {
    fields(parent, ['subject','proof_sha256']);
    requireThat(id(parent.subject) && sha(parent.proof_sha256) && !Object.hasOwn(parents, parent.subject), 'invalid or duplicate parent');
    parents[parent.subject] = parent.proof_sha256;
  }
  requireThat(canonical(parents).equals(canonical(context.parents)), 'parent mismatch');
  const body = { ...e }; delete body.signature_base64;
  signature(body, e.signature_base64, entry.public_key, context.domain);
  return result({ signature_valid: true, envelope_sha256: hash(snapshot), subject: e.subject,
    limitation: 'Registry, time, parent proofs, replay index, graph semantics and raw evidence require independent protected validation.' });
}

// Proposed minimal receipt preflight, not the complete R6 event schema/service.
// It proves only bytes/signature/one-step continuity against supplied context.
export function checkWitness(eventBytes, receiptBytes, context) {
  const event = parseStrict(eventBytes), receipt = parseStrict(receiptBytes);
  fields(event, ['schema','deployment_id','epoch','sequence','previous_sha256','event_id','kind','intent_sha256','policy_epoch','stop_generation']);
  fields(receipt, ['schema','deployment_id','epoch','sequence','previous_sha256','event_sha256','durable','signature_base64']);
  requireThat(event.schema === 1 && receipt.schema === 1 && id(event.deployment_id) && id(event.event_id), 'invalid event');
  requireThat(['PREPARED','SENT','CONFIRMED','UNKNOWN','STOP'].includes(event.kind), 'invalid event kind');
  requireThat(sha(event.intent_sha256) && sha(event.previous_sha256) && sha(context.event_sha256), 'invalid event digest');
  for (const k of ['epoch','sequence','policy_epoch','stop_generation']) requireThat(integer(event[k]) && integer(context[k]), 'invalid event epoch');
  requireThat(event.deployment_id === context.deployment_id && event.epoch === context.epoch &&
    event.sequence === context.sequence + 1 && event.previous_sha256 === context.event_sha256 &&
    event.policy_epoch === context.policy_epoch && event.stop_generation === context.stop_generation, 'witness continuity mismatch');
  for (const k of ['deployment_id','epoch','sequence','previous_sha256']) requireThat(receipt[k] === event[k], 'receipt binding mismatch');
  requireThat(receipt.durable === true && receipt.event_sha256 === hash(canonical(event)), 'receipt event mismatch');
  const body = { ...receipt }; delete body.signature_base64;
  signature(body, receipt.signature_base64, context.public_key, context.domain);
  return result({ signature_valid: true, event_sha256: receipt.event_sha256,
    limitation: 'Durable flag is a signed claim, not storage/failure-domain proof. No genesis, CAS, append, admission, restore or rearm is performed.' });
}
