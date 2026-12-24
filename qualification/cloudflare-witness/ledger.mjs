// Offline bootstrap candidate. No HTTP exposure, real enrollment, gate admission
// or protected-storage claim. Cloudflare/OS boundary qualification remains required.
import { createHash, createPublicKey, randomBytes, sign, verify } from 'node:crypto';
import { canonical, parseStrict } from '../g02/authority.mjs';

const ZERO = '0'.repeat(64);
const COMMAND = Buffer.from('DAKZO/BOOTSTRAP-CANDIDATE/COMMAND/v1\0');
const RECEIPT = Buffer.from('DAKZO/BOOTSTRAP-CANDIDATE/RECEIPT/v1\0');
const CHECKPOINT = Buffer.from('DAKZO/BOOTSTRAP-CANDIDATE/CHECKPOINT/v1\0');
const LOOKUP = Buffer.from('DAKZO/BOOTSTRAP-CANDIDATE/LOOKUP/v1\0');
const READBACK = Buffer.from('DAKZO/BOOTSTRAP-CANDIDATE/READBACK/v1\0');
const GENESIS = Buffer.from('DAKZO/BOOTSTRAP-CANDIDATE/GENESIS/v1\0');
const PAGE = 16, VERIFY_BYTES = 8 * 1024 * 1024;
const SAFETY_RECORDS = 3, SAFETY_BYTES = SAFETY_RECORDS * 16384;
// Reserve one maximum-sized record per existing safety kind. This is an
// admission limit, not a new event schema or emergency-stop authority.
function safetyKind(body) {
  if (body.kind === 'REVOKE') return 'REVOKE';
  return body.kind === 'EVENT' && ['STOP','UNKNOWN'].includes(body.payload?.event_kind)
    ? body.payload.event_kind : null;
}
function reserveRequired(sequence, bytes, maxRecords) {
  return sequence > Math.max(0, maxRecords - SAFETY_RECORDS) || bytes > VERIFY_BYTES - SAFETY_BYTES;
}
// Only the fields covered by the authenticated record format may be materialized.
// Extra storage columns must not evade byte bounds or enter a signed readback.
const STATE_COLUMNS = 'singleton, config_hash, sequence, head';
const REGISTRY_COLUMNS = 'id, public_key, role, key_epoch, expires_ms, eligibility_sha256, revoked';
const CONSUMPTION_COLUMNS = 'approval_id, sequence';
const ENTRY_COLUMNS = 'sequence, request_id, issuer, nonce, request_hash, previous_hash, record_hash, envelope';
const ensure = (ok, error) => { if (!ok) throw Error(error); };
const integer = n => Number.isSafeInteger(n) && n >= 0;
const id = s => typeof s === 'string' && /^[A-Za-z0-9_-]{1,96}$/.test(s);
const digest = s => typeof s === 'string' && /^[0-9a-f]{64}$/.test(s);
const hash = b => createHash('sha256').update(b).digest('hex');
// Inspect the actual Buffer view, not caller-overridable length or valueOf.
// Copy only after bounding the intrinsic size and before any caller callback.
function snapshotRequest(bytes, max) {
  ensure(Buffer.isBuffer(bytes) && ArrayBuffer.isView(bytes), 'request size');
  const typedArray = Object.getPrototypeOf(Uint8Array.prototype);
  const get = name => Object.getOwnPropertyDescriptor(typedArray, name).get.call(bytes);
  const size = get('byteLength');
  ensure(size <= max, 'request size');
  return Buffer.from(new Uint8Array(get('buffer'), get('byteOffset'), size));
}
function fields(v, names) {
  ensure(v && typeof v === 'object' && !Array.isArray(v) &&
    Object.keys(v).length === names.length && names.every(k => Object.hasOwn(v, k)), 'fields');
}
// Bound reusable public-key parsing only. Signature checks, authorization,
// revocation and all database reads still run on every replay.
const parsedKeys = new Map();
function key(pem) {
  ensure(typeof pem === 'string' && pem.length <= 1024 && pem.startsWith('-----BEGIN PUBLIC KEY-----'), 'public key');
  if (parsedKeys.has(pem)) return parsedKeys.get(pem);
  const k = createPublicKey(pem);
  ensure(k.asymmetricKeyType === 'ed25519', 'key algorithm');
  if (parsedKeys.size >= 128) parsedKeys.delete(parsedKeys.keys().next().value);
  parsedKeys.set(pem,k);
  return k;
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
    (a.sequence === 0) === (a.record_hash === ZERO), 'anchor scope');
}
const signed = (body, signer, domain) => ({ body, signature: sign(null, Buffer.concat([domain, canonical(body)]), signer).toString('base64') });

function receiptKey(config, signer) {
  configCheck(config); ensure(signer?.asymmetricKeyType === 'ed25519' && signer.type === 'private', 'receipt key');
  const publicKey = createPublicKey(signer).export({ type: 'spki', format: 'pem' });
  ensure(![keyId(config.owner.key), keyId(config.reviewer.key)].includes(keyId(publicKey)), 'independent authority');
  return publicKey;
}

