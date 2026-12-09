// Offline bootstrap candidate. No HTTP exposure, real enrollment, gate admission
// or protected-storage claim. Cloudflare/OS boundary qualification remains required.
import { createHash, createPublicKey, sign, verify } from 'node:crypto';
import { canonical, parseStrict } from '../g02/authority.mjs';

const ZERO = '0'.repeat(64);
const COMMAND = Buffer.from('DAKZO/BOOTSTRAP-CANDIDATE/COMMAND/v1\0');
const RECEIPT = Buffer.from('DAKZO/BOOTSTRAP-CANDIDATE/RECEIPT/v1\0');
const CHECKPOINT = Buffer.from('DAKZO/BOOTSTRAP-CANDIDATE/CHECKPOINT/v1\0');
const ensure = (ok, error) => { if (!ok) throw Error(error); };
const integer = n => Number.isSafeInteger(n) && n >= 0;
const id = s => typeof s === 'string' && /^[A-Za-z0-9_-]{1,96}$/.test(s);
const digest = s => typeof s === 'string' && /^[0-9a-f]{64}$/.test(s);
const hash = b => createHash('sha256').update(b).digest('hex');
function fields(v, names) {
  ensure(v && typeof v === 'object' && !Array.isArray(v) &&
    Object.keys(v).length === names.length && names.every(k => Object.hasOwn(v, k)), 'fields');
}
function key(pem) {
  ensure(typeof pem === 'string' && pem.length <= 1024 && pem.startsWith('-----BEGIN PUBLIC KEY-----'), 'public key');
  const k = createPublicKey(pem); ensure(k.asymmetricKeyType === 'ed25519', 'key algorithm'); return k;
}
const keyId = pem => key(pem).export({ type: 'spki', format: 'der' }).toString('base64');
const configurationHash = (config, publicKey) => hash(canonical({ config, receipt_key: keyId(publicKey) }));
function checkSignature(body, signature, publicKey, domain) {
  ensure(typeof signature === 'string' && /^[A-Za-z0-9+/]{86}==$/.test(signature), 'signature');
  const bytes = Buffer.from(signature, 'base64');
  ensure(bytes.toString('base64') === signature && verify(null, Buffer.concat([domain, canonical(body)]), key(publicKey), bytes), 'signature');
}
function configCheck(c) {
  fields(c, ['deployment','epoch','key_epoch','graph_sha256','policy_sha256','max_records','owner','reviewer']);
  ensure(id(c.deployment) && integer(c.epoch) && c.epoch > 0 && integer(c.key_epoch) && c.key_epoch > 0 &&
    digest(c.graph_sha256) && digest(c.policy_sha256) && integer(c.max_records) && c.max_records > 0 && c.max_records <= 10000, 'configuration');
  for (const role of ['owner','reviewer']) { fields(c[role], ['id','key']); ensure(id(c[role].id), 'authority'); key(c[role].key); }
  ensure(c.owner.id !== c.reviewer.id && keyId(c.owner.key) !== keyId(c.reviewer.key), 'independent authority');
}
function anchorCheck(a, c) {
  fields(a, ['deployment','epoch','sequence','record_hash']);
  ensure(a.deployment === c.deployment && a.epoch === c.epoch && integer(a.sequence) && digest(a.record_hash) &&
    (a.sequence !== 0 || a.record_hash === ZERO), 'anchor scope');
}
const signed = (body, signer, domain) => ({ body, signature: sign(null, Buffer.concat([domain, canonical(body)]), signer).toString('base64') });

