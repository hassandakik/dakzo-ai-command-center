import test from 'node:test';
import assert from 'node:assert/strict';
import { DatabaseSync } from 'node:sqlite';
import { generateKeyPairSync, sign, verify } from 'node:crypto';
import { canonical } from '../g02/authority.mjs';
import { Ledger, verifyCheckpoint } from './ledger.mjs';

const zero = '0'.repeat(64), h = 'a'.repeat(64), now = 1800000000000;
const owner = generateKeyPairSync('ed25519'), reviewer = generateKeyPairSync('ed25519');
const writer = generateKeyPairSync('ed25519'), witness = generateKeyPairSync('ed25519');
const pem = pair => pair.publicKey.export({ type: 'spki', format: 'pem' });
const commandDomain = Buffer.from('DAKZO/BOOTSTRAP-CANDIDATE/COMMAND/v1\0');
const receiptDomain = Buffer.from('DAKZO/BOOTSTRAP-CANDIDATE/RECEIPT/v1\0');
function envelope(body, signers) {
  return Buffer.from(JSON.stringify({ body, signatures: signers.map(([id, pair]) => ({
    id, signature: sign(null, Buffer.concat([commandDomain, canonical(body)]), pair.privateKey).toString('base64')
  })) }));
}
function setup(t, overrides = {}) {
  const db = new DatabaseSync(':memory:'); t.after(() => db.close());
  const storage = {
    sql: { exec: (sql, ...args) => db.prepare(sql).all(...args) },
    transactionSync(fn) { db.exec('BEGIN IMMEDIATE'); try { const r = fn(); db.exec('COMMIT'); return r; } catch (e) { db.exec('ROLLBACK'); throw e; } },
    async sync() {},
  };
  const config = { deployment: 'synthetic-deployment', epoch: 1, key_epoch: 1,
    graph_sha256: h, policy_sha256: h, max_records: 10000,
    owner: { id: 'owner', key: pem(owner) }, reviewer: { id: 'reviewer', key: pem(reviewer) }, ...overrides };
  const ledger = new Ledger(storage, config, witness.privateKey);
  let seq = 0, head = zero, next = 0;
  function make(kind, payload, signers = [['owner', owner], ['reviewer', reviewer]], patch = {}) {
    const body = { version: 1, deployment: config.deployment, epoch: 1, request_id: 'request-' + ++next,
      nonce: 'nonce-' + next, issuer: signers[0][0], issued_ms: now, expires_ms: now + 60000,
      expected_seq: seq, expected_hash: head, kind, payload, ...patch };
    return envelope(body, signers);
  }
  async function submit(bytes) { const r = await ledger.append(bytes, now); seq = r.body.sequence; head = r.body.record_hash; return r; }
  const enroll = () => submit(make('ENROLL', { id: 'writer', public_key: pem(writer), role: 'writer',
    key_epoch: 1, expires_ms: now + 3600000, eligibility_sha256: h }));
  const event = (patch = {}) => make('EVENT', { event_kind: 'PREPARED', intent_sha256: h,
    evidence_sha256: h, approval_id: 'approval-' + next }, [['writer', writer]], patch);
  return { db, storage, config, ledger, make, submit, enroll, event,
    anchor: () => ({ deployment: config.deployment, epoch: 1, sequence: seq, record_hash: head }) };
}