// Explicit OFFLINE ceremony primitive, not an enrollment permission. The future
// protected installer must independently establish fresh deployment eligibility;
// an empty/replaced database alone cannot prove that no earlier history existed.
export function initializeLedger(storage, config, signer, ceremony) {
  // Bind configuration hashing and root signature checks to the same owned
  // snapshot before inspecting caller-supplied ceremony fields.
  config = parseStrict(canonical(config));
  const publicKey = receiptKey(config, signer), configHash = configurationHash(config, publicKey);
  // Verify and persist one owned canonical snapshot, not the caller's object.
  const genesisBytes = canonical(ceremony);
  ensure(genesisBytes.length <= 4096, 'genesis integrity');
  ceremony = parseStrict(genesisBytes);
  fields(ceremony, ['body','signatures']);
  fields(ceremony.body, ['version','config_hash','nonce','purpose']);
  ensure(ceremony.body.version === 1 && ceremony.body.config_hash === configHash && id(ceremony.body.nonce) &&
    ceremony.body.purpose === 'OFFLINE_CANDIDATE_GENESIS', 'genesis binding');
  ensure(Array.isArray(ceremony.signatures) && ceremony.signatures.length === 2, 'genesis authority');
  for (const role of ['owner','reviewer']) {
    const signature = ceremony.signatures.find(s => s.id === config[role].id);
    fields(signature, ['id','signature']); checkSignature(ceremony.body, signature.signature, config[role].key, GENESIS);
  }
  storage.transactionSync(() => {
    const rows = (sql, ...args) => Array.from(storage.sql.exec(sql, ...args));
    ensure(rows("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'").length === 0, 'genesis requires new empty storage; recovery is separate');
    rows('CREATE TABLE state (singleton INTEGER PRIMARY KEY CHECK(singleton=1), config_hash TEXT NOT NULL, sequence INTEGER NOT NULL, head TEXT NOT NULL)');
    rows('CREATE TABLE registry (id TEXT PRIMARY KEY, public_key TEXT NOT NULL UNIQUE, role TEXT NOT NULL, key_epoch INTEGER NOT NULL, expires_ms INTEGER NOT NULL, eligibility_sha256 TEXT NOT NULL, revoked INTEGER NOT NULL)');
    rows('CREATE TABLE entries (sequence INTEGER PRIMARY KEY, request_id TEXT NOT NULL UNIQUE, issuer TEXT NOT NULL, nonce TEXT NOT NULL, request_hash TEXT NOT NULL, previous_hash TEXT NOT NULL, record_hash TEXT NOT NULL, envelope TEXT NOT NULL, UNIQUE(issuer, nonce))');
    rows('CREATE TABLE consumptions (approval_id TEXT PRIMARY KEY, sequence INTEGER NOT NULL)');
    rows('CREATE TABLE genesis (singleton INTEGER PRIMARY KEY CHECK(singleton=1), envelope TEXT NOT NULL)');
    rows('INSERT INTO genesis VALUES (1, ?)', genesisBytes.toString('utf8'));
    rows('INSERT INTO state VALUES (1, ?, 0, ?)', configHash, ZERO);
    // Confirm the exact initialized state before committing. A storage adapter
    // can silently ignore a write; a partial ceremony must not strand storage.
    const persisted = rows('SELECT singleton, envelope FROM genesis LIMIT 2');
    ensure(persisted.length === 1 && persisted[0].singleton === 1 &&
      persisted[0].envelope === genesisBytes.toString('utf8'), 'genesis readback');
    const initial = rows(`SELECT ${STATE_COLUMNS} FROM state LIMIT 2`);
    ensure(initial.length === 1 && initial[0].singleton === 1 &&
      initial[0].config_hash === configHash && initial[0].sequence === 0 &&
      initial[0].head === ZERO, 'genesis readback');
    for (const table of ['entries', 'registry', 'consumptions']) {
      ensure(rows(`SELECT 1 AS unexpected FROM ${table} LIMIT 1`).length === 0, 'genesis readback');
    }
  });
}

// Reconstruct from verified envelopes only. No persisted cache or implicit rearm.
const flows = new WeakMap();
function transition(flow, body) {
  if (body.kind !== 'EVENT') return;
  const {event_kind:kind, intent_sha256:intent} = body.payload;
  if (kind === 'STOP') { flow.stopped = true; return; }
  if (kind !== 'UNKNOWN') {
    ensure(!flow.stopped, 'stop latched');
    const previous = flow.intents.get(intent);
    ensure(kind === 'PREPARED' ? previous === undefined :
      kind === 'SENT' ? previous === 'PREPARED' :
      kind === 'CONFIRMED' && previous === 'SENT', 'intent order');
  }
  flow.intents.set(intent, kind);
}

