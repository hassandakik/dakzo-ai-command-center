// STOP-5 offline specification. All observations and approvals are synthetic.
// No exports, real authority, service access, dispatch path or latch release.
import { DatabaseSync } from 'node:sqlite';
import { spawnSync } from 'node:child_process';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, rmSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const context = {
  deployment: 'fixture', generation: 7, head: 'journal-A', policy: 'policy-A',
  ownerEpoch: 2, serviceEpoch: 5, witnessEpoch: 4,
};
const approval = { ...context, nonce: 'fixture-1', issued: 90, expires: 110 };
const observation = {
  ...context, now: 100, authenticated: true, current: true, auditHealthy: true,
  witnessHead: context.head, leases: 0, workers: 0, unknown: 0, stopped: true,
};
function fixture(t, grant=approval) {
  const dir = mkdtempSync(join(tmpdir(), 'dakzo-rearm-'));
  const handles = new Set();
  t.after(() => {
    for (const db of handles) db.close();
    rmSync(dir, {recursive:true, force:true});
  });
  // A separate file models a surviving custodian, not a real trust boundary.
  const registryPath=join(dir,'retained.db');
  const retained=new DatabaseSync(registryPath);
  handles.add(retained);
  retained.exec(`PRAGMA synchronous=FULL; PRAGMA busy_timeout=0;
    CREATE TABLE grants(binding TEXT PRIMARY KEY NOT NULL, spent INTEGER NOT NULL CHECK(spent IN (0,1)),
      nonce TEXT UNIQUE NOT NULL, deployment TEXT NOT NULL, generation INTEGER NOT NULL, UNIQUE(deployment,generation))`);
  retained.prepare('INSERT INTO grants VALUES(?,0,?,?,?)').run(JSON.stringify(grant),grant.nonce,grant.deployment,grant.generation);
  function open() {
    const db = new DatabaseSync(join(dir, 'synthetic.db'));
    handles.add(db);
    db.exec('PRAGMA synchronous=FULL; PRAGMA busy_timeout=0');
    db.retained=retained;
    return db;
  }
  const db = open();
  db.exec('CREATE TABLE spent(nonce TEXT PRIMARY KEY NOT NULL, deployment TEXT NOT NULL, generation INTEGER NOT NULL, UNIQUE(deployment,generation))');
  return {db, path:join(dir, "synthetic.db"), open, close(db) { db.close(); handles.delete(db); }};
}

// A receipt only records consumption. A stop after COMMIT must still dominate.
// Independent stop observation lives outside the journal writer lock.
function consume(db, request, observe, boundary = () => {}) {
  const a = Object.freeze({...request});
  const result = consumed => ({
    consumed, outcome:consumed ? 'SPENT_NOT_RESTARTED' : 'DENIED',
    dispatchAllowed:false, stopLatched:true
  });
  const retained=db.retained;
  const binding=JSON.stringify(Object.fromEntries(
    [...Object.keys(context),'nonce','issued','expires'].map(k=>[k,a[k]])));
  let last = -1;
  function check() {
    const s = observe();
    if (!Object.keys(context).every(k => Object.hasOwn(a,k) && a[k] === s[k]
          && (typeof context[k] === 'string' ? typeof a[k] === 'string' && a[k].length > 0
            : Number.isSafeInteger(a[k]) && a[k] >= 0))
        || s.authenticated !== true || s.current !== true || s.auditHealthy !== true
        || s.stopped !== true || s.witnessHead !== s.head
        || s.leases !== 0 || s.workers !== 0 || s.unknown !== 0
        || ![a.issued,a.expires,s.now].every(Number.isSafeInteger)
        // Synthetic ceiling in fixture ticks, not a production policy.
        || a.expires - a.issued > 30 || a.issued < 0 || s.now < last || s.now < a.issued || s.now >= a.expires
        || typeof a.nonce !== 'string' || !/^[a-z0-9-]{1,64}$/.test(a.nonce))
      throw new Error('denied');
    if (!retained?.isOpen || retained.isTransaction !== false ||
        retained.prepare('PRAGMA journal_mode').get().journal_mode !== 'delete' ||
        retained.prepare('PRAGMA synchronous').get().synchronous !== 2 ||
        retained.prepare('SELECT spent FROM grants WHERE binding=?').get(binding)?.spent !== Number(reserved))
      throw new Error('denied');
    last = s.now;
  }
  let writing = false, reserved = false;
  try {
    check();
    boundary('before-lock');
    db.exec('BEGIN IMMEDIATE');
    writing = true;
    boundary('locked');
    if (db.prepare('PRAGMA synchronous').get().synchronous !== 2) throw new Error('denied');
    check();
    db.prepare('INSERT INTO spent VALUES(?,?,?)').run(a.nonce,a.deployment,a.generation);
    boundary('before-commit');
    check();
    // Autocommit on the surviving store precedes the host's commit. Once
    // reserved, a crash or local rollback must never make the grant reusable.
    if (retained.prepare('UPDATE grants SET spent=1 WHERE binding=? AND spent=0').run(binding).changes!==1)
      throw new Error('denied');
    reserved=true;
    boundary('reserved');
    check();
    db.exec('COMMIT');
    writing = false;
    boundary('committed');
    check();
    return result(true);
  } catch (error) {
    if (writing) db.exec('ROLLBACK');
    if (error.message !== 'denied' && ![5,1555,2067].includes(error.errcode)) throw error;
    return result(reserved);
  }
}
const read = () => ({...observation});
const denied = {consumed:false, outcome:"DENIED", dispatchAllowed:false, stopLatched:true};
const spent = {...denied,consumed:true,outcome:"SPENT_NOT_RESTARTED"};
const count = db => db.prepare('SELECT count(*) AS n FROM spent').get().n;

