import test from 'node:test';
import assert from 'node:assert/strict';
import { generateKeyPairSync, sign, createHash } from 'node:crypto';
import { parseStrict, canonical, checkDecision, checkWitness } from './authority.mjs';

const hash = value => createHash('sha256').update(value).digest('hex');
const h = 'a'.repeat(64);
const domain = 'DAKZO/TEST-ONLY/R6\0'; // Proposed fixture domain, never a real enrollment.
const reviewer = generateKeyPairSync('ed25519');
const witness = generateKeyPairSync('ed25519');
const publicKey = pair => pair.publicKey.export({ format: 'pem', type: 'spki' });
function signed(value, pair, prefix) {
  const body = { ...value }; delete body.signature_base64;
  return { ...body, signature_base64: sign(null, Buffer.concat([Buffer.from(prefix), canonical(body)]), pair.privateKey).toString('base64') };
}
function fixture() {
  const bindings = Object.fromEntries(['candidate','source_tree','graph','artifact','definition','fixture','scope_binding','policy','authorization','observed_result','raw_evidence_manifest','reviewer_eligibility_record'].map(k => [`${k}_sha256`, h]));
  const envelope = signed({ schema: 6, deployment_id: 'TEST-ONLY', decision_id: 'review-1', supersedes: null,
    subject: 'BASELINE_PRESERVATION', ...bindings, scope_slot: 'planning', parent_proofs: [],
    decision_epoch: 1, witness_sequence: 4, signer_key_epoch: 2,
    issued_utc: '2026-12-08T10:00:00.000Z', expires_utc: '2026-12-08T11:00:00.000Z',
    issuer_id: 'synthetic-reviewer', issuer_role: 'reviewer', author_id: 'synthetic-author',
    outcome: 'PASS', nonce: 'synthetic-nonce', signature_algorithm: 'Ed25519' }, reviewer, domain);
  const context = { domain, now: '2026-12-08T10:30:00.000Z',
    expected: { ...bindings, deployment_id: 'TEST-ONLY', subject: 'BASELINE_PRESERVATION', scope_slot: 'planning', issuer_role: 'reviewer', author_id: 'synthetic-author', outcome: 'PASS', decision_epoch: 1, witness_sequence: 4, supersedes: null },
    parents: {}, registry: [{ issuer_id: 'synthetic-reviewer', role: 'reviewer', key_epoch: 2,
      public_key: publicKey(reviewer), revoked: false, eligibility_sha256: h,
      subjects: ['BASELINE_PRESERVATION'], valid_from: '2026-12-08T09:00:00.000Z', expires: '2026-12-08T12:00:00.000Z' }],
    consumed_nonces: [], decision_ids: [] };
  return { envelope, context };
}
const raw = value => Buffer.from(JSON.stringify(value));