export class Ledger {
  constructor(storage, config, signer) {
    configCheck(config); ensure(signer?.asymmetricKeyType === 'ed25519' && signer.type === 'private', 'receipt key');
    this.storage = storage; this.config = parseStrict(canonical(config)); this.signer = signer;
    this.configHash = configurationHash(this.config, createPublicKey(signer).export({ type: 'spki', format: 'pem' }));
    storage.transactionSync(() => {
      this.rows('CREATE TABLE IF NOT EXISTS state (singleton INTEGER PRIMARY KEY CHECK(singleton=1), config_hash TEXT NOT NULL, sequence INTEGER NOT NULL, head TEXT NOT NULL)');
      this.rows('CREATE TABLE IF NOT EXISTS registry (id TEXT PRIMARY KEY, public_key TEXT NOT NULL UNIQUE, role TEXT NOT NULL, key_epoch INTEGER NOT NULL, expires_ms INTEGER NOT NULL, eligibility_sha256 TEXT NOT NULL, revoked INTEGER NOT NULL)');
      this.rows('CREATE TABLE IF NOT EXISTS entries (sequence INTEGER PRIMARY KEY, request_id TEXT NOT NULL UNIQUE, issuer TEXT NOT NULL, nonce TEXT NOT NULL, request_hash TEXT NOT NULL, previous_hash TEXT NOT NULL, record_hash TEXT NOT NULL, envelope TEXT NOT NULL, UNIQUE(issuer, nonce))');
      this.rows('CREATE TABLE IF NOT EXISTS consumptions (approval_id TEXT PRIMARY KEY, sequence INTEGER NOT NULL)');
      this.rows('INSERT OR IGNORE INTO state VALUES (1, ?, 0, ?)', this.configHash, ZERO);
      ensure(this.state().config_hash === this.configHash, 'configuration changed; reviewed migration required');
    });
  }
  rows(sql, ...args) { return Array.from(this.storage.sql.exec(sql, ...args)); }
  state() { return this.rows('SELECT * FROM state WHERE singleton=1')[0]; }
  authorize(e, now) {
    const { body: b, signatures } = e;
    ensure(Array.isArray(signatures) && signatures.length > 0 && signatures.length <= 2, 'authority');
    for (const s of signatures) { fields(s, ['id','signature']); ensure(id(s.id), 'authority'); }
    ensure(new Set(signatures.map(s => s.id)).size === signatures.length, 'authority');
    if (b.kind === 'ENROLL' || b.kind === 'REVOKE') {
      ensure(signatures.length === 2 && b.issuer === this.config.owner.id, 'authority');
      for (const role of ['owner','reviewer']) {
        const root = this.config[role], signature = signatures.find(s => s.id === root.id);
        ensure(signature, 'authority'); checkSignature(b, signature.signature, root.key, COMMAND);
      }
    } else {
      ensure(b.kind === 'EVENT' && signatures.length === 1 && signatures[0].id === b.issuer, 'authority');
      const row = this.rows('SELECT * FROM registry WHERE id=?', b.issuer)[0];
      ensure(row && !row.revoked && row.role === 'writer' && now < row.expires_ms && b.expires_ms <= row.expires_ms, 'authority');
      checkSignature(b, signatures[0].signature, row.public_key, COMMAND);
    }
  }
  mutate(b, now, sequence) {
    const p = b.payload;
    if (b.kind === 'ENROLL') {
      fields(p, ['id','public_key','role','key_epoch','expires_ms','eligibility_sha256']);
      ensure(id(p.id) && ![this.config.owner.id, this.config.reviewer.id].includes(p.id) &&
        ['writer','reader','reviewer'].includes(p.role) && integer(p.key_epoch) && p.key_epoch > 0 &&
        integer(p.expires_ms) && p.expires_ms > now && p.expires_ms - now <= 366 * 86400000 && digest(p.eligibility_sha256), 'enrollment');
      const normalized = keyId(p.public_key);
      ensure(![keyId(this.config.owner.key), keyId(this.config.reviewer.key)].includes(normalized), 'independent authority');
      const prior = this.rows('SELECT * FROM registry WHERE id=?', p.id)[0];
      ensure(p.key_epoch === (prior ? prior.key_epoch + 1 : 1), 'registry epoch');
      const duplicates = this.rows('SELECT public_key FROM registry WHERE id<>?', p.id);
      ensure(!duplicates.some(row => keyId(row.public_key) === normalized), 'duplicate authority key');
      this.rows('INSERT INTO registry VALUES (?, ?, ?, ?, ?, ?, 0) ON CONFLICT(id) DO UPDATE SET public_key=excluded.public_key, role=excluded.role, key_epoch=excluded.key_epoch, expires_ms=excluded.expires_ms, eligibility_sha256=excluded.eligibility_sha256, revoked=0',
        p.id, p.public_key, p.role, p.key_epoch, p.expires_ms, p.eligibility_sha256);
    } else if (b.kind === 'REVOKE') {
      fields(p, ['id','key_epoch']); ensure(id(p.id) && integer(p.key_epoch), 'revocation');
      const prior = this.rows('SELECT * FROM registry WHERE id=?', p.id)[0];
      ensure(prior && prior.key_epoch === p.key_epoch && !prior.revoked, 'registry epoch');
      this.rows('UPDATE registry SET revoked=1 WHERE id=?', p.id);
    } else {
      fields(p, ['event_kind','intent_sha256','evidence_sha256','approval_id']);
      ensure(['PREPARED','SENT','CONFIRMED','UNKNOWN','STOP'].includes(p.event_kind) && digest(p.intent_sha256) && digest(p.evidence_sha256), 'event');
      // A consumption record is NOT validation of an owner grant or external effect.
      ensure(p.event_kind === 'PREPARED' ? id(p.approval_id) : p.approval_id === null, 'approval binding');
      if (p.approval_id !== null) {
        ensure(!this.rows('SELECT sequence FROM consumptions WHERE approval_id=?', p.approval_id).length, 'approval replay');
        this.rows('INSERT INTO consumptions VALUES (?, ?)', p.approval_id, sequence);
      }
    }
  }
  async append(bytes, now) {
    ensure(Buffer.isBuffer(bytes) && bytes.length <= 16384, 'request size');
    const e = parseStrict(bytes); fields(e, ['body','signatures']); const b = e.body;
    fields(b, ['version','deployment','epoch','request_id','nonce','issuer','issued_ms','expires_ms','expected_seq','expected_hash','kind','payload']);
    ensure(b.version === 1 && b.deployment === this.config.deployment && b.epoch === this.config.epoch, 'scope');
    ensure(id(b.request_id) && id(b.nonce) && id(b.issuer) && integer(b.expected_seq) && digest(b.expected_hash), 'request');
    ensure(integer(now) && integer(b.issued_ms) && integer(b.expires_ms) && b.issued_ms <= now && now < b.expires_ms && b.expires_ms - b.issued_ms <= 300000, 'validity');
    const requestHash = hash(bytes);
    const row = this.storage.transactionSync(() => {
      ensure(this.state().config_hash === this.configHash, 'configuration');
      this.authorize(e, now); // Recheck against current registry inside the same transaction.
      const prior = this.rows('SELECT * FROM entries WHERE request_id=?', b.request_id)[0];
      if (prior) { ensure(prior.request_hash === requestHash, 'request conflict'); return prior; }
      const s = this.state(); ensure(s.config_hash === this.configHash, 'configuration');
      ensure(s.sequence === b.expected_seq && s.head === b.expected_hash, 'head conflict');
      ensure(s.sequence < this.config.max_records, 'record budget');
      ensure(!this.rows('SELECT sequence FROM entries WHERE issuer=? AND nonce=?', b.issuer, b.nonce).length, 'nonce replay');
      const sequence = s.sequence + 1, envelope = bytes.toString('utf8');
      const recordHash = hash(canonical({ sequence, previous_hash: s.head, envelope }));
      this.mutate(b, now, sequence);
      this.rows('INSERT INTO entries VALUES (?, ?, ?, ?, ?, ?, ?, ?)', sequence, b.request_id, b.issuer, b.nonce, requestHash, s.head, recordHash, envelope);
      this.rows('UPDATE state SET sequence=?, head=? WHERE singleton=1 AND sequence=? AND head=?', sequence, recordHash, s.sequence, s.head);
      return this.rows('SELECT * FROM entries WHERE sequence=?', sequence)[0];
    });
    await this.storage.sync(); // Never return a signed receipt before the storage barrier.
    return signed({ version: 1, deployment: this.config.deployment, epoch: this.config.epoch,
      key_epoch: this.config.key_epoch, config_hash: this.configHash, sequence: row.sequence,
      previous_hash: row.previous_hash, record_hash: row.record_hash, request_hash: row.request_hash,
      authorizes_execution: false }, this.signer, RECEIPT);
  }
  records(after, limit) {
    ensure(integer(after) && integer(limit) && limit > 0 && limit <= 100, 'page bounds');
    return this.rows('SELECT * FROM entries WHERE sequence>? ORDER BY sequence LIMIT ?', after, limit);
  }
  async checkpoint(challenge, anchor) {
    ensure(anchor, 'independent anchor required'); anchorCheck(anchor, this.config); ensure(id(challenge), 'challenge');
    const s = this.storage.transactionSync(() => {
      const snapshot = this.state(); ensure(snapshot?.config_hash === this.configHash, 'configuration');
      ensure(integer(snapshot.sequence) && snapshot.sequence <= this.config.max_records && digest(snapshot.head), 'ledger integrity');
      const at = anchor.sequence === 0 ? ZERO : this.rows('SELECT record_hash FROM entries WHERE sequence=?', anchor.sequence)[0]?.record_hash;
      ensure(snapshot.sequence >= anchor.sequence && at === anchor.record_hash, 'rollback or fork');
      // Bounded suffix verification catches inconsistent storage, not a malicious
      // provider that controls both the database and the receipt signing key.
      const start = Math.max(1, anchor.sequence);
      const suffix = this.rows('SELECT * FROM entries WHERE sequence>=? ORDER BY sequence LIMIT ?', start, this.config.max_records + 1);
      ensure(suffix.length === snapshot.sequence - start + 1, 'ledger integrity');
      let previous = anchor.sequence === 0 ? ZERO : null;
      for (let i = 0; i < suffix.length; i++) {
        const row = suffix[i];
        ensure(row.sequence === start + i && typeof row.envelope === 'string' && Buffer.byteLength(row.envelope) <= 16384 &&
          (previous === null || row.previous_hash === previous) &&
          row.request_hash === hash(Buffer.from(row.envelope)) &&
          row.record_hash === hash(canonical({ sequence: row.sequence, previous_hash: row.previous_hash, envelope: row.envelope })), 'ledger integrity');
        previous = row.record_hash;
      }
      ensure(snapshot.head === (suffix.length ? previous : ZERO), 'ledger integrity');
      return snapshot;
    });
    const body = { version: 1, deployment: this.config.deployment, epoch: this.config.epoch, key_epoch: this.config.key_epoch,
      config_hash: this.configHash, challenge, anchor_sequence: anchor.sequence, anchor_hash: anchor.record_hash,
      sequence: s.sequence, record_hash: s.head, authorizes_execution: false };
    await this.storage.sync(); return signed(body, this.signer, CHECKPOINT);
  }
}