test('dual-root enrollment and producer append yield verifiable non-authorizing receipts and complete records', async t => {
  const f = setup(t); await f.enroll(); const bytes = f.event(); const r = await f.submit(bytes);
  assert.equal(r.body.sequence, 2); assert.equal(r.body.authorizes_execution, false);
  assert.ok(verify(null, Buffer.concat([receiptDomain, canonical(r.body)]), witness.publicKey, Buffer.from(r.signature, 'base64')));
  const rows = f.ledger.records(0, 10);
  assert.equal(rows.length, 2); assert.equal(rows[1].envelope, bytes.toString());
  assert.equal(rows[1].record_hash, r.body.record_hash);
});
test('registry changes require distinct pinned owner and reviewer; invalid signatures cannot enroll', async t => {
  const f = setup(t); const p = { id: 'writer', public_key: pem(writer), role: 'writer', key_epoch: 1, expires_ms: now + 1000, eligibility_sha256: h };
  await assert.rejects(f.submit(f.make('ENROLL', p, [['owner', owner]])), /authority/);
  await assert.rejects(f.submit(f.make('ENROLL', p, [['owner', owner], ['reviewer', writer]])), /signature/);
  assert.equal(f.ledger.records(0, 10).length, 0);
});
test('unregistered, expired, revoked and over-scoped writers cannot append', async t => {
  const f = setup(t);
  await assert.rejects(f.submit(f.event()), /authority/); await f.enroll();
  await assert.rejects(f.submit(f.event({ expires_ms: now })), /validity/);
  await assert.rejects(f.submit(f.event({ deployment: 'different-project' })), /scope/);
  await f.submit(f.make('REVOKE', { id: 'writer', key_epoch: 1 }));
  await assert.rejects(f.submit(f.event()), /authority/);
  assert.equal(f.ledger.records(0, 10).length, 2);
});
test('idempotent exact retry returns the same receipt; changed request and replayed nonce are rejected', async t => {
  const f = setup(t); await f.enroll(); const request = f.event(); const first = await f.submit(request);
  assert.deepEqual(await f.ledger.append(request, now), first);
  const b = JSON.parse(request).body; b.payload.intent_sha256 = 'b'.repeat(64);
  await assert.rejects(f.ledger.append(envelope(b, [['writer', writer]]), now), /request conflict/);
  await assert.rejects(f.submit(f.event({ nonce: JSON.parse(request).body.nonce })), /nonce replay/);
  assert.equal(f.ledger.records(0, 10).length, 2);
});
test('compare-and-swap admits only one competing head and approval consumption cannot duplicate', async t => {
  const f = setup(t); await f.enroll(); const a = f.event(), b = f.event(); await f.submit(a);
  await assert.rejects(f.ledger.append(b, now), /head conflict/);
  const next = JSON.parse(f.event()).body; next.payload.approval_id = JSON.parse(a).body.payload.approval_id;
  await assert.rejects(f.submit(envelope(next, [['writer', writer]])), /approval replay/);
});
test('SQL failure rolls registry and ledger mutation back together', async t => {
  const f = setup(t);
  f.db.exec("CREATE TRIGGER injected_failure BEFORE INSERT ON entries BEGIN SELECT RAISE(ABORT, 'injected storage failure'); END");
  await assert.rejects(f.enroll(), /injected storage failure/);
  assert.equal(f.db.prepare('SELECT COUNT(*) AS n FROM registry').get().n, 0);
  assert.equal(f.ledger.records(0, 10).length, 0);
});
test('durability barrier failure returns no receipt and exact retry reconciles the existing record', async t => {
  const f = setup(t); await f.enroll(); const request = f.event();
  f.storage.sync = async () => { throw Error('durability uncertain'); };
  await assert.rejects(f.ledger.append(request, now), /durability uncertain/);
  assert.equal(f.ledger.records(0, 10).length, 2);
  f.storage.sync = async () => {}; const r = await f.ledger.append(request, now);
  assert.equal(r.body.sequence, 2); assert.equal(f.ledger.records(0, 10).length, 2);
});
test('external retained checkpoint detects database rollback and fresh challenge rejects stale signed replies', async t => {
  const f = setup(t); await f.enroll(); const old = f.anchor(); await f.submit(f.event()); const current = f.anchor();
  const proof = await f.ledger.checkpoint('challenge-current', current);
  assert.equal(verifyCheckpoint(proof, 'challenge-current', current, f.config, pem(witness)).sequence, 2);
  assert.throws(() => verifyCheckpoint(proof, 'different-challenge', current, f.config, pem(witness)), /checkpoint/);
  // Simulate a provider-side restore to the earlier committed database state.
  f.db.prepare('DELETE FROM entries WHERE sequence > ?').run(old.sequence);
  f.db.prepare('UPDATE state SET sequence=?, head=? WHERE singleton=1').run(old.sequence, old.record_hash);
  await assert.rejects(f.ledger.checkpoint('fresh', current), /rollback/);
  await assert.rejects(f.ledger.checkpoint('fresh', null), /anchor/);
});
test('checkpoint rejects same-height forks, signatures from another key and missing independent anchor', async t => {
  const f = setup(t); await f.enroll(); const anchor = f.anchor();
  await assert.rejects(f.ledger.checkpoint('fresh', { ...anchor, record_hash: h }), /rollback/);
  const proof = await f.ledger.checkpoint('fresh', anchor);
  assert.throws(() => verifyCheckpoint(proof, 'fresh', anchor, f.config, pem(writer)), /signature/);
  assert.throws(() => verifyCheckpoint(proof, 'fresh', null, f.config, pem(witness)), /anchor/);
});
test('record budget fails closed without deleting continuity or allowing namespace reset', async t => {
  const f = setup(t, { max_records: 1 }); await f.enroll();
  await assert.rejects(f.submit(f.event()), /record budget/);
  assert.throws(() => new Ledger(f.storage, { ...f.config, epoch: 2 }, witness.privateKey), /configuration/);
  assert.equal(f.ledger.records(0, 10).length, 1);
});
test('receipt-key replacement under the same epoch cannot silently reuse an existing database', t => {
  const f = setup(t);
  assert.throws(() => new Ledger(f.storage, f.config, writer.privateKey), /configuration/);
});
test('bounded strict request schema rejects extra content and invalid time windows before writes', async t => {
  const f = setup(t); await f.enroll();
  const body = JSON.parse(f.event()).body; body.payload.extra = 'untrusted source text';
  await assert.rejects(f.submit(envelope(body, [['writer', writer]])), /fields/);
  await assert.rejects(f.submit(f.event({ expires_ms: now + 300001 })), /validity/);
  await assert.rejects(f.submit(Buffer.alloc(16385)), /size/);
  await assert.rejects(f.submit(Buffer.from('{"body":{},"body":{}}')), /duplicate/);
  assert.equal(f.ledger.records(0, 10).length, 1);
});
test('ledger reconstruction preserves history, replay index, and revocations', async t => {
  const f = setup(t); await f.enroll(); const command = f.event(); const first = await f.submit(command);
  const reopened = new Ledger(f.storage, f.config, witness.privateKey);
  assert.deepEqual(await reopened.append(command, now), first);
  await f.submit(f.make('REVOKE', { id: 'writer', key_epoch: 1 }));
  await assert.rejects(reopened.append(f.event(), now), /authority/);
  assert.equal(reopened.records(0, 2).length, 2);
  assert.equal(reopened.records(2, 2).length, 1);
});