export class Ledger {
  constructor(storage, config, signer) {
    config = parseStrict(canonical(config));
    const publicKey = receiptKey(config, signer);
    this.storage = storage; this.config = config; this.signer = signer;
    this.receiptKeyId = keyId(publicKey);
    this.configHash = configurationHash(this.config, publicKey);
    storage.transactionSync(() => {
      ensure(this.state().config_hash === this.configHash, 'configuration changed; reviewed migration required');
      this.integrity();
    });
  }
  rows(sql, ...args) { return Array.from(this.storage.sql.exec(sql, ...args)); }
  boundedTable(table) {
    const shapes = {
      state: {text:{config_hash:64,head:64},integers:['singleton','sequence']},
      entries: {text:{request_id:96,issuer:96,nonce:96,request_hash:64,previous_hash:64,record_hash:64,envelope:16384},integers:['sequence']},
      registry: {text:{id:96,public_key:1024,role:16,eligibility_sha256:64},integers:['key_epoch','expires_ms','revoked']},
      consumptions: {text:{approval_id:96},integers:['sequence']},
    };
    const shape = shapes[table]; ensure(shape, 'table');
    // Table/column identifiers come exclusively from the constant schema above.
    const invalid = [...Object.entries(shape.text).map(([column, max]) =>
      `(typeof(${column})<>'text' OR length(CAST(${column} AS BLOB))>${max})`),
    ...shape.integers.map(column => `typeof(${column})<>'integer'`)];
    ensure(this.rows(`SELECT 1 AS invalid FROM ${table} WHERE ${invalid.join(' OR ')} LIMIT 1`).length === 0, 'ledger integrity: field bounds');
  }
  state() {
    this.boundedTable('state');
    const rows = this.rows(`SELECT ${STATE_COLUMNS} FROM state LIMIT 2`);
    ensure(rows.length === 1 && rows[0].singleton === 1, 'state integrity; recovery required');
    return rows[0];
  }
  registry(id, derived) { return derived ? derived.registry.get(id) : this.rows(`SELECT ${REGISTRY_COLUMNS} FROM registry WHERE id=?`, id)[0]; }
  authorize(e, now, derived) {
    const { body: b, signatures } = e;
    ensure(Array.isArray(signatures) && signatures.length > 0 && signatures.length <= 2, 'authority');
    for (const s of signatures) { fields(s, ['id','signature']); ensure(id(s.id), 'authority'); }
    ensure(new Set(signatures.map(s => s.id)).size === signatures.length, 'authority');
    if (b.kind === 'ENROLL' || b.kind === 'REVOKE') {
      ensure(signatures.length === 2 && b.issuer === this.config.owner.id && b.issuer_key_epoch === this.config.epoch, 'authority');
      for (const role of ['owner','reviewer']) {
        const root = this.config[role], signature = signatures.find(s => s.id === root.id);
        ensure(signature, 'authority'); checkSignature(b, signature.signature, root.key, COMMAND);
      }
    } else {
      ensure(b.kind === 'EVENT' && signatures.length === 1 && signatures[0].id === b.issuer, 'authority');
      const row = this.registry(b.issuer, derived);
      ensure(row && !row.revoked && row.role === 'writer' && b.issuer_key_epoch === row.key_epoch && now < row.expires_ms && b.expires_ms <= row.expires_ms, 'authority');
      checkSignature(b, signatures[0].signature, row.public_key, COMMAND);
    }
  }
  mutate(b, now, sequence, derived) {
    const p = b.payload;
    if (b.kind === 'ENROLL') {
      fields(p, ['id','public_key','role','key_epoch','expires_ms','eligibility_sha256']);
      ensure(id(p.id) && ![this.config.owner.id, this.config.reviewer.id].includes(p.id) &&
        ['writer','reader','reviewer'].includes(p.role) && integer(p.key_epoch) && p.key_epoch > 0 &&
        integer(p.expires_ms) && p.expires_ms > now && p.expires_ms - now <= 366 * 86400000 && digest(p.eligibility_sha256), 'enrollment');
      const normalized = keyId(p.public_key);
      ensure(![keyId(this.config.owner.key), keyId(this.config.reviewer.key), this.receiptKeyId].includes(normalized), 'independent authority');
      const prior = this.registry(p.id, derived);
      ensure(p.key_epoch === (prior ? prior.key_epoch + 1 : 1), 'registry epoch');
      if (derived) {
        // Replay reconstructs this reverse index from signed history only. Keep
        // revoked keys reserved; a replacement for the same id frees its old key.
        const holder = derived.keyOwners.get(normalized);
        ensure(holder === undefined || holder === p.id, 'duplicate authority key');
        if (prior) {
          const oldKey = keyId(prior.public_key);
          ensure(derived.keyOwners.get(oldKey) === p.id, 'derived key ownership');
          if (oldKey !== normalized) derived.keyOwners.delete(oldKey);
        }
        derived.keyOwners.set(normalized, p.id);
        derived.registry.set(p.id, {...p, revoked:0});
        return;
      }
      const duplicates = this.rows('SELECT public_key FROM registry WHERE id<>?', p.id);
      ensure(!duplicates.some(row => keyId(row.public_key) === normalized), 'duplicate authority key');
      this.rows('INSERT INTO registry VALUES (?, ?, ?, ?, ?, ?, 0) ON CONFLICT(id) DO UPDATE SET public_key=excluded.public_key, role=excluded.role, key_epoch=excluded.key_epoch, expires_ms=excluded.expires_ms, eligibility_sha256=excluded.eligibility_sha256, revoked=0',
        p.id, p.public_key, p.role, p.key_epoch, p.expires_ms, p.eligibility_sha256);
    } else if (b.kind === 'REVOKE') {
      fields(p, ['id','key_epoch']); ensure(id(p.id) && integer(p.key_epoch), 'revocation');
      const prior = this.registry(p.id, derived);
      ensure(prior && prior.key_epoch === p.key_epoch && !prior.revoked, 'registry epoch');
      if (derived) { derived.registry.set(p.id, {...prior, revoked:1}); return; }
      this.rows('UPDATE registry SET revoked=1 WHERE id=?', p.id);
    } else {
      fields(p, ['event_kind','intent_sha256','evidence_sha256','approval_id']);
      ensure(['PREPARED','SENT','CONFIRMED','UNKNOWN','STOP'].includes(p.event_kind) && digest(p.intent_sha256) && digest(p.evidence_sha256), 'event');
      // A consumption record is NOT validation of an owner grant or external effect.
      ensure(p.event_kind === 'PREPARED' ? id(p.approval_id) : p.approval_id === null, 'approval binding');
      if (p.approval_id !== null) {
        if (derived) { ensure(!derived.consumptions.has(p.approval_id), 'approval replay'); derived.consumptions.set(p.approval_id, sequence); return; }
        ensure(!this.rows('SELECT sequence FROM consumptions WHERE approval_id=?', p.approval_id).length, 'approval replay');
        this.rows('INSERT INTO consumptions VALUES (?, ?)', p.approval_id, sequence);
      }
    }
  }
  request(bytes, now) {
    return this.#validateRequest(parseStrict(snapshotRequest(bytes, 16384)), now);
  }
  #validateRequest(e, now) {
    fields(e, ['body','signatures']); const b = e.body;
    fields(b, ['version','deployment','epoch','request_id','nonce','issuer','issuer_key_epoch','issued_ms','expires_ms','expected_seq','expected_hash','kind','payload']);
    ensure(b.version === 1 && b.deployment === this.config.deployment && b.epoch === this.config.epoch, 'scope');
    ensure(id(b.request_id) && id(b.nonce) && id(b.issuer) && integer(b.expected_seq) && digest(b.expected_hash), 'request');
    ensure(integer(now) && integer(b.issued_ms) && integer(b.expires_ms) && b.issued_ms <= now && now < b.expires_ms && b.expires_ms - b.issued_ms <= 300000, 'validity');
    ensure(integer(b.issuer_key_epoch) && b.issuer_key_epoch > 0, 'authority');
    return e;
  }
  async append(bytes, clock) {
    // Own the exact bytes before calling the clock or crossing a durability wait.
    bytes = snapshotRequest(bytes, 16384);
    ensure(typeof clock === 'function', 'trusted clock required');
    const e = this.request(bytes, clock()), b = e.body;
    const requestHash = hash(bytes);
    const row = this.storage.transactionSync(() => {
      const verified = this.integrity();
      const now = clock(); this.request(bytes, now);
      this.authorize(e, now); // Recheck against current registry inside the same transaction.
      // Preserve signed-time mutation and deterministic replay, but never admit an
      // enrollment whose target has already expired on the live transaction clock.
      if (b.kind === 'ENROLL') ensure(integer(b.payload?.expires_ms) && now < b.payload.expires_ms, 'enrollment target expired');
      const prior = this.rows(`SELECT ${ENTRY_COLUMNS} FROM entries WHERE request_id=?`, b.request_id)[0];
      if (prior) { ensure(prior.request_hash === requestHash, 'request conflict'); return prior; }
      ensure(verified.verified_bytes + bytes.length <= VERIFY_BYTES, 'verification byte budget');
      const s = this.state(); ensure(s.config_hash === this.configHash, 'configuration');
      ensure(s.sequence === b.expected_seq && s.head === b.expected_hash, 'head conflict');
      ensure(s.sequence < this.config.max_records, 'record budget');
      const nextBytes = verified.verified_bytes + bytes.length;
      if (reserveRequired(s.sequence + 1, nextBytes, this.config.max_records)) {
        const kind = safetyKind(b);
        ensure(kind, s.sequence + 1 > Math.max(0, this.config.max_records - SAFETY_RECORDS)
          ? 'record budget: safety reserve' : 'verification byte budget: safety reserve');
        ensure(!verified.reserved_safety.includes(kind), 'safety reserve exhausted for record kind');
      }
      ensure(!this.rows('SELECT sequence FROM entries WHERE issuer=? AND nonce=?', b.issuer, b.nonce).length, 'nonce replay');
      const sequence = s.sequence + 1, envelope = bytes.toString('utf8');
      const recordHash = hash(canonical({ sequence, previous_hash: s.head, envelope }));
      this.mutate(b, b.issued_ms, sequence);
      transition(flows.get(verified), b);
      this.rows('INSERT INTO entries VALUES (?, ?, ?, ?, ?, ?, ?, ?)', sequence, b.request_id, b.issuer, b.nonce, requestHash, s.head, recordHash, envelope);
      this.rows('UPDATE state SET sequence=?, head=? WHERE singleton=1 AND sequence=? AND head=?', sequence, recordHash, s.sequence, s.head);
      // An adapter/SQL write can silently do nothing instead of throwing.
      // Authenticate the actual resulting history before committing, so an
      // incomplete mutation cannot permanently invalidate the earlier tip.
      const committed = this.integrity();
      ensure(committed.sequence === sequence && committed.head === recordHash, 'ledger integrity: append readback');
      const inserted = this.rows(`SELECT ${ENTRY_COLUMNS} FROM entries WHERE sequence=?`, sequence)[0];
      ensure(inserted?.request_hash === requestHash && inserted.record_hash === recordHash, 'ledger integrity: append readback');
      return inserted;
    });
    await this.storage.sync(); // Never return a signed receipt before the storage barrier.
    this.storage.transactionSync(() => {
      this.integrity(); const now = clock(); this.request(bytes, now); this.authorize(e, now);
      ensure(this.rows('SELECT record_hash FROM entries WHERE sequence=?', row.sequence)[0]?.record_hash === row.record_hash, 'ledger integrity');
      if (b.kind === 'ENROLL') {
        const target = this.registry(b.payload.id);
        ensure(target && target.revoked === 0 && target.key_epoch === b.payload.key_epoch &&
          now < target.expires_ms, 'enrollment target no longer current');
      }
    });
    return signed({ version: 1, deployment: this.config.deployment, epoch: this.config.epoch,
      key_epoch: this.config.key_epoch, config_hash: this.configHash, sequence: row.sequence,
      previous_hash: row.previous_hash, record_hash: row.record_hash, request_hash: row.request_hash,
      authorizes_execution: false }, this.signer, RECEIPT);
  }
  records(after, limit) {
    ensure(integer(after) && integer(limit) && limit > 0 && limit <= 100, 'page bounds');
    this.boundedTable('entries');
    return this.rows(`SELECT ${ENTRY_COLUMNS} FROM entries WHERE sequence>? ORDER BY sequence LIMIT ?`, after, limit);
  }
  integrity() {
    const snapshot = this.state();
    ensure(snapshot.config_hash === this.configHash, 'configuration');
    ensure(integer(snapshot.sequence) && snapshot.sequence <= this.config.max_records && digest(snapshot.head), 'ledger integrity');
    const genesisRows = this.rows('SELECT singleton, typeof(envelope) AS storage_type, length(CAST(envelope AS BLOB)) AS size FROM genesis LIMIT 2');
    ensure(genesisRows.length === 1 && genesisRows[0].singleton === 1 && genesisRows[0].storage_type === 'text' &&
      integer(genesisRows[0].size) && genesisRows[0].size <= 4096, 'genesis integrity');
    const genesis = parseStrict(Buffer.from(this.rows('SELECT envelope FROM genesis WHERE singleton=1')[0].envelope));
    fields(genesis, ['body','signatures']); fields(genesis.body, ['version','config_hash','nonce','purpose']);
    ensure(genesis.body.version === 1 && genesis.body.config_hash === this.configHash && id(genesis.body.nonce) &&
      genesis.body.purpose === 'OFFLINE_CANDIDATE_GENESIS' && Array.isArray(genesis.signatures) && genesis.signatures.length === 2, 'genesis integrity');
    for (const role of ['owner','reviewer']) {
      const signature = genesis.signatures.find(s => s.id === this.config[role].id);
      fields(signature, ['id','signature']); checkSignature(genesis.body, signature.signature, this.config[role].key, GENESIS);
    }
    for (const table of ['entries','registry','consumptions']) this.boundedTable(table);
    // Check sizes in SQL before materializing attacker-controlled envelopes.
    const sizes = this.rows('SELECT COUNT(*) AS n, COALESCE(SUM(length(CAST(envelope AS BLOB))),0) AS bytes, COALESCE(MAX(length(CAST(envelope AS BLOB))),0) AS largest FROM entries')[0];
    ensure(sizes.n === snapshot.sequence && sizes.largest <= 16384, 'ledger integrity');
    ensure(sizes.bytes <= VERIFY_BYTES, 'verification byte budget');
    const derived = {registry:new Map(), keyOwners:new Map(), consumptions:new Map()};
    const requests = new Set(), nonces = new Set();
    // Derive reserve use from authenticated history, not a mutable counter.
    // Existing histories are still verified under the original hard ceilings;
    // no retroactive denial, truncation or reset is permitted.
    const reservedSafety = new Set();
    const flow = {stopped:false, intents:new Map(), enrolledKeys:new Set()};
    let sequence = 0, previous = ZERO, replayedBytes = 0;
    while (sequence < snapshot.sequence) {
      const page = this.rows(`SELECT ${ENTRY_COLUMNS} FROM entries WHERE sequence>? ORDER BY sequence LIMIT ?`, sequence, PAGE);
      ensure(page.length > 0, 'ledger integrity');
      for (const row of page) {
        ensure(row.sequence === sequence + 1 && typeof row.envelope === 'string' && Buffer.byteLength(row.envelope) <= 16384 &&
          row.previous_hash === previous && row.request_hash === hash(Buffer.from(row.envelope)) &&
          row.record_hash === hash(canonical({sequence:row.sequence,previous_hash:row.previous_hash,envelope:row.envelope})), 'ledger integrity');
        const raw = Buffer.from(row.envelope), original = parseStrict(raw);
        const e = this.#validateRequest(original, original.body?.issued_ms), b = e.body;
        ensure(b.expected_seq === sequence && b.expected_hash === previous && b.request_id === row.request_id && b.issuer === row.issuer && b.nonce === row.nonce &&
          !requests.has(b.request_id) && !nonces.has(b.issuer + ':' + b.nonce), 'ledger integrity');
        this.authorize(e, b.issued_ms, derived);
        this.mutate(b, b.issued_ms, row.sequence, derived);
        if (b.kind === 'ENROLL') flow.enrolledKeys.add(keyId(b.payload.public_key));
        transition(flow, b);
        replayedBytes += raw.length;
        const kind = safetyKind(b);
        if (reserveRequired(row.sequence, replayedBytes, this.config.max_records)) {
          ensure(kind && !reservedSafety.has(kind), 'ledger integrity: safety reserve');
          reservedSafety.add(kind);
        }
        requests.add(b.request_id); nonces.add(b.issuer + ':' + b.nonce);
        sequence = row.sequence; previous = row.record_hash;
      }
    }
    ensure(sequence === snapshot.sequence && previous === snapshot.head, 'ledger integrity');
    const registrySize = this.rows('SELECT COUNT(*) AS n, COALESCE(MAX(length(public_key)),0) AS key_size FROM registry')[0];
    ensure(registrySize.n === derived.registry.size && registrySize.key_size <= 1024, 'derived state');
    const consumedSize = this.rows('SELECT COUNT(*) AS n FROM consumptions')[0];
    ensure(consumedSize.n === derived.consumptions.size, 'derived state');
    for (const row of this.rows(`SELECT ${REGISTRY_COLUMNS} FROM registry ORDER BY id`)) {
      ensure(derived.registry.has(row.id) && canonical(row).equals(canonical(derived.registry.get(row.id))), 'derived state');
    }
    for (const row of this.rows(`SELECT ${CONSUMPTION_COLUMNS} FROM consumptions ORDER BY approval_id`)) {
      ensure(derived.consumptions.get(row.approval_id) === row.sequence, 'derived state');
    }
    const result = {...snapshot, verified_bytes:sizes.bytes, reserved_safety:[...reservedSafety].sort()};
    flows.set(result, flow);
    return result;
  }
  beginStopComparison(pins) {
    return beginStopComparison(this.config, pins, (tip, keys) => {
      this.storage.transactionSync(() => {
        const current = this.integrity();
        ensure(current.sequence === tip.sequence && current.head === tip.record_hash,
          'ledger advanced or diverged during comparison');
        ensure(this.receiptKeyId === keyId(keys.witness), 'witness identity');
        const separate = new Set([keyId(keys.host), keyId(keys.custodian)]);
        // Derive every prior enrollment from authenticated replay. Revocation
        // or rotation cannot establish independent custody of an old key.
        for (const enrolled of flows.get(current).enrolledKeys) {
          ensure(!separate.has(enrolled), 'stop key overlaps enrolled role');
        }
      });
    });
  }
  async reconcile(bytes, clock) {
    // Bind the signed readback to the same bytes that were authenticated.
    bytes = snapshotRequest(bytes, 4096);
    ensure(typeof clock === 'function', 'trusted clock required');
    const query = parseStrict(bytes); fields(query, ['body','signature']); const b = query.body;
    fields(b, ['version','deployment','epoch','issuer','issuer_key_epoch','challenge','request_id','issued_ms','expires_ms','anchor']);
    ensure(b.version === 1 && b.deployment === this.config.deployment && b.epoch === this.config.epoch, 'scope');
    ensure(id(b.issuer) && id(b.challenge) && id(b.request_id), 'request');
    ensure(b.anchor, 'independent anchor required'); anchorCheck(b.anchor, this.config);
    const authenticate = () => {
      const snapshot = this.integrity();
      const now = clock();
      ensure(integer(now) && integer(b.issued_ms) && integer(b.expires_ms) && b.issued_ms <= now && now < b.expires_ms && b.expires_ms - b.issued_ms <= 300000, 'validity');
      const authority = this.rows(`SELECT ${REGISTRY_COLUMNS} FROM registry WHERE id=?`, b.issuer)[0];
      ensure(authority && !authority.revoked && ['writer','reader'].includes(authority.role) &&
        b.issuer_key_epoch === authority.key_epoch && now < authority.expires_ms && b.expires_ms <= authority.expires_ms, 'authority');
      checkSignature(b, query.signature, authority.public_key, LOOKUP);
      return {authority, snapshot};
    };
    const {authority, snapshot: initial} = authenticate();
    let record = this.rows(`SELECT ${ENTRY_COLUMNS} FROM entries WHERE request_id=?`, b.request_id)[0] ?? null;
    if (record) {
      ensure(typeof record.envelope === 'string' && Buffer.byteLength(record.envelope) <= 16384 &&
        record.request_hash === hash(Buffer.from(record.envelope)) &&
        record.record_hash === hash(canonical({sequence:record.sequence,previous_hash:record.previous_hash,envelope:record.envelope})), 'ledger integrity');
      const original = parseStrict(Buffer.from(record.envelope));
      ensure(original.body?.request_id === record.request_id && original.body?.issuer === record.issuer &&
        original.body?.nonce === record.nonce, 'ledger integrity');
      if (authority.role === 'writer' && record.issuer !== b.issuer) record = null;
    }
    // Bind the captured lookup to its authenticated tip even across storage
    // transaction boundaries. The checkpoint waits for durability before signing.
    // Link older records all the way through the retained anchor, not merely
    // their self-contained hashes. No independent anchor is replaced here.
    const checkpoint = await this.checkpoint(b.challenge, b.anchor, record?.sequence ?? b.anchor.sequence);
    const {authority:current, snapshot} = authenticate(); // Deny revocation, rotation or expiry during sync.
    ensure(current.role === authority.role && current.key_epoch === authority.key_epoch, 'authority changed');
    // The checkpoint's own final check precedes this outer async continuation.
    // Re-bind the captured tip to the freshly authenticated history before signing.
    const tip = checkpoint.body;
    ensure(tip.sequence === initial.sequence && tip.record_hash === initial.head,
      'history changed before checkpoint');
    const captured = tip.sequence === 0 ? ZERO : this.rows('SELECT record_hash FROM entries WHERE sequence=?', tip.sequence)[0]?.record_hash;
    ensure(snapshot.sequence >= tip.sequence && captured === tip.record_hash, 'rollback or fork before readback');
    if (record) ensure(record.sequence <= tip.sequence &&
      this.rows('SELECT record_hash FROM entries WHERE sequence=?', record.sequence)[0]?.record_hash === record.record_hash,
      'record diverged before readback');
    return signed({version:1,deployment:this.config.deployment,epoch:this.config.epoch,
      key_epoch:this.config.key_epoch,config_hash:this.configHash,challenge:b.challenge,
      request_hash:hash(bytes),status:record ? 'RECORDED' : 'NOT_FOUND_OR_NOT_VISIBLE',
      record,checkpoint,authorizes_execution:false,proves_external_outcome:false}, this.signer, READBACK);
  }
  async checkpoint(challenge, anchor, verifyFrom = anchor?.sequence) {
    ensure(anchor, 'independent anchor required');
    // Use one owned anchor for the continuity check and the signed proof.
    anchor = parseStrict(canonical(anchor));
    anchorCheck(anchor, this.config); ensure(id(challenge), 'challenge');
    ensure(integer(verifyFrom) && verifyFrom <= this.config.max_records, 'ledger integrity');
    const s = this.storage.transactionSync(() => {
      const snapshot = this.integrity();
      const at = anchor.sequence === 0 ? ZERO : this.rows('SELECT record_hash FROM entries WHERE sequence=?', anchor.sequence)[0]?.record_hash;
      ensure(snapshot.sequence >= anchor.sequence && at === anchor.record_hash, 'rollback or fork');
      return snapshot;
    });
    const body = { version: 1, deployment: this.config.deployment, epoch: this.config.epoch, key_epoch: this.config.key_epoch,
      config_hash: this.configHash, challenge, anchor_sequence: anchor.sequence, anchor_hash: anchor.record_hash,
      sequence: s.sequence, record_hash: s.head, authorizes_execution: false };
    await this.storage.sync();
    this.storage.transactionSync(() => {
      const current = this.integrity();
      const captured = s.sequence === 0 ? ZERO : this.rows('SELECT record_hash FROM entries WHERE sequence=?', s.sequence)[0]?.record_hash;
      ensure(current.sequence >= s.sequence && captured === s.head, 'rollback or fork during sync');
    });
    return signed(body, this.signer, CHECKPOINT);
  }
}