test('strict JSON rejects duplicate escaped keys, invalid UTF8, unsafe numbers and surrogates', () => {
  for (const text of ['{"a":1,"\\u0061":2}', '{"x":{"a":1,"a":2}}', '9007199254740993', '1.5', '1e2', '"\\ud800"', '{} true']) {
    assert.throws(() => parseStrict(Buffer.from(text)), /invalid|duplicate|number|surrogate/);
  }
  assert.throws(() => parseStrict(Buffer.from([0xc0, 0xaf])));
  assert.throws(() => parseStrict(Buffer.alloc(1024 * 1024 + 1)), /size/);
  assert.throws(() => parseStrict(Buffer.from('['.repeat(66) + '0' + ']'.repeat(66))), /depth/);
  assert.equal(parseStrict(Buffer.from('{"__proto__":1}')).__proto__, 1);
});
test('canonical bytes recursively sort UTF16 keys including numeric-looking properties', () => {
  assert.equal(canonical(parseStrict(Buffer.from('{"2":0,"10":0,"z":{"b":2,"a":1},"a":[true,null]}'))).toString(), '{"10":0,"2":0,"a":[true,null],"z":{"a":1,"b":2}}');
  assert.equal(canonical({ '\ufb33': 1, '😀': 2, '€': 3 }).toString(), '{"€":3,"😀":2,"דּ":1}');
  assert.throws(() => canonical({ a: Infinity }), /number/);
});
test('valid synthetic decision checks cryptography but never grants execution authority', () => {
  const { envelope, context } = fixture();
  const result = checkDecision(raw(envelope), context);
  assert.equal(result.signature_valid, true);
  assert.equal(result.authorizes_execution, false);
  assert.equal(result.trust, 'CALLER_CONTEXT_NOT_AUTHENTICATED');
});
test('canonical API refuses sparse arrays instead of serializing invalid JSON', () => {
  assert.throws(() => canonical(new Array(2)), /invalid array/);
  assert.throws(() => canonical([undefined]), /invalid/);
  assert.equal(canonical([1, null, 2]).toString(), '[1,null,2]');
});
test('decision rejects signature tamper, alternate algorithm, unknown fields and C9 payloads', () => {
  for (const mutation of [e => e.nonce += 'x', e => e.signature_algorithm = 'RSA', e => e.extra = true, e => e.schema = 9]) {
    const { envelope, context } = fixture(); mutation(envelope);
    assert.throws(() => checkDecision(raw(envelope), context));
  }
});
test('decision rejects stale, revoked, replayed, wrong-role and self-review authority', () => {
  for (const mutation of [c => c.now = '2026-12-08T11:00:00.000Z', c => c.registry[0].revoked = true,
    c => c.registry[0].key_epoch = 3, c => c.registry[0].role = 'owner', c => c.registry[0].subjects = [],
    c => c.registry[0].eligibility_sha256 = 'b'.repeat(64), c => c.registry.push(c.registry[0]),
    c => c.consumed_nonces.push('synthetic-nonce'), c => c.decision_ids.push('review-1'),
    c => c.expected.witness_sequence = 5, c => c.domain = 'OTHER\0', c => delete c.expected.policy_sha256]) {
    const { envelope, context } = fixture(); mutation(context);
    assert.throws(() => checkDecision(raw(envelope), context));
  }
  const { envelope, context } = fixture(); envelope.author_id = envelope.issuer_id;
  context.expected.author_id = envelope.issuer_id;
  assert.throws(() => checkDecision(raw(signed(envelope, reviewer, domain)), context));
});
test('decision binds exact parent hashes and rejects duplicate parent subjects', () => {
  const { envelope, context } = fixture(); context.parents = { parent: h };
  assert.throws(() => checkDecision(raw(envelope), context));
  envelope.parent_proofs = [{ subject: 'parent', proof_sha256: h }];
  assert.equal(checkDecision(raw(signed(envelope, reviewer, domain)), context).signature_valid, true);
  envelope.parent_proofs.push(envelope.parent_proofs[0]);
  assert.throws(() => checkDecision(raw(signed(envelope, reviewer, domain)), context));
});
test('decision rejects malformed signature encoding, non-Ed25519 keys and invalid issuance dates', () => {
  for (const mutate of [e => e.signature_base64 = 'AA==', e => e.signature_base64 = '*'.repeat(88)]) {
    const { envelope, context } = fixture(); mutate(envelope);
    assert.throws(() => checkDecision(raw(envelope), context), /signature/);
  }
  for (const [issued, error] of [
    ['2026-12-08T10:31:00.000Z', /expired or future decision/],
    ['2026-02-30T10:00:00.000Z', /invalid UTC timestamp/]
  ]) {
    const { envelope, context } = fixture(); envelope.issued_utc = issued;
    assert.throws(() => checkDecision(raw(signed(envelope, reviewer, domain)), context), error);
  }
  const { envelope, context } = fixture();
  context.registry[0].public_key = publicKey(generateKeyPairSync('ec', { namedCurve: 'prime256v1' }));
  assert.throws(() => checkDecision(raw(envelope), context), /key algorithm/);
});
test('witness receipt binds full event and predecessor; rejects fork, gap, rollback and forged receipt', () => {
  const event = { schema: 1, deployment_id: 'TEST-ONLY', epoch: 1, sequence: 5, previous_sha256: h,
    event_id: 'event-5', kind: 'PREPARED', intent_sha256: h, policy_epoch: 1, stop_generation: 2 };
  const receipt = signed({ schema: 1, deployment_id: 'TEST-ONLY', epoch: 1, sequence: 5,
    previous_sha256: h, event_sha256: hash(canonical(event)), durable: true }, witness, 'DAKZO/TEST-ONLY/WITNESS\0');
  const context = { domain: 'DAKZO/TEST-ONLY/WITNESS\0', public_key: publicKey(witness),
    deployment_id: 'TEST-ONLY', epoch: 1, sequence: 4, event_sha256: h, policy_epoch: 1, stop_generation: 2 };
  assert.equal(checkWitness(raw(event), raw(receipt), context).authorizes_execution, false);
  for (const patch of [{ sequence: 3 }, { sequence: 6 }, { epoch: 2 }, { previous_sha256: 'b'.repeat(64) }, { stop_generation: 1 }]) {
    assert.throws(() => checkWitness(raw({ ...event, ...patch }), raw(receipt), context));
  }
  assert.throws(() => checkWitness(raw(event), raw({ ...receipt, durable: false }), context));
  assert.throws(() => checkWitness(raw(event), raw(receipt), { ...context, public_key: publicKey(reviewer) }));
});

