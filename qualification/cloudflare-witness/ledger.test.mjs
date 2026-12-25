import test from 'node:test';
import assert from 'node:assert/strict';
import { DatabaseSync } from 'node:sqlite';
import { createHash, generateKeyPairSync, sign, verify } from 'node:crypto';
import { canonical } from '../g02/authority.mjs';
import { Ledger, verifyCheckpoint, initializeLedger } from './ledger.mjs';

const zero = '0'.repeat(64), h = 'a'.repeat(64), now = 1800000000000;
const owner = generateKeyPairSync('ed25519'), reviewer = generateKeyPairSync('ed25519');
const writer = generateKeyPairSync('ed25519'), witness = generateKeyPairSync('ed25519');
const pem = pair => pair.publicKey.export({ type: 'spki', format: 'pem' });
const commandDomain = Buffer.from('DAKZO/BOOTSTRAP-CANDIDATE/COMMAND/v1\0');
const receiptDomain = Buffer.from('DAKZO/BOOTSTRAP-CANDIDATE/RECEIPT/v1\0');
const lookupDomain = Buffer.from('DAKZO/BOOTSTRAP-CANDIDATE/LOOKUP/v1\0');
const readbackDomain = Buffer.from('DAKZO/BOOTSTRAP-CANDIDATE/READBACK/v1\0');
function lookup(f, requestId, time = now, pair = writer, issuer = 'writer', patch = {}) {
  const body = { version: 1, deployment: f.config.deployment, epoch: 1, issuer, issuer_key_epoch:1,
    challenge: 'fresh-read-challenge', request_id: requestId, issued_ms: time,
    expires_ms: time + 60000, anchor: f.anchor(), ...patch };
  return Buffer.from(JSON.stringify({ body, signature: sign(null,
    Buffer.concat([lookupDomain, canonical(body)]), pair.privateKey).toString('base64') }));
}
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
  const configHash = createHash('sha256').update(canonical({config,receipt_key:witness.publicKey.export({type:'spki',format:'der'}).toString('base64')})).digest('hex');
  const genesisBody = {version:1,config_hash:configHash,nonce:'synthetic-genesis-only',purpose:'OFFLINE_CANDIDATE_GENESIS'};
  const ceremony = {body:genesisBody,signatures:[['owner',owner],['reviewer',reviewer]].map(([id,pair]) => ({id,
    signature:sign(null,Buffer.concat([Buffer.from('DAKZO/BOOTSTRAP-CANDIDATE/GENESIS/v1\0'),canonical(genesisBody)]),pair.privateKey).toString('base64')}))};
  initializeLedger(storage, config, witness.privateKey, ceremony);
  const ledger = new Ledger(storage, config, witness.privateKey);
  let seq = 0, head = zero, next = 0;
  function make(kind, payload, signers = [['owner', owner], ['reviewer', reviewer]], patch = {}) {
    const body = { version: 1, deployment: config.deployment, epoch: 1, request_id: 'request-' + ++next,
      nonce: 'nonce-' + next, issuer: signers[0][0], issuer_key_epoch:1, issued_ms: now, expires_ms: now + 60000,
      expected_seq: seq, expected_hash: head, kind, payload, ...patch };
    return envelope(body, signers);
  }
  async function submit(bytes) { const r = await ledger.append(bytes, () => now); seq = r.body.sequence; head = r.body.record_hash; return r; }
  const enroll = () => submit(make('ENROLL', { id: 'writer', public_key: pem(writer), role: 'writer',
    key_epoch: 1, expires_ms: now + 3600000, eligibility_sha256: h }));
  const event = (patch = {}, intent = next===1 ? h : createHash('sha256').update(String(next)).digest('hex')) => make('EVENT', { event_kind: 'PREPARED', intent_sha256: intent,
    evidence_sha256: h, approval_id: 'approval-' + next }, [['writer', writer]], patch);
  return { db, storage, config, ledger, ceremony, make, submit, enroll, event,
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
  assert.deepEqual(await f.ledger.append(request, () => now), first);
  const b = JSON.parse(request).body; b.payload.intent_sha256 = 'b'.repeat(64);
  await assert.rejects(f.ledger.append(envelope(b, [['writer', writer]]), () => now), /request conflict/);
  await assert.rejects(f.submit(f.event({ nonce: JSON.parse(request).body.nonce })), /nonce replay/);
  assert.equal(f.ledger.records(0, 10).length, 2);
});
test('compare-and-swap admits only one competing head and approval consumption cannot duplicate', async t => {
  const f = setup(t); await f.enroll(); const a = f.event(), b = f.event(); await f.submit(a);
  await assert.rejects(f.ledger.append(b, () => now), /head conflict/);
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
  await assert.rejects(f.ledger.append(request, () => now), /durability uncertain/);
  assert.equal(f.ledger.records(0, 10).length, 2);
  f.storage.sync = async () => {}; const r = await f.ledger.append(request, () => now);
  assert.equal(r.body.sequence, 2); assert.equal(f.ledger.records(0, 10).length, 2);
});
test('external retained checkpoint detects database rollback and fresh challenge rejects stale signed replies', async t => {
  const f = setup(t); await f.enroll(); const old = f.anchor(); await f.submit(f.event()); const current = f.anchor();
  const proof = await f.ledger.checkpoint('challenge-current', current);
  assert.equal(verifyCheckpoint(proof, 'challenge-current', current, f.config, pem(witness)).sequence, 2);
  assert.throws(() => verifyCheckpoint(proof, 'different-challenge', current, f.config, pem(witness)), /checkpoint/);
  // Simulate a provider-side restore to the earlier committed database state.
  f.db.prepare('DELETE FROM entries WHERE sequence > ?').run(old.sequence);
  f.db.prepare('DELETE FROM consumptions WHERE sequence > ?').run(old.sequence);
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
function syntheticCheckpoint(pair, config, sequence, publicKey = pem(pair)) {
  const anchor = { deployment: config.deployment, epoch: config.epoch, sequence: 0, record_hash: zero };
  const receipt_key = pair.publicKey.export({ type: 'spki', format: 'der' }).toString('base64');
  const body = { version: 1, deployment: config.deployment, epoch: config.epoch,
    key_epoch: config.key_epoch, config_hash: createHash('sha256').update(canonical({ config, receipt_key })).digest('hex'),
    challenge: 'checkpoint-boundary', anchor_sequence: anchor.sequence, anchor_hash: anchor.record_hash,
    sequence, record_hash: sequence === 0 ? zero : h, authorizes_execution: false };
  const signature = sign(null, Buffer.concat([Buffer.from('DAKZO/BOOTSTRAP-CANDIDATE/CHECKPOINT/v1\0'),
    canonical(body)]), pair.privateKey).toString('base64');
  return () => verifyCheckpoint({ body, signature }, body.challenge, anchor, config, publicKey);
}
const checkpointBoundaryConfig = () => ({ deployment: 'synthetic-deployment', epoch: 1, key_epoch: 1,
  graph_sha256: h, policy_sha256: h, max_records: 2,
  owner: { id: 'owner', key: pem(owner) }, reviewer: { id: 'reviewer', key: pem(reviewer) } });
test('checkpoint verifier rejects an owner key as a witness signing key', () => {
  assert.throws(syntheticCheckpoint(owner, checkpointBoundaryConfig(), 1), /independent authority/);
});
test('checkpoint verifier rejects a reviewer key despite different PEM line endings', () => {
  assert.throws(syntheticCheckpoint(reviewer, checkpointBoundaryConfig(), 1, pem(reviewer).replace(/\n/g, '\r\n')), /independent authority/);
});
test('checkpoint verifier rejects a correctly signed checkpoint beyond the record budget', () => {
  assert.throws(syntheticCheckpoint(witness, checkpointBoundaryConfig(), 3), /checkpoint/);
});
test('checkpoint verifier accepts a distinct witness key at the record budget', () => {
  assert.equal(syntheticCheckpoint(witness, checkpointBoundaryConfig(), 2)().sequence, 2);
});
test('record budget fails closed without deleting continuity or allowing namespace reset', async t => {
  const f = setup(t, { max_records: 4 }); await f.enroll();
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
  assert.deepEqual(await reopened.append(command, () => now), first);
  await f.submit(f.make('REVOKE', { id: 'writer', key_epoch: 1 }));
  await assert.rejects(reopened.append(f.event(), () => now), /authority/);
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
  const append = f.ledger.append(f.event(), () => now).then(r => { appended = true; return r; });
  const checkpoint = f.ledger.checkpoint('fresh', floor).then(r => { checkpointed = true; return r; });
  await Promise.resolve();
  assert.equal(barriers.length, 2); assert.equal(appended, false); assert.equal(checkpointed, false);
  barriers[0](); await append;
  assert.equal(appended, true); assert.equal(checkpointed, false);
  barriers[1](); const proof = await checkpoint;
  assert.equal(verifyCheckpoint(proof, 'fresh', floor, f.config, pem(witness)).sequence, 2);
});

test('authenticated lookup reconciles an expired original request without appending or authorizing replay', async t => {
  const f = setup(t); await f.enroll(); const request = f.event(); const receipt = await f.submit(request);
  const query = lookup(f, JSON.parse(request).body.request_id, now + 61000);
  const proof = await f.ledger.reconcile(query, () => now + 61000);
  assert.equal(proof.body.status, 'RECORDED'); assert.equal(proof.body.authorizes_execution, false);
  assert.equal(proof.body.proves_external_outcome, false);
  assert.equal(proof.body.record.envelope, request.toString());
  assert.equal(proof.body.record.record_hash, receipt.body.record_hash);
  assert.ok(verify(null, Buffer.concat([readbackDomain, canonical(proof.body)]), witness.publicKey, Buffer.from(proof.signature, 'base64')));
  assert.equal(verifyCheckpoint(proof.body.checkpoint, 'fresh-read-challenge', f.anchor(), f.config, pem(witness)).sequence, 2);
  assert.equal(f.ledger.records(0, 10).length, 2);
});

test('lookup rejects revoked, wrong-key, stale and foreign-scope queries', async t => {
  const f = setup(t); await f.enroll(); const request = f.event(); await f.submit(request); const target = JSON.parse(request).body.request_id;
  await assert.rejects(f.ledger.reconcile(lookup(f, target, now, reviewer), () => now), /signature/);
  await assert.rejects(f.ledger.reconcile(lookup(f, target, now, writer, 'writer', {expires_ms: now}), () => now), /validity/);
  await assert.rejects(f.ledger.reconcile(lookup(f, target, now, writer, 'writer', {deployment:'other'}), () => now), /scope/);
  await f.submit(f.make('REVOKE', { id: 'writer', key_epoch: 1 }));
  await assert.rejects(f.ledger.reconcile(lookup(f, target), () => now), /authority/);
});

test('unknown lookup never certifies absence of an external effect', async t => {
  const f = setup(t); await f.enroll();
  const proof = await f.ledger.reconcile(lookup(f, 'unknown-event'), () => now);
  assert.equal(proof.body.status, 'NOT_FOUND_OR_NOT_VISIBLE'); assert.equal(proof.body.record, null);
  assert.equal(proof.body.proves_external_outcome, false); assert.equal(proof.body.authorizes_execution, false);
});

test('writer cannot read another producer record; enrolled reader can reconcile it', async t => {
  const f = setup(t); await f.enroll();
  const other = generateKeyPairSync('ed25519');
  await f.submit(f.make('ENROLL', {id:'other',public_key:pem(other),role:'writer',key_epoch:1,expires_ms:now+3600000,eligibility_sha256:h}));
  const request = f.make('EVENT', {event_kind:'STOP',intent_sha256:h,evidence_sha256:h,approval_id:null}, [['other', other]]);
  await f.submit(request); const target = JSON.parse(request).body.request_id;
  const hidden = await f.ledger.reconcile(lookup(f, target), () => now);
  assert.equal(hidden.body.status, 'NOT_FOUND_OR_NOT_VISIBLE'); assert.equal(hidden.body.record, null);
  // A genuinely distinct synthetic key is necessary: root keys cannot be enrolled.
  const reader = generateKeyPairSync('ed25519');
  await f.submit(f.make('ENROLL', {id:'reader',public_key:pem(reader),role:'reader',key_epoch:1,expires_ms:now+3600000,eligibility_sha256:h}));
  const proof = await f.ledger.reconcile(lookup(f, target, now, reader, 'reader'), () => now);
  assert.equal(proof.body.status, 'RECORDED'); assert.equal(proof.body.record.envelope, request.toString());
});

test('lookup withholds response on uncertain durability and rejects historical corruption', async t => {
  const f = setup(t); await f.enroll(); const request = f.event(); await f.submit(request); const target = JSON.parse(request).body.request_id;
  f.storage.sync = async () => { throw Error('uncertain durability'); };
  await assert.rejects(f.ledger.reconcile(lookup(f, target), () => now), /uncertain durability/);
  f.storage.sync = async () => {};
  await f.submit(f.event()); // Target is earlier than the independently retained floor.
  f.db.prepare("UPDATE entries SET envelope='{}' WHERE request_id=?").run(target);
  await assert.rejects(f.ledger.reconcile(lookup(f, target), () => now), /integrity/);
});

test('lookup rejects an unanchored query and never releases a readback after revocation during sync', async t => {
  const f = setup(t); await f.enroll();
  await assert.rejects(f.ledger.reconcile(lookup(f, 'unknown', now, writer, 'writer', {anchor:null}), () => now), /anchor/);
  let release; f.storage.sync = () => new Promise(resolve => { release = resolve; });
  const pending = f.ledger.reconcile(lookup(f, 'unknown'), () => now);
  f.storage.sync = async () => {};
  await f.submit(f.make('REVOKE', {id:'writer',key_epoch:1}));
  release(); await assert.rejects(pending, /authority/);
});

test('lookup rejects a self-consistent rewritten historical record disconnected from retained anchor', async t => {
  const f = setup(t); await f.enroll(); const original = f.event(); await f.submit(original);
  await f.submit(f.event()); // Independently retained floor is now sequence 3.
  const changed = JSON.parse(original); changed.body.payload.intent_sha256 = 'b'.repeat(64);
  const envelope = JSON.stringify(changed), row = f.ledger.records(1, 1)[0];
  const hash = bytes => createHash('sha256').update(bytes).digest('hex');
  f.db.prepare('UPDATE entries SET envelope=?,request_hash=?,record_hash=? WHERE sequence=2').run(
    envelope, hash(envelope), hash(canonical({sequence:2,previous_hash:row.previous_hash,envelope})));
  await assert.rejects(f.ledger.reconcile(lookup(f, changed.body.request_id), () => now), /integrity|signature/);
});

test('lookup detects a broken intermediate link between target and retained floor', async t => {
  const f = setup(t); await f.enroll(); const original = f.event(); await f.submit(original);
  await f.submit(f.event()); await f.submit(f.event());
  f.db.prepare('UPDATE entries SET previous_hash=? WHERE sequence=3').run(h);
  await assert.rejects(f.ledger.reconcile(lookup(f, JSON.parse(original).body.request_id), () => now), /integrity/);
});

test('lookup rejects expiry and same-key epoch rotation while the durability barrier is pending', async t => {
  for (const mutation of ['expiry','epoch']) {
    const f = setup(t); await f.enroll(); let currentTime = now, release;
    f.storage.sync = () => new Promise(resolve => { release = resolve; });
    const pending = f.ledger.reconcile(lookup(f, 'unknown'), () => currentTime);
    f.storage.sync = async () => {};
    if (mutation === 'expiry') currentTime = now + 60000;
    else await f.submit(f.make('ENROLL', {id:'writer',public_key:pem(writer),role:'writer',key_epoch:2,expires_ms:now+3600000,eligibility_sha256:h}));
    release(); await assert.rejects(pending, mutation === 'expiry' ? /validity/ : /authority/);
  }
});

test('lookup strict size/schema and signature-domain checks reject malformed or substituted requests', async t => {
  const f = setup(t); await f.enroll();
  await assert.rejects(f.ledger.reconcile(Buffer.alloc(4097), () => now), /size/);
  await assert.rejects(f.ledger.reconcile(Buffer.from('{"body":{},"body":{}}'), () => now), /duplicate/);
  const query = JSON.parse(lookup(f, 'unknown'));
  query.signature = sign(null, Buffer.concat([commandDomain, canonical(query.body)]), writer.privateKey).toString('base64');
  await assert.rejects(f.ledger.reconcile(Buffer.from(JSON.stringify(query)), () => now), /signature/);
});

test('receipt signing keys cannot overlap either root even with alternate PEM newlines', t => {
  const f = setup(t);
  for (const root of ['owner', 'reviewer']) {
    const config = {...f.config, [root]: {...f.config[root], key:pem(witness).replaceAll('\n','\r\n')}};
    assert.throws(() => new Ledger(f.storage, config, witness.privateKey), /independent authority/);
  }
});

test('receipt signing key cannot be enrolled as a producer', async t => {
  const f = setup(t);
  await assert.rejects(f.submit(f.make('ENROLL', {id:'receipt-alias', public_key:pem(witness),
    role:'writer',key_epoch:1,expires_ms:now+3600000,eligibility_sha256:h})), /independent authority/);
  assert.equal(f.ledger.records(0,10).length,0);
});

test('derived registry corruption fails before new admission even with an intact chain', async t => {
  const f=setup(t); await f.enroll();
  f.db.prepare('UPDATE registry SET expires_ms=? WHERE id=?').run(now+7200000,'writer');
  await assert.rejects(f.submit(f.event()), /derived state/);
  assert.equal(f.ledger.records(0,10).length,1);
});

test('deleted consumption cannot authorize consuming an approval again', async t => {
  const f=setup(t);await f.enroll();const original=f.event();await f.submit(original);
  f.db.exec('DELETE FROM consumptions');
  const b=JSON.parse(f.event()).body;b.payload.approval_id=JSON.parse(original).body.payload.approval_id;
  await assert.rejects(f.submit(envelope(b,[['writer',writer]])), /derived state/);
});

test('missing state is never silently recreated over existing history', async t => {
  const f=setup(t);await f.enroll();f.db.exec('DELETE FROM state');
  assert.throws(() => new Ledger(f.storage,f.config,witness.privateKey), /genesis|state|recovery/);
  assert.equal(f.db.prepare('SELECT count(*) AS n FROM state').get().n,0);
});

test('checkpoint verification never materializes an unbounded envelope suffix', async t => {
  const f=setup(t);await f.enroll();for(let i=0;i<20;i++)await f.submit(f.event());
  const original=f.storage.sql.exec;
  f.storage.sql.exec=(sql,...args)=>{
    const result=original(sql,...args);
    if(sql.startsWith('SELECT') && sql.includes('entries') && result.some(r=>Object.hasOwn(r,'envelope')))
      assert.ok(result.length<=16,'verification page exceeded 16 envelopes');
    return result;
  };
  await f.ledger.checkpoint('bounded-read',f.anchor());
  await f.ledger.checkpoint('bounded-genesis-read',{...f.anchor(),sequence:0,record_hash:zero});
});

test('append withholds receipts after expiry, revocation or same-key rotation during sync', async t => {
  for (const mutation of ['expiry','revocation','rotation']) {
    const f = setup(t); await f.enroll(); let current = now, release;
    f.storage.sync = () => new Promise(resolve => { release = resolve; });
    const pending = f.ledger.append(f.event(), () => current);
    f.storage.sync = async () => {};
    const head = f.ledger.records(1, 1)[0], patch = {expected_seq:head.sequence,expected_hash:head.record_hash};
    if (mutation === 'expiry') current += 60000;
    else if (mutation === 'revocation') await f.submit(f.make('REVOKE', {id:'writer',key_epoch:1}, undefined, patch));
    else await f.submit(f.make('ENROLL', {id:'writer',public_key:pem(writer),role:'writer',key_epoch:2,expires_ms:now+3600000,eligibility_sha256:h}, undefined, patch));
    release(); await assert.rejects(pending, mutation === 'expiry' ? /validity/ : /authority/);
    assert.equal(f.ledger.records(1, 1).length, 1); // Historical evidence, never an execution grant.
  }
});

test('same-key rotation rejects earlier epoch append and lookup signatures', async t => {
  const f = setup(t); await f.enroll(); const staleQuery = lookup(f, 'unknown');
  await f.submit(f.make('ENROLL', {id:'writer',public_key:pem(writer),role:'writer',key_epoch:2,expires_ms:now+3600000,eligibility_sha256:h}));
  await assert.rejects(f.submit(f.event()), /authority/);
  await assert.rejects(f.ledger.reconcile(staleQuery, () => now), /authority/);
  await f.submit(f.event({issuer_key_epoch:2}));
  assert.equal((await f.ledger.reconcile(lookup(f, 'unknown', now, writer, 'writer', {issuer_key_epoch:2}), () => now)).body.status, 'NOT_FOUND_OR_NOT_VISIBLE');
});

test('genesis is explicit, dual-signed, preserved and cannot reset existing storage', t => {
  const f = setup(t);
  assert.throws(() => initializeLedger(f.storage, f.config, witness.privateKey, f.ceremony), /new empty storage/);
  const bad = structuredClone(f.ceremony); bad.body.nonce = 'replaced';
  assert.throws(() => initializeLedger(f.storage, f.config, witness.privateKey, bad), /signature/);
  f.db.prepare('UPDATE genesis SET envelope=?').run(JSON.stringify(bad));
  assert.throws(() => new Ledger(f.storage, f.config, witness.privateKey), /signature/);
  assert.equal(f.db.prepare('SELECT COUNT(*) AS n FROM state').get().n, 1);
});

test('append requires a live clock and rejects expired exact replay', async t => {
  const f = setup(t); await f.enroll(); const request = f.event(); await f.submit(request);
  await assert.rejects(f.ledger.append(request, now), /trusted clock/);
  await assert.rejects(f.ledger.append(request, () => now + 60000), /validity/);
});

test('oversized retained history fails before envelope pages are materialized', async t => {
  const f = setup(t), insert = f.db.prepare('INSERT INTO entries VALUES (?, ?, ?, ?, ?, ?, ?, ?)');
  for (let i = 1; i <= 513; i++) insert.run(i, 'r'+i, 'writer', 'n'+i, h, h, h, 'x'.repeat(16384));
  f.db.prepare('UPDATE state SET sequence=513,head=?').run(h);
  const exec = f.storage.sql.exec;
  f.storage.sql.exec = (sql, ...args) => {
    assert.doesNotMatch(sql, /^SELECT\s+(?:\*|[^()]*\benvelope\b[^()]*)\s+FROM\s+entries\b/i, 'materialized oversized history');
    return exec(sql, ...args);
  };
  await assert.rejects(f.ledger.checkpoint('budget', {...f.anchor(),sequence:0,record_hash:zero}), /verification byte budget/);
});

test('new admission reserves verification bytes before committing a record', async t => {
  const f = setup(t); await f.enroll(); const exec = f.storage.sql.exec;
  f.storage.sql.exec = (sql, ...args) => {
    const rows = Array.from(exec(sql, ...args));
    if (/SUM\(length\(CAST\(envelope AS BLOB\)\)\)/i.test(sql)) rows[0].bytes = 8 * 1024 * 1024;
    return rows;
  };
  await assert.rejects(f.submit(f.event()), /verification byte budget/);
  assert.equal(f.ledger.records(0, 10).length, 1);
});

test('lookup uses current time after integrity work at the release boundary', async t => {
  const f = setup(t); await f.enroll(); let time = now, calls = 0;
  const integrity = f.ledger.integrity.bind(f.ledger);
  f.ledger.integrity = () => { const result = integrity(); if (++calls === 4) time = now + 60000; return result; };
  await assert.rejects(f.ledger.reconcile(lookup(f, 'unknown'), () => time), /validity/);
});

test('corrupt non-envelope text is rejected before row materialization', async t => {
  for (const [table, column, damage] of [
    ['entries','request_id',"UPDATE entries SET request_id=? WHERE sequence=1"],
    ['registry','role',"UPDATE registry SET role=? WHERE id='writer'"],
    ['consumptions','approval_id','UPDATE consumptions SET approval_id=?'],
    ['state','head','UPDATE state SET head=?'],
  ]) {
    const f = setup(t); await f.enroll(); await f.submit(f.event());
    f.db.prepare(damage).run('x'.repeat(1024*1024));
    const exec = f.storage.sql.exec;
    f.storage.sql.exec = (sql, ...args) => {
      const rows = Array.from(exec(sql, ...args));
      for (const row of rows) assert.ok(typeof row[column] !== 'string' || row[column].length <= 16384, 'materialized oversized '+table+'.'+column);
      return rows;
    };
    await assert.rejects(f.ledger.checkpoint('bounded-fields', f.anchor()), /integrity|derived state/);
  }
});

test('checkpoint withholds a proof if its captured history is rolled back during sync', async t => {
  const f = setup(t); await f.enroll(); const old = f.anchor(); await f.submit(f.event());
  let release; f.storage.sync = () => new Promise(resolve => { release = resolve; });
  const pending = f.ledger.checkpoint('pending-rollback', old);
  f.db.prepare('DELETE FROM entries WHERE sequence>?').run(old.sequence);
  f.db.prepare('DELETE FROM consumptions WHERE sequence>?').run(old.sequence);
  f.db.prepare('UPDATE state SET sequence=?,head=?').run(old.sequence, old.record_hash);
  release(); await assert.rejects(pending, /rollback/);
});

test('enrollment target must be unexpired at fresh commit time', async t => {
  const f = setup(t);
  const request = f.make('ENROLL', {id:'writer',public_key:pem(writer),role:'writer',
    key_epoch:1,expires_ms:now+1000,eligibility_sha256:h});
  let reads = 0;
  await assert.rejects(f.ledger.append(request, () => ++reads === 1 ? now : now+1000), /enrollment/);
  assert.equal(f.ledger.records(0, 10).length, 0);
  assert.equal(f.ledger.registry('writer'), undefined);
});

test('enrollment receipt is withheld when target expires during sync; history remains intact', async t => {
  const f = setup(t);
  const request = f.make('ENROLL', {id:'writer',public_key:pem(writer),role:'writer',
    key_epoch:1,expires_ms:now+1000,eligibility_sha256:h});
  let current = now, release;
  f.storage.sync = () => new Promise(resolve => { release = resolve; });
  const pending = f.ledger.append(request, () => current);
  current = now+1000; release();
  await assert.rejects(pending, /enrollment/);
  f.storage.sync = async () => {};
  await assert.rejects(f.ledger.append(request, () => current), /enrollment/);
  assert.equal(f.ledger.records(0, 10).length, 1);
  assert.equal(f.ledger.integrity().sequence, 1);
});

test('enrollment receipt is withheld on target rotation or revocation during sync', async t => {
  for (const change of ['rotation','revocation']) {
    const f = setup(t);
    const request = f.make('ENROLL', {id:'writer',public_key:pem(writer),role:'writer',
      key_epoch:1,expires_ms:now+3600000,eligibility_sha256:h});
    let release;
    f.storage.sync = () => new Promise(resolve => { release = resolve; });
    const pending = f.ledger.append(request, () => now);
    f.storage.sync = async () => {};
    const head = f.ledger.records(0, 1)[0], patch = {expected_seq:head.sequence,expected_hash:head.record_hash};
    if (change === 'revocation') await f.ledger.append(f.make('REVOKE', {id:'writer',key_epoch:1}, undefined, patch), () => now);
    else await f.ledger.append(f.make('ENROLL', {id:'writer',public_key:pem(writer),role:'writer',
      key_epoch:2,expires_ms:now+3600000,eligibility_sha256:h}, undefined, patch), () => now);
    release(); await assert.rejects(pending, /enrollment/);
    await assert.rejects(f.ledger.append(request, () => now), /enrollment/);
    assert.equal(f.ledger.integrity().sequence, 2);
  }
});

test('delayed unexpired enrollment and exact current retry return the same non-authorizing receipt', async t => {
  const f = setup(t);
  const request = f.make('ENROLL', {id:'writer',public_key:pem(writer),role:'writer',
    key_epoch:1,expires_ms:now+1000,eligibility_sha256:h});
  const receipt = await f.ledger.append(request, () => now+999);
  assert.equal(receipt.body.authorizes_execution, false);
  assert.deepEqual(await f.ledger.append(request, () => now+999), receipt);
  assert.equal(f.ledger.records(0, 10).length, 1);
  assert.equal(f.ledger.integrity().sequence, 1);
});

test('lookup withholds a readback if the signed checkpoint is rolled back before outer signing', async t => {
  const f = setup(t); await f.enroll(); const floor = f.anchor();
  const original = f.event(); await f.submit(original);
  let release; f.storage.sync = () => new Promise(resolve => { release = resolve; });
  const pending = f.ledger.reconcile(lookup(f, JSON.parse(original).body.request_id, now, writer, 'writer', {anchor:floor}), () => now);
  release(); await Promise.resolve(); // Inner checkpoint has signed; outer reconciliation has not resumed.
  f.storage.transactionSync(() => {
    f.db.prepare('DELETE FROM entries WHERE sequence>?').run(floor.sequence);
    f.db.prepare('DELETE FROM consumptions WHERE sequence>?').run(floor.sequence);
    f.db.prepare('UPDATE state SET sequence=?,head=?').run(floor.sequence, floor.record_hash);
  });
  assert.equal(f.ledger.integrity().sequence, floor.sequence);
  await assert.rejects(pending, /rollback or fork/);
});

test('lookup withholds a readback if a valid same-height fork replaces the signed checkpoint before outer signing', async t => {
  const f = setup(t); await f.enroll(); const floor = f.anchor();
  const original = f.event(); await f.submit(original); const captured = f.anchor();
  const fork = f.event({expected_seq:floor.sequence,expected_hash:floor.record_hash});
  let release; f.storage.sync = () => new Promise(resolve => { release = resolve; });
  const pending = f.ledger.reconcile(lookup(f, JSON.parse(original).body.request_id, now, writer, 'writer', {anchor:floor}), () => now);
  release(); await Promise.resolve();
  f.storage.transactionSync(() => {
    f.db.prepare('DELETE FROM entries WHERE sequence>?').run(floor.sequence);
    f.db.prepare('DELETE FROM consumptions WHERE sequence>?').run(floor.sequence);
    f.db.prepare('UPDATE state SET sequence=?,head=?').run(floor.sequence, floor.record_hash);
  });
  f.storage.sync = async () => {};
  const append = f.ledger.append(fork, () => now); // Commits synchronously before waiting on durability.
  const current = f.ledger.integrity();
  assert.equal(current.sequence, captured.sequence); assert.notEqual(current.head, captured.record_hash);
  try { await assert.rejects(pending, /rollback or fork/); } finally { await append; }
});

test('lookup permits a legitimate extension of the signed checkpoint before outer signing', async t => {
  const f = setup(t); await f.enroll(); const original = f.event(); await f.submit(original);
  const captured = f.anchor(), extension = f.event();
  let release; f.storage.sync = () => new Promise(resolve => { release = resolve; });
  const pending = f.ledger.reconcile(lookup(f, JSON.parse(original).body.request_id), () => now);
  release(); await Promise.resolve();
  f.storage.sync = async () => {};
  const append = f.ledger.append(extension, () => now);
  try {
    const proof = await pending;
    assert.equal(proof.body.status, 'RECORDED');
    assert.equal(proof.body.checkpoint.body.record_hash, captured.record_hash);
    assert.equal(proof.body.authorizes_execution, false);
    assert.equal(f.ledger.integrity().sequence, captured.sequence+1);
  } finally { await append; }
});

test('replay enrollment avoids iterating all previous registry keys', async t => {
  const f = setup(t);
  for (let i = 0; i < 8; i++) {
    await f.submit(f.make('ENROLL', {id:'reader-'+i,public_key:pem(generateKeyPairSync('ed25519')),
      role:'reader',key_epoch:1,expires_ms:now+3600000,eligibility_sha256:h}));
  }
  const mutate = f.ledger.mutate.bind(f.ledger);
  let replayed = 0;
  f.ledger.mutate = (body, time, sequence, derived) => {
    if (derived && body.kind === 'ENROLL') {
      replayed++;
      derived.registry.values = () => { throw Error('unbounded repeated registry scan'); };
    }
    return mutate(body, time, sequence, derived);
  };
  assert.equal(f.ledger.integrity().sequence, 8);
  assert.equal(replayed, 8);
});

test('replay key ownership survives same-key rotation, revocation and replacement', async t => {
  const f = setup(t); await f.enroll();
  const payload = (id, pair, epoch, alternate = false) => ({id,public_key:alternate ? pem(pair).replaceAll('\n','\r\n') : pem(pair),
    role:'writer',key_epoch:epoch,expires_ms:now+3600000,eligibility_sha256:h});
  await f.submit(f.make('ENROLL', payload('writer', writer, 2, true)));
  await f.submit(f.make('REVOKE', {id:'writer',key_epoch:2}));
  await assert.rejects(f.submit(f.make('ENROLL', payload('other', writer, 1))), /duplicate authority key/);
  const replacement = generateKeyPairSync('ed25519');
  await f.submit(f.make('ENROLL', payload('writer', replacement, 3)));
  await assert.rejects(f.submit(f.make('ENROLL', payload('other', replacement, 1, true))), /duplicate authority key/);
  // Retain the existing rule: a different-key rotation replaces the old registry row.
  await f.submit(f.make('ENROLL', payload('other', writer, 1)));
  const reopened = new Ledger(f.storage, f.config, witness.privateKey);
  assert.equal(reopened.integrity().sequence, 5);
  assert.equal(reopened.registry('writer').key_epoch, 3);
  assert.equal(reopened.registry('other').public_key, pem(writer));
});

test('replay rejects a signed duplicate normalized key in a tampered retained history', async t => {
  const f = setup(t); await f.enroll();
  const p = {id:'alias',public_key:pem(writer).replaceAll('\n','\r\n'),role:'reader',
    key_epoch:1,expires_ms:now+3600000,eligibility_sha256:h};
  const bytes = f.make('ENROLL', p), b = JSON.parse(bytes).body;
  const floor = f.anchor(), sequence = floor.sequence+1, envelope = bytes.toString('utf8');
  const recordHash = createHash('sha256').update(canonical({sequence,previous_hash:floor.record_hash,envelope})).digest('hex');
  // Inject synthetic, correctly signed but inadmissible history and matching derived rows.
  f.db.prepare('INSERT INTO entries VALUES (?, ?, ?, ?, ?, ?, ?, ?)').run(sequence,b.request_id,b.issuer,b.nonce,
    createHash('sha256').update(bytes).digest('hex'),floor.record_hash,recordHash,envelope);
  f.db.prepare('INSERT INTO registry VALUES (?, ?, ?, ?, ?, ?, 0)').run(p.id,p.public_key,p.role,p.key_epoch,p.expires_ms,p.eligibility_sha256);
  f.db.prepare('UPDATE state SET sequence=?,head=? WHERE singleton=1').run(sequence,recordHash);
  assert.throws(() => f.ledger.integrity(), /duplicate authority key/);
});

test('append snapshots signed request bytes before the clock can reenter', async t => {
  const f = setup(t); await f.enroll();
  const request = f.event(), original = Buffer.from(request);
  let calls = 0;
  const receipt = await f.ledger.append(request, () => {
    if (++calls === 2) request[request.indexOf(h)] = 98;
    return now;
  });
  assert.notDeepEqual(request, original);
  assert.equal(receipt.body.request_hash, createHash('sha256').update(original).digest('hex'));
  assert.equal(f.ledger.records(1, 1)[0].envelope, original.toString('utf8'));
  assert.equal(f.ledger.integrity().sequence, 2);
});

test('append snapshots signed request bytes through the durability barrier', async t => {
  const f = setup(t); await f.enroll();
  const request = f.event(), original = Buffer.from(request);
  let release; f.storage.sync = () => new Promise(resolve => { release = resolve; });
  const pending = f.ledger.append(request, () => now);
  request.fill(0); release();
  const receipt = await pending;
  assert.equal(receipt.body.request_hash, createHash('sha256').update(original).digest('hex'));
  assert.equal(f.ledger.records(1, 1)[0].envelope, original.toString('utf8'));
  assert.equal(f.ledger.integrity().sequence, 2);
});

test('lookup signs the original authenticated request hash through the durability barrier', async t => {
  const f = setup(t); await f.enroll();
  const request = lookup(f, 'unknown'), original = Buffer.from(request);
  let release; f.storage.sync = () => new Promise(resolve => { release = resolve; });
  const pending = f.ledger.reconcile(request, () => now);
  request.fill(0); release();
  const proof = await pending;
  assert.equal(proof.body.request_hash, createHash('sha256').update(original).digest('hex'));
  assert.equal(proof.body.status, 'NOT_FOUND_OR_NOT_VISIBLE');
  assert.ok(verify(null, Buffer.concat([readbackDomain, canonical(proof.body)]),
    witness.publicKey, Buffer.from(proof.signature, 'base64')));
});

test('checkpoint refuses an extra state row rather than signing only the expected singleton', async t => {
  const f = setup(t); await f.enroll();
  // Synthetic in-memory corruption fixture: simulate a broken singleton invariant.
  f.db.exec('PRAGMA ignore_check_constraints=ON');
  f.db.prepare('INSERT INTO state VALUES (2, ?, 0, ?)').run(h, zero);
  f.db.exec('PRAGMA ignore_check_constraints=OFF');
  await assert.rejects(f.ledger.checkpoint('extra-state', f.anchor()), /state integrity/);
});

test('checkpoint refuses a genesis envelope stored as a BLOB even if signed bytes match', async t => {
  const f = setup(t);
  f.db.exec('UPDATE genesis SET envelope=CAST(envelope AS BLOB)');
  await assert.rejects(f.ledger.checkpoint('blob-genesis', f.anchor()), /genesis integrity/);
});

test('corrupt genesis singleton cardinality is rejected without materializing surplus rows', async t => {
  const f = setup(t);
  f.db.exec('PRAGMA ignore_check_constraints=ON');
  f.db.exec('INSERT INTO genesis SELECT 2, envelope FROM genesis WHERE singleton=1');
  f.db.exec('INSERT INTO genesis SELECT 3, envelope FROM genesis WHERE singleton=1');
  f.db.exec('PRAGMA ignore_check_constraints=OFF');
  const exec = f.storage.sql.exec;
  f.storage.sql.exec = (sql, ...args) => {
    const rows = exec(sql, ...args);
    if (/SELECT .*FROM genesis/i.test(sql)) assert.ok(rows.length <= 2, 'materialized surplus genesis rows');
    return rows;
  };
  await assert.rejects(f.ledger.checkpoint('surplus-genesis', f.anchor()), /genesis integrity/);
});

test('initialization persists the authenticated genesis snapshot despite caller mutation at transaction entry', t => {
  const f = setup(t);
  const db = new DatabaseSync(':memory:'); t.after(() => db.close());
  const ceremony = structuredClone(f.ceremony);
  const storage = {
    sql: {exec: (sql, ...args) => db.prepare(sql).all(...args)},
    transactionSync(fn) {
      ceremony.body.nonce = 'mutated-after-verification';
      db.exec('BEGIN IMMEDIATE');
      try { const result = fn(); db.exec('COMMIT'); return result; }
      catch (e) { db.exec('ROLLBACK'); throw e; }
    },
    async sync() {},
  };
  initializeLedger(storage, f.config, witness.privateKey, ceremony);
  assert.equal(JSON.parse(db.prepare('SELECT envelope FROM genesis').get().envelope).body.nonce,
    f.ceremony.body.nonce);
  assert.doesNotThrow(() => new Ledger(storage, f.config, witness.privateKey));
});

test('initialization does not allow a serialization hook to replace the authenticated genesis', t => {
  const f = setup(t);
  const db = new DatabaseSync(':memory:'); t.after(() => db.close());
  const ceremony = structuredClone(f.ceremony);
  Object.defineProperty(ceremony, 'toJSON', {value: () => ({body: {}, signatures: []})});
  const storage = {
    sql: {exec: (sql, ...args) => db.prepare(sql).all(...args)},
    transactionSync(fn) {
      db.exec('BEGIN IMMEDIATE');
      try { const result = fn(); db.exec('COMMIT'); return result; }
      catch (e) { db.exec('ROLLBACK'); throw e; }
    },
    async sync() {},
  };
  initializeLedger(storage, f.config, witness.privateKey, ceremony);
  assert.deepEqual(JSON.parse(db.prepare('SELECT envelope FROM genesis').get().envelope), f.ceremony);
  assert.doesNotThrow(() => new Ledger(storage, f.config, witness.privateKey));
});

test('checkpoint cannot substitute a weaker anchor on transaction entry', async t => {
  const f = setup(t); await f.enroll();
  const anchor = {...f.anchor(), record_hash: h};
  const transact = f.storage.transactionSync.bind(f.storage);
  let first = true;
  f.storage.transactionSync = fn => {
    if (first) { first = false; Object.assign(anchor, {sequence:0, record_hash:zero}); }
    return transact(fn);
  };
  await assert.rejects(f.ledger.checkpoint('original-fork', anchor), /rollback or fork/);
});

test('checkpoint signs the verified anchor even if caller changes it after transaction exit', async t => {
  const f = setup(t); await f.enroll();
  const anchor = f.anchor(), original = {...anchor};
  const transact = f.storage.transactionSync.bind(f.storage);
  let first = true;
  f.storage.transactionSync = fn => {
    const result = transact(fn);
    if (first) { first = false; Object.assign(anchor, {sequence:0, record_hash:zero}); }
    return result;
  };
  const proof = await f.ledger.checkpoint('original-floor', anchor);
  assert.equal(proof.body.anchor_sequence, original.sequence);
  assert.equal(proof.body.anchor_hash, original.record_hash);
  assert.deepEqual(verifyCheckpoint(proof, 'original-floor', original, f.config, pem(witness)), original);
});

test('entry readback and records do not disclose unauthenticated extra storage columns', async t => {
  const f = setup(t); await f.enroll(); const request = f.event(); await f.submit(request);
  const requestId = JSON.parse(request).body.request_id;
  const expected = f.ledger.records(1, 1)[0];
  // Extra column is not part of the authenticated record format.
  f.db.exec("ALTER TABLE entries ADD COLUMN synthetic_private_metadata TEXT DEFAULT 'fixture-only'");
  const proof = await f.ledger.reconcile(lookup(f, requestId), () => now);
  assert.deepEqual(proof.body.record, expected);
  assert.ok(verify(null, Buffer.concat([readbackDomain, canonical(proof.body)]),
    witness.publicKey, Buffer.from(proof.signature, 'base64')));
  assert.deepEqual(f.ledger.records(1, 1)[0], expected);
});

test('entry replay and readback never materialize unbounded extra storage columns', async t => {
  const f = setup(t); await f.enroll(); const request = f.event(); await f.submit(request);
  f.db.exec('ALTER TABLE entries ADD COLUMN synthetic_extra BLOB');
  f.db.exec('UPDATE entries SET synthetic_extra=zeroblob(1048576)');
  const exec = f.storage.sql.exec;
  f.storage.sql.exec = (sql, ...args) => {
    assert.doesNotMatch(sql, /SELECT\s+\*\s+FROM\s+entries\b/i);
    return exec(sql, ...args);
  };
  assert.equal(f.ledger.integrity().sequence, 2);
  assert.equal(f.ledger.records(0, 2).length, 2);
  const proof = await f.ledger.reconcile(lookup(f, JSON.parse(request).body.request_id), () => now);
  assert.equal(proof.body.status, 'RECORDED');
  assert.equal((await f.ledger.append(request, () => now)).body.sequence, 2);
});

test('checkpoint verifier cannot return a tip different from the authenticated proof', async t => {
  const f = setup(t); await f.enroll();
  const anchor = f.anchor(); await f.submit(f.event());
  const proof = await f.ledger.checkpoint('verified-tip', anchor);
  const original = {deployment: f.config.deployment, epoch: 1,
    sequence: proof.body.sequence, record_hash: proof.body.record_hash};
  let seqReads = 0, hashReads = 0;
  Object.defineProperty(proof.body, 'sequence', {enumerable: true,
    get: () => ++seqReads === 1 ? original.sequence : original.sequence + 1});
  Object.defineProperty(proof.body, 'record_hash', {enumerable: true,
    get: () => ++hashReads === 1 ? original.record_hash : 'b'.repeat(64)});
  assert.deepEqual(verifyCheckpoint(proof, 'verified-tip', anchor, f.config, pem(witness)), original);
});

test('checkpoint verification cannot downgrade the retained anchor while reading proof fields', async t => {
  const f = setup(t); await f.enroll(); const old = f.anchor();
  await f.submit(f.event()); const retained = f.anchor();
  const proof = await f.ledger.checkpoint('retained-floor', old);
  Object.defineProperty(proof.body, 'challenge', {enumerable: true, get() {
    Object.assign(retained, old); return 'retained-floor';
  }});
  assert.throws(() => verifyCheckpoint(proof, 'retained-floor', retained, f.config, pem(witness)), /checkpoint/);
});

test('append authenticates the supplied byte view rather than a valueOf substitute', async t => {
  const f = setup(t); await f.enroll();
  const original = f.event(), substitute = f.event();
  let invoked = false;
  Object.defineProperty(original, 'valueOf', {value: () => { invoked = true; return substitute; }});
  const receipt = await f.submit(original);
  assert.equal(invoked, false);
  assert.equal(receipt.body.request_hash, createHash('sha256').update(original).digest('hex'));
  assert.equal(f.ledger.records(1, 1)[0].envelope, original.toString('utf8'));
});

test('lookup authenticates the supplied byte view rather than a valueOf substitute', async t => {
  const f = setup(t); await f.enroll(); const event = f.event(); await f.submit(event);
  const original = lookup(f, JSON.parse(event.toString()).body.request_id);
  const substitute = lookup(f, 'unknown'); let invoked = false;
  Object.defineProperty(original, 'valueOf', {value: () => { invoked = true; return substitute; }});
  const proof = await f.ledger.reconcile(original, () => now);
  assert.equal(invoked, false);
  assert.equal(proof.body.status, 'RECORDED');
  assert.equal(proof.body.request_hash, createHash('sha256').update(original).digest('hex'));
});

for (const [method, limit] of [['append', 16384], ['reconcile', 4096]]) {
  test(`${method} rejects a genuinely oversized byte view before calling user hooks`, async t => {
    const f = setup(t); await f.enroll();
    const substitute = method === 'append' ? f.event() : lookup(f, 'unknown');
    const input = Buffer.alloc(limit + 1); let invoked = false;
    Object.defineProperties(input, {
      length: {value: 1},
      valueOf: {value: () => { invoked = true; return substitute; }},
    });
    await assert.rejects(f.ledger[method](input, () => { invoked = true; return now; }), /request size/);
    assert.equal(invoked, false);
    assert.equal(f.ledger.integrity().sequence, 1);
  });
}

test('request validation enforces the real byte-view limit before parsing', t => {
  const f = setup(t);
  const original = f.make('ENROLL', {id:'writer',public_key:pem(writer),role:'writer',key_epoch:1,
    expires_ms:now+3600000,eligibility_sha256:h});
  const oversized = Buffer.concat([original, Buffer.alloc(16385 - original.length, 32)]);
  Object.defineProperty(oversized, 'length', {value: original.length});
  assert.throws(() => f.ledger.request(oversized, now), /request size/);
});

// The authenticated schemas are fixed even if storage has unrelated columns.
// Reject an unbounded projection before SQLite materializes the synthetic blob.
for (const table of ['state', 'registry', 'consumptions']) {
  test(`${table} replay and lookup never materialize unbounded extra storage columns`, async t => {
    const f = setup(t); await f.enroll(); const request = f.event(); await f.submit(request);
    const expected = f.ledger.integrity();
    const requestId = JSON.parse(request).body.request_id;
    f.db.exec(`ALTER TABLE ${table} ADD COLUMN synthetic_extra BLOB`);
    f.db.exec(`UPDATE ${table} SET synthetic_extra=zeroblob(1048576)`);
    const exec = f.storage.sql.exec;
    f.storage.sql.exec = (sql, ...args) => {
      assert.doesNotMatch(sql, new RegExp(`SELECT\\s+\\*\\s+FROM\\s+${table}\\b`, 'i'));
      return exec(sql, ...args);
    };
    assert.deepEqual(f.ledger.integrity(), expected);
    const proof = await f.ledger.reconcile(lookup(f, requestId), () => now);
    assert.equal(proof.body.status, 'RECORDED');
    assert.equal(proof.body.authorizes_execution, false);
    assert.equal((await f.ledger.append(request, () => now)).body.sequence, 2);
  });
}

// L-02: only authenticated safety records may use the finite reserve. The
// fixture is offline and supplies no production stop authority.
const reserveEvent = (f, event_kind, patch = {}) => f.make('EVENT', {
  event_kind, intent_sha256:h, evidence_sha256:h, approval_id:null
}, [['writer',writer]], patch);
const reserveRevoke = (f, patch = {}) => f.make('REVOKE', {id:'writer', key_epoch:1},
  [['owner',owner],['reviewer',reviewer]], patch);

test('ordinary count exhaustion retains STOP, UNKNOWN and REVOKE capacity across reopen', async t => {
  const f = setup(t, {max_records:5}); await f.enroll(); await f.submit(f.event());
  const ordinary = f.event(), before = f.anchor();
  await assert.rejects(f.submit(ordinary), /record budget/);
  assert.equal(f.ledger.integrity().sequence, before.sequence);
  const bad = JSON.parse(reserveEvent(f,'STOP')).body;
  await assert.rejects(f.submit(envelope(bad,[['writer',reviewer]])), /signature/);
  await assert.rejects(f.submit(envelope({...bad,payload:{...bad.payload,approval_id:'invalid'}},[['writer',writer]])), /approval binding/);
  const stop = reserveEvent(f,'STOP'); const stopped = await f.submit(stop);
  assert.equal(stopped.body.authorizes_execution,false);
  assert.deepEqual(await f.ledger.append(stop,()=>now),stopped);
  const reopened = new Ledger(f.storage,f.config,witness.privateKey);
  await assert.rejects(reopened.append(reserveEvent(f,'STOP'),()=>now), /safety reserve/);
  await f.submit(reserveEvent(f,'UNKNOWN'));
  const revoke = reserveRevoke(f); const revoked = await f.submit(revoke);
  assert.equal(revoked.body.sequence,5);
  assert.deepEqual(await reopened.append(revoke,()=>now),revoked);
  await assert.rejects(f.submit(f.make('ENROLL',{id:'reader',public_key:pem(generateKeyPairSync('ed25519')),role:'reader',key_epoch:1,expires_ms:now+3600000,eligibility_sha256:h})),/record budget/);
  const proof = await reopened.checkpoint('reserved-tip',f.anchor());
  assert.equal(verifyCheckpoint(proof,'reserved-tip',f.anchor(),f.config,pem(witness)).sequence,5);
  assert.equal(reopened.records(0,10).length,5);
});

test('small configured record caps cannot be expanded to make room for ordinary records', async t => {
  for (const max_records of [1,2,3]) {
    const f=setup(t,{max_records});
    await assert.rejects(f.enroll(), /record budget/);
    assert.equal(f.ledger.records(0,10).length,0);
  }
});

test('real byte exhaustion retains one maximum-sized record for each safety kind', async t => {
  const f=setup(t); await f.enroll();
  const cap=8*1024*1024, max=16384, ordinary=cap-3*max;
  const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
  const pad=(bytes,size)=>{assert.ok(bytes.length<=size); return Buffer.concat([bytes,Buffer.alloc(size-bytes.length,32)]);};
  let {sequence,head}=f.ledger.integrity();
  let used=f.ledger.integrity().verified_bytes;
  // Construct a valid signed historical chain in one transaction rather than
  // replaying ~8 MiB on every seed append. The actual ledger independently
  // verifies each seeded record, registry, hash and bound before any new write.
  f.storage.transactionSync(()=>{
    while (used<ordinary) {
      const raw=f.event({expected_seq:sequence,expected_hash:head});
      const bytes=pad(raw,Math.min(max,ordinary-used));
      const b=JSON.parse(raw).body, text=bytes.toString('utf8');
      const record=sha(canonical({sequence:sequence+1,previous_hash:head,envelope:text}));
      f.db.prepare('INSERT INTO entries VALUES (?,?,?,?,?,?,?,?)').run(++sequence,b.request_id,b.issuer,b.nonce,sha(bytes),head,record,text);
      f.db.prepare('INSERT INTO consumptions VALUES (?,?)').run(b.payload.approval_id,sequence);
      head=record;used+=bytes.length;
    }
    f.db.prepare('UPDATE state SET sequence=?,head=? WHERE singleton=1').run(sequence,head);
  });
  const patch=()=>({expected_seq:sequence,expected_hash:head});
  const append=async bytes=>{const r=await f.ledger.append(bytes,()=>now);sequence=r.body.sequence;head=r.body.record_hash;return r;};
  assert.equal(f.ledger.integrity().verified_bytes,ordinary);
  await assert.rejects(append(reserveEvent(f,'SENT',patch())), /verification byte budget/);
  await append(pad(reserveEvent(f,'STOP',patch()),max));
  await assert.rejects(append(reserveEvent(f,'STOP',patch())), /safety reserve/);
  await append(pad(reserveEvent(f,'UNKNOWN',patch()),max));
  await append(pad(reserveRevoke(f,patch()),max));
  assert.equal(f.ledger.integrity().verified_bytes,cap);
  await assert.rejects(append(f.make('ENROLL',{id:'reader',public_key:pem(generateKeyPairSync('ed25519')),role:'reader',key_epoch:1,expires_ms:now+3600000,eligibility_sha256:h},[['owner',owner],['reviewer',reviewer]],patch())), /verification byte budget/);
});

const hostSigner = generateKeyPairSync('ed25519');
const keeper = generateKeyPairSync('ed25519');
function custodyRequest(f, options = {}) {
  return f.ledger.beginStopComparison({
    witness: pem(witness), host: pem(hostSigner), custodian: pem(keeper),
    host_epoch: 2, custodian_epoch: 3, ...options
  });
}
function statement(role, proof, changes = {}, signer = role === 'HOST' ? hostSigner : keeper) {
  const {deployment, epoch, key_epoch, config_hash, sequence, record_hash, challenge} = proof.body;
  const body = {version:1, deployment, epoch, key_epoch, config_hash, sequence, record_hash,
    challenge, host_epoch:2, custodian_epoch:3, stop_generation:7,
    incident:'trial-stop', journal_head:'b'.repeat(64), stopped:true,
    authorizes_execution:false, ...changes};
  const domain = Buffer.from('DAKZO/STOP-COMPARISON/' + role + '/v1\0');
  return {body, signature:sign(null, Buffer.concat([domain, canonical(body)]), signer.privateKey).toString('base64')};
}

test('stop comparison requires two independent fresh statements and never grants execution', async t => {
  const f = setup(t); await f.enroll();
  const q = custodyRequest(f);
  const proof = await f.ledger.checkpoint(q.challenge, f.anchor());
  const args = [proof,statement('HOST',proof),statement('CUSTODIAN',proof)];
  assert.deepEqual(q.compare(...args), {matched:true,authorizes_execution:false});
  assert.throws(()=>q.compare(...args), /spent/);
  assert.throws(()=>custodyRequest(f).compare(...args));
});

test('stop comparison blocks paired host and witness rollback against a surviving custodian', async t => {
  const f = setup(t); await f.enroll();
  const q = custodyRequest(f);
  const old = await f.ledger.checkpoint(q.challenge, f.anchor());
  await f.submit(f.event());
  const current = await f.ledger.checkpoint(q.challenge, f.anchor());
  assert.throws(()=>q.compare(old, statement('HOST',old), statement('CUSTODIAN',current)), /divergence/);
  assert.throws(()=>q.compare(old, statement('HOST',old), statement('CUSTODIAN',old)), /spent/);
});

test('stop comparison rejects fork, changed epochs, stale generations and missing evidence', async t => {
  const f = setup(t); await f.enroll();
  for (const patch of [{stop_generation:6},{journal_head:h},{incident:'other'},{sequence:0},
    {record_hash:h},{host_epoch:3},{custodian_epoch:4},{stopped:false},{authorizes_execution:true},
    {config_hash:h},{deployment:'other'},{epoch:2},{key_epoch:2},{extra:true}]) {
    const q = custodyRequest(f);
    const proof = await f.ledger.checkpoint(q.challenge,f.anchor());
    assert.throws(()=>q.compare(proof,statement('HOST',proof),statement('CUSTODIAN',proof,patch)));
  }
  for (const i of [0,1,2]) {
    const q = custodyRequest(f);
    const proof = await f.ledger.checkpoint(q.challenge,f.anchor());
    const args = [proof,statement('HOST',proof),statement('CUSTODIAN',proof)];
    args[i] = null;
    assert.throws(()=>q.compare(...args));
  }
});

test('stop comparison rejects alias keys, substituted signatures and role confusion', async t => {
  const f = setup(t); await f.enroll();
  for (const pair of [owner,reviewer,witness,hostSigner]) {
    assert.throws(()=>custodyRequest(f,{custodian:pem(pair).replaceAll('\n','\r\n')}), /distinct/);
  }
  for (const role of ['HOST','CUSTODIAN']) {
    const q = custodyRequest(f);
    const proof = await f.ledger.checkpoint(q.challenge,f.anchor());
    assert.throws(()=>q.compare(proof,statement('HOST',proof),
      statement(role,proof,{},role==='HOST'?keeper:writer)), /signature/);
  }
});

test('stop comparison rejects even matching copies when the witness advanced or both are invalid', async t => {
  const f = setup(t); await f.enroll();
  const old = f.anchor();
  await f.submit(f.event());
  const q = custodyRequest(f);
  const ahead = await f.ledger.checkpoint(q.challenge,old);
  assert.throws(()=>q.compare(ahead,statement('HOST',ahead,old),
    statement('CUSTODIAN',ahead,old)), /witness divergence/);
  for (const change of [{stop_generation:0},{host_epoch:1},{custodian_epoch:4},
    {authorizes_execution:true},{stopped:false},{journal_head:zero},{challenge:'old'}]) {
    const probe = custodyRequest(f);
    const proof = await f.ledger.checkpoint(probe.challenge,f.anchor());
    assert.throws(()=>probe.compare(proof,statement('HOST',proof,change),
      statement('CUSTODIAN',proof,change)), /stop statement/);
  }
});

test('stop comparison consumes failed challenges and rejects expiration and clock rollback', async t => {
  const f = setup(t); await f.enroll();
  let clock = now;
  t.mock.method(Date,'now',()=>clock);
  for (const delta of [-1,30000]) {
    const q = custodyRequest(f);
    const proof = await f.ledger.checkpoint(q.challenge,f.anchor());
    const args = [proof,statement('HOST',proof),statement('CUSTODIAN',proof)];
    clock += delta;
    assert.throws(()=>q.compare(...args), /expired/);
    clock -= delta;
    assert.throws(()=>q.compare(...args), /spent/);
  }
});

test('stop comparison excludes enrolled identities and stale witness tips', async t => {
  const f = setup(t); await f.enroll();
  for (const role of ['host','custodian']) {
    const probe = custodyRequest(f,{[role]:pem(writer).replaceAll('\n','\r\n')});
    const proof = await f.ledger.checkpoint(probe.challenge,f.anchor());
    assert.throws(()=>probe.compare(proof,
      statement('HOST',proof,{},role==='host'?writer:hostSigner),
      statement('CUSTODIAN',proof,{},role==='custodian'?writer:keeper)), /enrolled role/);
  }
  const probe = custodyRequest(f);
  const stale = await f.ledger.checkpoint(probe.challenge,f.anchor());
  await f.submit(f.event());
  assert.throws(()=>probe.compare(stale,statement('HOST',stale),statement('CUSTODIAN',stale)), /advanced/);
});

test('STOP blocks new work across reopen while safety evidence remains writable', async t=>{
  const f=setup(t); await f.enroll();
  await f.submit(f.event());
  await f.submit(reserveEvent(f,'STOP'));
  const reopened=new Ledger(f.storage,f.config,witness.privateKey);
  for(const request of [f.event(),reserveEvent(f,'SENT'),reserveEvent(f,'CONFIRMED')])
    await assert.rejects(reopened.append(request,()=>now),/stop latched/);
  assert.equal(reopened.integrity().sequence,3);
  await f.submit(reserveEvent(f,'UNKNOWN'));
  await f.submit(reserveRevoke(f));
});

test('intent requires ordered preparation, send and confirmation exactly once',async t=>{
  const f=setup(t); await f.enroll();
  const submit=kind=>f.submit(reserveEvent(f,kind));
  for(const kind of ['SENT','CONFIRMED']) await assert.rejects(submit(kind),/intent order/);
  await f.submit(f.event({},h));
  await assert.rejects(submit('CONFIRMED'),/intent order/);
  await submit('SENT');
  await assert.rejects(submit('SENT'),/intent order/);
  await submit('CONFIRMED');
  await assert.rejects(submit('CONFIRMED'),/intent order/);
  assert.equal(new Ledger(f.storage,f.config,witness.privateKey).integrity().sequence,4);
});

test('rejected duplicate preparation leaves its approval available for a distinct intent',async t=>{
  const f=setup(t); await f.enroll(); await f.submit(f.event({},h));
  const duplicate=f.event({},h);
  await assert.rejects(f.submit(duplicate),/intent order/);
  const body=JSON.parse(duplicate).body;
  body.payload.intent_sha256='c'.repeat(64);
  await f.submit(envelope(body,[['writer',writer]]));
  await f.submit(reserveEvent(f,'UNKNOWN'));
  await assert.rejects(f.submit(reserveEvent(f,'SENT')),/intent order/);
  assert.equal(f.ledger.integrity().sequence,4);
});

test('authenticated historical send without preparation blocks recovery',async t=>{
  const f=setup(t); await f.enroll();
  const bytes=reserveEvent(f,'SENT'), b=JSON.parse(bytes).body;
  const sha=value=>createHash('sha256').update(value).digest('hex');
  const record=sha(canonical({sequence:2,previous_hash:b.expected_hash,envelope:bytes.toString()}));
  f.db.prepare('INSERT INTO entries VALUES (?,?,?,?,?,?,?,?)').run(2,b.request_id,b.issuer,b.nonce,sha(bytes),b.expected_hash,record,bytes.toString());
  f.db.prepare('UPDATE state SET sequence=2,head=?').run(record);
  assert.throws(()=>new Ledger(f.storage,f.config,witness.privateKey),/intent order/);
});

test('replay still rejects a changed signature after warming the public key cache',async t=>{
  const f=setup(t); await f.enroll(); await f.submit(f.event());
  assert.equal(f.ledger.integrity().sequence,2);
  const row=f.db.prepare('SELECT * FROM entries WHERE sequence=2').get();
  const forged=envelope(JSON.parse(row.envelope).body,[['writer',reviewer]]);
  const sha=value=>createHash('sha256').update(value).digest('hex');
  const record=sha(canonical({sequence:2,previous_hash:row.previous_hash,envelope:forged.toString()}));
  f.db.prepare('UPDATE entries SET request_hash=?,record_hash=?,envelope=? WHERE sequence=2').run(sha(forged),record,forged.toString());
  f.db.prepare('UPDATE state SET head=?').run(record);
  assert.throws(()=>f.ledger.integrity(),/signature/);
});

test('replay rejects authenticated history that bypassed the safety reserve',async t=>{
  for(const repeated of [false,true]){
    const f=setup(t,{max_records:5});
    await f.enroll(); await f.submit(f.event());
    if(repeated) await f.submit(reserveEvent(f,'STOP'));
    const bytes=repeated ? reserveEvent(f,'STOP') : reserveEvent(f,'SENT');
    const b=JSON.parse(bytes).body, sequence=b.expected_seq+1;
    const sha=value=>createHash('sha256').update(value).digest('hex');
    const record=sha(canonical({sequence,previous_hash:b.expected_hash,envelope:bytes.toString()}));
    f.db.prepare('INSERT INTO entries VALUES (?,?,?,?,?,?,?,?)').run(sequence,b.request_id,b.issuer,b.nonce,sha(bytes),b.expected_hash,record,bytes.toString());
    f.db.prepare('UPDATE state SET sequence=?,head=?').run(sequence,record);
    assert.throws(()=>new Ledger(f.storage,f.config,witness.privateKey),/safety reserve/);
  }
});

test('genesis authentication cannot replace a pinned root while reading ceremony fields', t => {
  const f = setup(t);
  const db = new DatabaseSync(':memory:'); t.after(() => db.close());
  const storage = {...f.storage, sql:{exec:(sql,...args)=>db.prepare(sql).all(...args)},
    transactionSync(fn) { db.exec('BEGIN IMMEDIATE'); try { const r=fn(); db.exec('COMMIT'); return r; } catch(e) { db.exec('ROLLBACK'); throw e; } }};
  const config = structuredClone(f.config), ceremony = structuredClone(f.ceremony);
  const attacker = generateKeyPairSync('ed25519');
  ceremony.signatures[0].signature = sign(null, Buffer.concat([Buffer.from('DAKZO/BOOTSTRAP-CANDIDATE/GENESIS/v1\0'),canonical(ceremony.body)]),attacker.privateKey).toString('base64');
  const body = ceremony.body;
  Object.defineProperty(ceremony,'body',{enumerable:true,get(){config.owner.key=pem(attacker);return body;}});
  assert.throws(()=>initializeLedger(storage,config,witness.privateKey,ceremony),/signature/);
  assert.equal(db.prepare("SELECT count(*) AS n FROM sqlite_master WHERE type='table'").get().n,0);
});

test('valid genesis persists with the original pinned roots despite caller mutation while reading ceremony', t => {
  const f = setup(t);
  const db = new DatabaseSync(':memory:'); t.after(() => db.close());
  const storage = {...f.storage, sql:{exec:(sql,...args)=>db.prepare(sql).all(...args)},
    transactionSync(fn) { db.exec('BEGIN IMMEDIATE'); try { const r=fn(); db.exec('COMMIT'); return r; } catch(e) { db.exec('ROLLBACK'); throw e; } }};
  const config=structuredClone(f.config), ceremony=structuredClone(f.ceremony), body=ceremony.body;
  Object.defineProperty(ceremony,'body',{enumerable:true,get(){config.owner.key=pem(writer);return body;}});
  initializeLedger(storage,config,witness.privateKey,ceremony);
  assert.doesNotThrow(()=>new Ledger(storage,f.config,witness.privateKey));
});

test('lookup refuses an old record if a valid fork replaces the history before checkpoint capture', async t => {
  const f = setup(t); await f.enroll(); const floor = f.anchor();
  const original = f.event(); await f.submit(original);
  const fork = f.event({expected_seq:floor.sequence,expected_hash:floor.record_hash});
  const b = JSON.parse(fork).body;
  const sha = value => createHash('sha256').update(value).digest('hex');
  const forkHash = sha(canonical({sequence:2,previous_hash:floor.record_hash,envelope:fork.toString()}));
  const transact = f.storage.transactionSync.bind(f.storage);
  let replaced = false;
  f.storage.transactionSync = fn => {
    if (!replaced) {
      replaced = true;
      transact(() => {
        f.db.prepare('DELETE FROM entries WHERE sequence=2').run();
        f.db.prepare('DELETE FROM consumptions WHERE sequence=2').run();
        f.db.prepare('INSERT INTO entries VALUES (?,?,?,?,?,?,?,?)').run(2,b.request_id,b.issuer,b.nonce,sha(fork),floor.record_hash,forkHash,fork.toString());
        f.db.prepare('INSERT INTO consumptions VALUES (?,2)').run(b.payload.approval_id);
        f.db.prepare('UPDATE state SET head=?').run(forkHash);
      });
    }
    return transact(fn);
  };
  await assert.rejects(f.ledger.reconcile(lookup(f,JSON.parse(original).body.request_id,now,writer,'writer',{anchor:floor}),()=>now),/history changed before checkpoint/);
  assert.equal(f.ledger.integrity().head,forkHash);
});

test('lookup refuses a negative result if the target appears before checkpoint capture', async t => {
  const f = setup(t); await f.enroll(); const floor = f.anchor();
  const request = f.event(), b = JSON.parse(request).body;
  const sha = value => createHash('sha256').update(value).digest('hex');
  const nextHash = sha(canonical({sequence:2,previous_hash:floor.record_hash,envelope:request.toString()}));
  const transact = f.storage.transactionSync.bind(f.storage);
  let inserted = false;
  f.storage.transactionSync = fn => {
    if (!inserted) {
      inserted = true;
      transact(() => {
        f.db.prepare('INSERT INTO entries VALUES (?,?,?,?,?,?,?,?)').run(2,b.request_id,b.issuer,b.nonce,sha(request),floor.record_hash,nextHash,request.toString());
        f.db.prepare('INSERT INTO consumptions VALUES (?,2)').run(b.payload.approval_id);
        f.db.prepare('UPDATE state SET sequence=2,head=?').run(nextHash);
      });
    }
    return transact(fn);
  };
  await assert.rejects(f.ledger.reconcile(lookup(f,b.request_id),()=>now),/history changed before checkpoint/);
  assert.equal(f.ledger.integrity().head,nextHash);
});

test('silent ledger insert failure rolls back enrollment and head together', async t => {
  const f=setup(t);
  f.db.exec('CREATE TRIGGER ignored_entry BEFORE INSERT ON entries BEGIN SELECT RAISE(IGNORE); END');
  await assert.rejects(f.enroll());
  assert.equal(f.ledger.integrity().sequence,0);
  assert.equal(f.db.prepare('SELECT COUNT(*) AS n FROM registry').get().n,0);
});

test('silent head update failure rolls back record and consumption together', async t => {
  const f=setup(t); await f.enroll();
  f.db.exec('CREATE TRIGGER ignored_head BEFORE UPDATE ON state BEGIN SELECT RAISE(IGNORE); END');
  await assert.rejects(f.submit(f.event()));
  assert.equal(f.ledger.integrity().sequence,1);
  assert.equal(f.db.prepare('SELECT COUNT(*) AS n FROM consumptions').get().n,0);
});

test('silent consumption insert failure rolls back prepared record and head together', async t => {
  const f=setup(t); await f.enroll();
  f.db.exec('CREATE TRIGGER ignored_consumption BEFORE INSERT ON consumptions BEGIN SELECT RAISE(IGNORE); END');
  await assert.rejects(f.submit(f.event()));
  assert.equal(f.ledger.integrity().sequence,1);
  assert.equal(f.ledger.records(0,10).length,1);
});

for (const ignored of ['INSERT INTO genesis', 'INSERT INTO state', 'CREATE TABLE entries']) {
  test(`genesis rolls back all writes when ${ignored} silently does nothing`, t => {
    const f = setup(t);
    const db = new DatabaseSync(':memory:'); t.after(() => db.close());
    const storage = {
      sql: {exec: (sql, ...args) => sql.startsWith(ignored) ? [] : db.prepare(sql).all(...args)},
      transactionSync(fn) { db.exec('BEGIN IMMEDIATE'); try { const r=fn(); db.exec('COMMIT'); return r; } catch(e) { db.exec('ROLLBACK'); throw e; } },
      async sync() {},
    };
    assert.throws(() => initializeLedger(storage, f.config, witness.privateKey, f.ceremony));
    assert.equal(db.prepare("SELECT count(*) AS n FROM sqlite_master WHERE type='table'").get().n, 0);
    storage.sql.exec = (sql, ...args) => db.prepare(sql).all(...args);
    initializeLedger(storage, f.config, witness.privateKey, f.ceremony);
    assert.equal(new Ledger(storage, f.config, witness.privateKey).integrity().sequence, 0);
  });
}

test('stop comparison rejects a historical enrolled key after registry rotation', async t => {
  const f = setup(t); await f.enroll();
  const replacement = generateKeyPairSync('ed25519');
  await f.submit(f.make('ENROLL', {id:'writer', public_key:pem(replacement), role:'writer',
    key_epoch:2, expires_ms:now+3600000, eligibility_sha256:h}));
  // Rotation cannot turn the old ordinary writer key into independent custody.
  for (const role of ['host','custodian']) {
    const probe = custodyRequest(f,{[role]:pem(writer).replaceAll('\n','\r\n')});
    const proof = await f.ledger.checkpoint(probe.challenge,f.anchor());
    assert.throws(()=>probe.compare(proof,
      statement('HOST',proof,{},role==='host'?writer:hostSigner),
      statement('CUSTODIAN',proof,{},role==='custodian'?writer:keeper)), /enrolled role/);
  }
});

test('independent stop comparison keys remain usable after unrelated registry rotation', async t => {
  const f = setup(t); await f.enroll();
  const replacement = generateKeyPairSync('ed25519');
  await f.submit(f.make('ENROLL', {id:'writer', public_key:pem(replacement), role:'writer',
    key_epoch:2, expires_ms:now+3600000, eligibility_sha256:h}));
  const probe = custodyRequest(f);
  const proof = await f.ledger.checkpoint(probe.challenge,f.anchor());
  assert.deepEqual(probe.compare(proof,statement('HOST',proof),statement('CUSTODIAN',proof)),
    {matched:true,authorizes_execution:false});
});