export function verifyCheckpoint(proof, challenge, anchor, config, publicKey) {
  ensure(anchor, 'independent anchor required');
  // Capture trusted comparison inputs before reading the supplied proof. Use
  // the same owned proof body for signature checking, validation and return.
  anchor = parseStrict(canonical(anchor));
  config = parseStrict(canonical(config));
  configCheck(config); anchorCheck(anchor, config);
  ensure(![keyId(config.owner.key), keyId(config.reviewer.key)].includes(keyId(publicKey)), 'independent authority');
  proof = parseStrict(canonical(proof));
  fields(proof, ['body','signature']); const b = proof.body;
  fields(b, ['version','deployment','epoch','key_epoch','config_hash','challenge','anchor_sequence','anchor_hash','sequence','record_hash','authorizes_execution']);
  checkSignature(b, proof.signature, publicKey, CHECKPOINT);
  ensure(b.version === 1 && b.authorizes_execution === false && id(challenge) && b.challenge === challenge &&
    b.deployment === config.deployment && b.epoch === config.epoch && b.key_epoch === config.key_epoch &&
    b.config_hash === configurationHash(config, publicKey) && b.anchor_sequence === anchor.sequence && b.anchor_hash === anchor.record_hash &&
    integer(b.sequence) && b.sequence >= anchor.sequence && b.sequence <= config.max_records && digest(b.record_hash) &&
    (b.sequence === 0) === (b.record_hash === ZERO) &&
    (b.sequence !== anchor.sequence || b.record_hash === anchor.record_hash), 'checkpoint');
  // Caller must durably retain this in independent protected custody BEFORE use.
  // Returning it does not establish that custody or authorize any operation.
  return { deployment: b.deployment, epoch: b.epoch, sequence: b.sequence, record_hash: b.record_hash };
}