test('canonical stops at the byte budget before visiting subsequent array elements', () => {
  const large = '\u0000'.repeat(180000); // Escapes expand to >1 MiB.
  const values = [large, null];
  let visited = false;
  Object.defineProperty(values, '1', { get() { visited = true; return null; } });
  assert.throws(() => canonical(values), /invalid size/);
  assert.equal(visited, false);
});
test('canonical stops at the byte budget before visiting subsequent object values', () => {
  const large = '€'.repeat(180000);
  const value = { a: large, b: large, get c() { throw Error('visited past budget'); } };
  assert.throws(() => canonical(value), /invalid size/);
});
test('canonical byte limit includes UTF8, escaping, keys and delimiters', () => {
  const limit = 1024 * 1024;
  const text = '€'.repeat((limit - 4) / 3) + 'aa';
  assert.equal(canonical(text).length, limit);
  assert.throws(() => canonical(text + 'a'), /invalid size/);
  const escaped = '\u0000'.repeat((limit - 4) / 6) + 'aa';
  assert.equal(canonical(escaped).length, limit);
  assert.throws(() => canonical(escaped + 'a'), /invalid size/);
  const object = { a: 'a'.repeat(limit - 8) };
  assert.equal(canonical(object).length, limit);
  assert.throws(() => canonical({ a: object.a + 'a' }), /invalid size/);
});
test('canonical encodes array elements directly instead of trusting an overridden map method', () => {
  const values = [1, 2];
  values.map = () => ['false'];
  assert.equal(canonical(values).toString(), '[1,2]');
});

test('decision digest binds the authenticated input even if caller mutates its buffer during verification', () => {
  const { envelope, context } = fixture();
  const bytes = raw(envelope);
  const expectedHash = hash(bytes);
  const position = bytes.indexOf('synthetic-nonce');
  assert.ok(position >= 0);
  const now = context.now;
  Object.defineProperty(context, 'now', { get() {
    bytes[position] = 'X'.charCodeAt(0);
    return now;
  } });
  const checked = checkDecision(bytes, context);
  assert.notEqual(hash(bytes), expectedHash);
  assert.equal(checked.signature_valid, true);
  assert.equal(checked.authorizes_execution, false);
  assert.equal(checked.envelope_sha256, expectedHash);
});

test('decision digest preserves exact noncanonical wire bytes, not a reserialized body', () => {
  const { envelope, context } = fixture();
  const bytes = Buffer.from(' \n' + JSON.stringify(envelope, null, 2) + '\r\n');
  assert.notEqual(hash(bytes), hash(raw(envelope)));
  const checked = checkDecision(bytes, context);
  assert.equal(checked.envelope_sha256, hash(bytes));
  assert.equal(checked.authorizes_execution, false);
});

test('decision snapshot preserves existing type and size limits before reading caller context', () => {
  const context = { get expected() { throw Error('context must not be read'); } };
  for (const bytes of [new Uint8Array(1), Buffer.alloc(1024 * 1024 + 1)]) {
    assert.throws(() => checkDecision(bytes, context), /invalid size/);
  }
});

test('authority byte limits use actual view size even when the reported length is false', () => {
  const bytes = Buffer.alloc(1024 * 1024 + 1, 0x20);
  bytes[0] = 0x30; // Valid JSON zero followed by whitespace.
  Object.defineProperty(bytes, 'length', { value: 1 });
  assert.throws(() => parseStrict(bytes), /invalid size/);
  assert.throws(() => checkDecision(bytes, {}), /invalid size/);
  assert.throws(() => checkWitness(bytes, raw({}), {}), /invalid size/);
});

test('decision snapshot cannot be substituted through a caller-owned valueOf method', () => {
  const { envelope, context } = fixture();
  const bytes = raw(envelope);
  const digest = hash(bytes);
  let visited = false;
  bytes.valueOf = () => { visited = true; return raw({}); };
  const checked = checkDecision(bytes, context);
  assert.equal(visited, false);
  assert.equal(checked.envelope_sha256, digest);
  assert.equal(checked.authorizes_execution, false);
});

test('strict parser respects the exact view without invoking caller-owned accessors', () => {
  const bytes = Buffer.from('xx{"x":1}yy').subarray(2, 9);
  for (const name of ['length', 'byteLength', 'byteOffset', 'buffer']) {
    Object.defineProperty(bytes, name, { get() { throw Error('caller accessor invoked'); } });
  }
  assert.equal(parseStrict(bytes).x, 1);
});