test('checkpoint rejects changed envelopes, missing tips, inconsistent heads and corrupted suffixes', async t => {
  for (const damage of [
    "UPDATE entries SET envelope='{}' WHERE sequence=1",
    'DELETE FROM entries WHERE sequence=2',
    "UPDATE state SET head='" + h + "' WHERE singleton=1",
    "UPDATE entries SET previous_hash='" + h + "' WHERE sequence=2",
  ]) {
    const f = setup(t); await f.enroll(); const floor = f.anchor(); await f.submit(f.event());
    f.db.exec(damage);
    await assert.rejects(f.ledger.checkpoint('fresh', floor), /integrity/);
  }
});

test('overlapping append and checkpoint do not return signatures while durability is pending', async t => {
  const f = setup(t); await f.enroll(); const floor = f.anchor(), barriers = [];
  f.storage.sync = () => new Promise(resolve => barriers.push(resolve));
  let appended = false, checkpointed = false;
  const append = f.ledger.append(f.event(), now).then(r => { appended = true; return r; });
  const checkpoint = f.ledger.checkpoint('fresh', floor).then(r => { checkpointed = true; return r; });
  await Promise.resolve();
  assert.equal(barriers.length, 2); assert.equal(appended, false); assert.equal(checkpointed, false);
  barriers[0](); await append;
  assert.equal(appended, true); assert.equal(checkpointed, false);
  barriers[1](); const proof = await checkpoint;
  assert.equal(verifyCheckpoint(proof, 'fresh', floor, f.config, pem(witness)).sequence, 2);
});