// Offline comparison only. The caller must obtain independently enrolled pins
// and a live custodian whose register survives loss of both other copies.
// Matching statements do not prove key custody, quiescence or authorization.
const HOST_STOP = Buffer.from('DAKZO/STOP-COMPARISON/HOST/v1\0');
const CUSTODY_STOP = Buffer.from('DAKZO/STOP-COMPARISON/CUSTODIAN/v1\0');

function beginStopComparison(config, pins, checkRegistry) {
  config = parseStrict(canonical(config));
  pins = parseStrict(canonical(pins));
  configCheck(config);
  fields(pins, ['witness','host','custodian','host_epoch','custodian_epoch']);
  ensure([pins.host_epoch,pins.custodian_epoch].every(n => integer(n) && n > 0), 'pin epoch');
  const keys = [config.owner.key,config.reviewer.key,pins.witness,pins.host,pins.custodian];
  ensure(new Set(keys.map(keyId)).size === keys.length, 'distinct stop comparison keys');
  const challenge = randomBytes(32).toString('hex');
  const start = performance.now();
  const wall = Date.now();
  let spent = false;

  function checkTime() {
    const elapsed = performance.now() - start;
    const age = Date.now() - wall;
    ensure(elapsed >= 0 && elapsed < 30000 && age >= 0 && age < 30000, 'comparison expired');
  }
  function compare(proof, host, retained) {
    ensure(!spent, 'comparison spent');
    spent = true;
    checkTime();
    const [w, local, external] = parseStrict(canonical([proof,host,retained]));
    for (const [entry, pub, domain] of [
      [local,pins.host,HOST_STOP], [external,pins.custodian,CUSTODY_STOP]
    ]) {
      fields(entry,['body','signature']);
      fields(entry.body,['version','deployment','epoch','key_epoch','config_hash','sequence',
        'record_hash','challenge','host_epoch','custodian_epoch','stop_generation','incident',
        'journal_head','stopped','authorizes_execution']);
      checkSignature(entry.body,entry.signature,pub,domain);
    }
    ensure(canonical(local.body).equals(canonical(external.body)), 'stop history divergence');
    const b = external.body;
    ensure(b.version === 1 && b.challenge === challenge && b.stopped === true &&
      b.authorizes_execution === false && b.host_epoch === pins.host_epoch &&
      b.custodian_epoch === pins.custodian_epoch && b.key_epoch === config.key_epoch &&
      b.config_hash === configurationHash(config,pins.witness) &&
      integer(b.stop_generation) && b.stop_generation > 0 && id(b.incident) &&
      digest(b.journal_head) && b.journal_head !== ZERO &&
      integer(b.sequence) && b.sequence > 0 && b.record_hash !== ZERO, 'stop statement');
    const {deployment,epoch,sequence,record_hash} = b;
    const tip = verifyCheckpoint(w,challenge,{deployment,epoch,sequence,record_hash},config,pins.witness);
    ensure(tip.sequence === sequence && tip.record_hash === record_hash, 'witness divergence');
    checkRegistry(tip, pins);
    checkTime();
    return Object.freeze({matched:true,authorizes_execution:false});
  }
  return Object.freeze({challenge,compare});
}