test('all bindings are mandatory and must match', t => {
  const {db} = fixture(t);
  for (const key of Object.keys(context)) {
    const a = {...approval};
    delete a[key];
    assert.deepEqual(consume(db,a,read),denied);
    assert.deepEqual(consume(db,{...a,[key]:'stale'},read),denied);
  }
  assert.equal(count(db),0);
});
test('revocation, audit loss, divergence, clock errors and unresolved work deny', t => {
  const {db} = fixture(t);
  for (const patch of [{authenticated:false},{current:false},{auditHealthy:false},
    {witnessHead:'old'},{leases:1},{workers:1},{unknown:1},{stopped:false},
    {now:89},{now:110},{now:NaN}]) {
    assert.deepEqual(consume(db,approval,()=>({...read(),...patch})),denied);
  }
  for (const patch of [{nonce:''},{expires:undefined},{issued:-1}])
    assert.deepEqual(consume(db,{...approval,...patch},read),denied);
  assert.equal(count(db),0);
});
for (const phase of ['before-lock','locked','before-commit','committed']) {
  test('stop wins at '+phase, t => {
    const {db} = fixture(t);
    const state = read();
    assert.deepEqual(consume(db,approval,()=>state, at=>{
      if (at === phase) state.generation++;
    }),phase==='committed' ? spent : denied);
    assert.equal(count(db),Number(phase==='committed'));
  });
}
test('competing writer, alternate nonce and cross-generation replay cannot double spend', t=>{
  const {db,open} = fixture(t);
  const other = open();
  const result = consume(db,approval,read, at=>{
    if (at==='locked') assert.deepEqual(consume(other,approval,read),denied);
  });
  assert.deepEqual(result,spent);
  assert.deepEqual(consume(other,{...approval,nonce:'another'},read),denied);
  assert.deepEqual(consume(other,{...approval,generation:8},()=>({...read(),generation:8})),denied);
  assert.equal(count(db),1);
});
test('lost response after commit remains spent on reopen', t=>{
  const {db,open,close} = fixture(t);
  assert.throws(()=>consume(db,approval,read, at=>{
    if (at==='committed') throw new Error('lost response');
  }),/lost response/);
  close(db);
  const reopened = open();
  assert.equal(count(reopened),1);
  assert.deepEqual(consume(reopened,approval,read),denied);
});
test('expiry, clock rollback and revocation during consumption roll back the receipt', t=>{
  const {db} = fixture(t);
  for (const patch of [{now:110},{now:99},{current:false},{workers:1},{auditHealthy:false}]) {
    const state = read();
    assert.deepEqual(consume(db,approval,()=>state,at=>{
      if (at==='before-commit') Object.assign(state,patch);
    }),denied);
  }
  assert.equal(count(db),0);
});
for (const phase of ['before-commit','reserved','committed']) {
  test('abrupt writer exit at '+phase, t=>{
    const {db,path,open,close} = fixture(t);
    close(db);
    // Fixed synthetic inputs only. Exit without closing the database.
    const script = `
      const {DatabaseSync} = require('node:sqlite');
      const db = new DatabaseSync(process.argv[1]);
      db.exec('PRAGMA synchronous=FULL');
      db.retained=new DatabaseSync(process.argv[3]);
      db.retained.exec('PRAGMA synchronous=FULL');
      const context = ${JSON.stringify(context)};
      (${consume.toString()})(db,${JSON.stringify(approval)},()=>(
        ${JSON.stringify(observation)}
      ), at=>{if (at===process.argv[2]) process.exit(73)});
    `;
    const child = spawnSync(process.execPath,['--input-type=commonjs','-e',script,path,phase,join(path,'..','retained.db')],
      {timeout:5000,encoding:'utf8',env:{}});
    assert.equal(child.status,73,child.stderr);
    const reopened = open();
    assert.equal(count(reopened),Number(phase==='committed'));
    if (phase!=='before-commit') assert.deepEqual(consume(reopened,approval,read),denied);
  });
}