export function verifyCheckpoint(proof, challenge, anchor, config, publicKey) {
  ensure(anchor, 'independent anchor required'); configCheck(config); anchorCheck(anchor, config);
  fields(proof, ['body','signature']); const b = proof.body;
  fields(b, ['version','deployment','epoch','key_epoch','config_hash','challenge','anchor_sequence','anchor_hash','sequence','record_hash','authorizes_execution']);
  checkSignature(b, proof.signature, publicKey, CHECKPOINT);
  ensure(b.version === 1 && b.authorizes_execution === false && id(challenge) && b.challenge === challenge &&
    b.deployment === config.deployment && b.epoch === config.epoch && b.key_epoch === config.key_epoch &&
    b.config_hash === configurationHash(config, publicKey) && b.anchor_sequence === anchor.sequence && b.anchor_hash === anchor.record_hash &&
    integer(b.sequence) && b.sequence >= anchor.sequence && digest(b.record_hash) &&
    (b.sequence !== anchor.sequence || b.record_hash === anchor.record_hash), 'checkpoint');
  // Caller must durably retain this in independent protected custody BEFORE use.
  // Returning it does not establish that custody or authorize any operation.
  return { deployment: b.deployment, epoch: b.epoch, sequence: b.sequence, record_hash: b.record_hash };
}
