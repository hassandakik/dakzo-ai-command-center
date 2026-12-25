import test from 'node:test';
import assert from 'node:assert/strict';
import { createHash, generateKeyPairSync, sign } from 'node:crypto';
import { canonical } from './authority.mjs';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

test('offline preflight CLI fails closed on malformed input without echoing private content', () => {
  const directory = mkdtempSync(join(tmpdir(), 'dakzo-authority-review-'));
  try {
    const path = join(directory, 'envelope.json'); writeFileSync(path, '{"private":"DO-NOT-PRINT"}');
    const cli = fileURLToPath(new URL('./preflight.mjs', import.meta.url));
    const result = spawnSync(process.execPath, [cli, 'decision', path, path], { encoding: 'utf8', timeout: 10000 });
    assert.ifError(result.error); assert.equal(result.status, 1); assert.equal(result.stdout, '');
    assert.equal(result.stderr, 'Offline preflight refused; no authority or execution granted.\n');
  } finally { rmSync(directory, { recursive: true }); }
});


// Exercise the actual CLI, bounded file reader and strict authority parser together.
// Keys and inputs are transient synthetic fixtures; no protected enrollment occurs.
const digest = bytes => createHash('sha256').update(bytes).digest('hex');
const h = 'a'.repeat(64);
const domain = 'DAKZO/TEST-ONLY/PREFLIGHT\0';
function fixture() {
  const pair = generateKeyPairSync('ed25519');
  const publicKey = pair.publicKey.export({ format: 'pem', type: 'spki' });
  const signed = body => ({ ...body, signature_base64: sign(null,
    Buffer.concat([Buffer.from(domain), canonical(body)]), pair.privateKey).toString('base64') });
  const bindings = Object.fromEntries(['candidate','source_tree','graph','artifact','definition','fixture','scope_binding','policy','authorization','observed_result','raw_evidence_manifest','reviewer_eligibility_record'].map(k => [`${k}_sha256`, h]));
  const expected = { ...bindings, deployment_id: 'TEST-ONLY', subject: 'BASELINE_PRESERVATION', scope_slot: 'planning',
    issuer_role: 'reviewer', author_id: 'synthetic-author', outcome: 'PASS', decision_epoch: 1, witness_sequence: 4, supersedes: null };
  const envelope = signed({ ...expected, schema: 6, decision_id: 'synthetic-review-1', parent_proofs: [], signer_key_epoch: 2,
    issued_utc: '2026-12-08T10:00:00.000Z', expires_utc: '2026-12-08T11:00:00.000Z', issuer_id: 'synthetic-reviewer',
    nonce: 'synthetic-nonce', signature_algorithm: 'Ed25519' });
  const context = { expected, domain, now: '2026-12-08T10:30:00.000Z', parents: {}, consumed_nonces: [], decision_ids: [],
    registry: [{ issuer_id: 'synthetic-reviewer', role: 'reviewer', key_epoch: 2, public_key: publicKey,
      revoked: false, eligibility_sha256: h, subjects: [expected.subject], valid_from: '2026-12-08T09:00:00.000Z', expires: '2026-12-08T12:00:00.000Z' }] };
  const event = { schema: 1, deployment_id: 'TEST-ONLY', epoch: 1, sequence: 5, previous_sha256: h,
    event_id: 'synthetic-event', kind: 'PREPARED', intent_sha256: h, policy_epoch: 1, stop_generation: 2 };
  const receipt = signed({ schema: 1, deployment_id: event.deployment_id, epoch: event.epoch, sequence: event.sequence,
    previous_sha256: h, event_sha256: digest(canonical(event)), durable: true });
  const witness = { domain, public_key: publicKey, deployment_id: event.deployment_id, epoch: 1, sequence: 4,
    event_sha256: h, policy_epoch: 1, stop_generation: 2 };
  return { envelope, context, event, receipt, witness };
}
const raw = value => Buffer.from(JSON.stringify(value));
function invoke(mode, inputs) {
  const directory = mkdtempSync(join(tmpdir(), 'dakzo-preflight-integration-'));
  try {
    const paths = inputs.map((bytes, i) => {
      const path = join(directory, `DO-NOT-PRINT-${i}.json`);
      writeFileSync(path, bytes);
      return path;
    });
    const cli = fileURLToPath(new URL('./preflight.mjs', import.meta.url));
    const result = spawnSync(process.execPath, [cli, mode, ...paths], { encoding: 'utf8', timeout: 10000 });
    assert.ifError(result.error);
    return result;
  } finally { rmSync(directory, { recursive: true }); }
}
function checked(result) {
  assert.equal(result.status, 0, result.stderr);
  assert.equal(result.stderr, '');
  const value = JSON.parse(result.stdout);
  assert.equal(value.purpose, 'OFFLINE_REVIEW_ONLY');
  assert.equal(value.authorizes_execution, false);
  assert.equal(value.trust, 'CALLER_CONTEXT_NOT_AUTHENTICATED');
  assert.equal(value.signature_valid, true);
  return value;
}
function refused(result) {
  assert.equal(result.status, 1);
  assert.equal(result.stdout, '');
  assert.equal(result.stderr, 'Offline preflight refused; no authority or execution granted.\n');
}

test('decision CLI verifies exact noncanonical wire bytes and grants no authority', () => {
  const { envelope, context } = fixture();
  const wire = Buffer.from(' \n' + JSON.stringify(envelope, null, 2) + '\r\n');
  assert.notEqual(digest(wire), digest(raw(envelope)));
  assert.equal(checked(invoke('decision', [wire, raw(context)])).envelope_sha256, digest(wire));
});

test('witness CLI verifies synthetic continuity and grants no authority', () => {
  const { event, receipt, witness } = fixture();
  assert.equal(checked(invoke('witness', [raw(event), raw(receipt), raw(witness)])).event_sha256, receipt.event_sha256);
});

test('decision CLI refuses a tampered signature binding and replay context', () => {
  const { envelope, context } = fixture();
  refused(invoke('decision', [raw({ ...envelope, nonce: 'DO-NOT-PRINT' }), raw(context)]));
  refused(invoke('decision', [raw(envelope), raw({ ...context, consumed_nonces: [envelope.nonce] })]));
});

test('witness CLI refuses mismatched predecessor and receipt', () => {
  const { event, receipt, witness } = fixture();
  refused(invoke('witness', [raw(event), raw(receipt), raw({ ...witness, event_sha256: 'b'.repeat(64) })]));
  refused(invoke('witness', [raw(event), raw({ ...receipt, durable: false }), raw(witness)]));
});

test('CLI refuses oversized, duplicate-key and invalid UTF8 files without leaking contents', () => {
  const { envelope, context } = fixture();
  const exact = raw(envelope);
  const limit = 1024 * 1024;
  const padded = Buffer.concat([exact, Buffer.alloc(limit - exact.length, 32)]);
  assert.equal(checked(invoke('decision', [padded, raw(context)])).envelope_sha256, digest(padded));
  refused(invoke('decision', [Buffer.concat([padded, Buffer.from(' ')]), raw(context)]));
  refused(invoke('decision', [exact, Buffer.from('{"DO-NOT-PRINT":1,"DO-NOT-PRINT":2}')]));
  refused(invoke('decision', [exact, Buffer.from([0xc0, 0xaf])]));
});