test('expiry after commit consumes the approval without restarting', t=>{
  const {db,open} = fixture(t);
  const state = read();
  const receipt = consume(db,approval,()=>state,at=>{
    if (at==='committed') state.now=approval.expires;
  });
  assert.equal(receipt.outcome,'SPENT_NOT_RESTARTED');
  assert.equal(receipt.consumed,true);
  assert.equal(receipt.dispatchAllowed,false);
  assert.equal(receipt.stopLatched,true);
  const other=open();
  assert.equal(count(other),1);
  assert.deepEqual(consume(other,{...approval,nonce:'replacement'},read),denied);
});
test('approval snapshot cannot be replaced after initial verification', t=>{
  const {db} = fixture(t);
  const request = {...approval};
  const result = consume(db,request,read,at=>{
    if (at==='before-lock') request.nonce='changed';
  });
  assert.equal(result.consumed,true);
  assert.equal(db.prepare('SELECT nonce FROM spent').get().nonce,approval.nonce);
});
test('weak durability on any writer fails before consumption', t=>{
  const {db,open}=fixture(t);
  for (const writer of [db,open()]) {
    assert.equal(writer.prepare('PRAGMA synchronous').get().synchronous,2);
    writer.exec('PRAGMA synchronous=OFF');
    assert.deepEqual(consume(writer,approval,read),denied);
    assert.equal(count(writer),0);
  }
});
test('reject unbounded approval before reserving database and recheck inside lock', t=>{
  const {db}=fixture(t);
  const phases=[];
  assert.deepEqual(consume(db,{...approval,expires:4e12},read,p=>phases.push(p)),denied);
  assert.deepEqual(phases,[]);
  const state=read();
  assert.deepEqual(consume(db,approval,()=>state,p=>{
    phases.push(p);
    if(p==='locked') state.current=false;
  }),denied);
  assert.deepEqual(phases,['before-lock','locked']);
  assert.equal(count(db),0);
});

test('restoring the host snapshot cannot spend the same approval twice', t=>{
  const {db,path,open,close}=fixture(t);
  const snapshot=readFileSync(path);
  assert.deepEqual(consume(db,approval,read),spent);
  close(db);
  writeFileSync(path,snapshot);
  const restored=open();
  assert.equal(count(restored),0);
  assert.deepEqual(consume(restored,approval,read),denied);
  assert.equal(count(restored),0);
});

test('matching forged caller state and request cannot replace pinned authority',t=>{
  const {db}=fixture(t);
  for(const patch of [{deployment:'other'},{ownerEpoch:3},{policy:'other'},{generation:8},{head:'other'},{nonce:'other'}])
    assert.deepEqual(consume(db,{...approval,...patch},()=>({...read(),...patch})),denied);
  assert.equal(count(db),0);
});

test('custodian unavailable, unsafe, or inside a transaction denies before reservation',t=>{
  const {db}=fixture(t);
  const r=db.retained;
  for(const [unsafe,restore] of [['BEGIN','ROLLBACK'],['PRAGMA synchronous=OFF','PRAGMA synchronous=FULL'],
    ['PRAGMA journal_mode=MEMORY','PRAGMA journal_mode=DELETE']]){
    r.exec(unsafe);
    assert.deepEqual(consume(db,approval,read),denied);
    r.exec(restore);
  }
  assert.equal(r.prepare('SELECT spent FROM grants').get().spent,0);
  db.retained=undefined;
  assert.deepEqual(consume(db,approval,read),denied);
  assert.equal(count(db),0);
});
test('stop in the two-store commit gap burns the grant and leaves the host locked',t=>{
  const {db,open}=fixture(t);
  const state=read();
  assert.deepEqual(consume(db,approval,()=>state,phase=>{
    if(phase==='reserved') state.workers++;
  }),spent);
  assert.equal(count(db),0);
  assert.deepEqual(consume(open(),approval,read),denied);
  assert.equal(db.retained.prepare('SELECT spent FROM grants').get().spent,1);
});
test('even an enrolled approval with excessive lifetime is denied',t=>{
  const grant={...approval,expires:121};
  const {db}=fixture(t,grant);
  assert.deepEqual(consume(db,grant,read),denied);
  assert.equal(count(db),0);
});
