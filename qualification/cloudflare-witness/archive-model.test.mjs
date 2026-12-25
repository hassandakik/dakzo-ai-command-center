// Offline model only. No network, real keys, credential inputs or dispatch.
import test from 'node:test';
import assert from 'node:assert/strict';
import { createCipheriv, createDecipheriv, randomBytes, createHash } from 'node:crypto';
import { canonical } from '../g02/authority.mjs';
import { checkArchiveCopy } from './b2-readback.mjs';

const key = randomBytes(32);
const now = 1800000000000;
const hash = bytes => createHash('sha256').update(bytes).digest('hex');
const context = (sequence,epoch=1) => canonical({deployment:'fixture',epoch,sequence});
function encode(sequence, plain) {
  const iv = randomBytes(12);
  const cipher = createCipheriv('aes-256-gcm',key,iv);
  cipher.setAAD(context(sequence));
  const encrypted = Buffer.concat([cipher.update(plain),cipher.final()]);
  return Buffer.concat([iv,cipher.getAuthTag(),encrypted]);
}
function decode(sequence, bytes, epoch=1) {
  const cipher = createDecipheriv('aes-256-gcm',key,bytes.subarray(0,12));
  cipher.setAAD(context(sequence,epoch));
  cipher.setAuthTag(bytes.subarray(12,28));
  return Buffer.concat([cipher.update(bytes.subarray(28)),cipher.final()]);
}
function fixture(used=0,limit=10000000) {
  const versions = [], pins = new Map();
  let uncertain = false;
  function append(plain, loseResponse=false) {
    assert(!uncertain,'unresolved upload');
    const n = pins.size + 1;
    const bytes = encode(n,plain);
    assert(bytes.length <= 1048576 && used + bytes.length <= limit,'cap');
    const identity = {accountId:'test',bucketId:'archive',fileId:String(n),
      fileName:'stop/'+String(n).padStart(16,'0')+'-'+hash(bytes)};
    const info = {...identity,contentLength:bytes.length,action:'upload',uploadTimestamp:now,
      fileRetention:{isClientAuthorizedToRead:true,value:{mode:'compliance',retainUntilTimestamp:now+60000}}};
    uncertain = true;
    versions.push({bytes,info});
    used += bytes.length;
    assert(!loseResponse,'lost response');
    pins.set(n,canonical({...identity,length:bytes.length,sha256:hash(bytes),requiredUntil:now+50000}));
    uncertain = false;
  }
  // A complete synthetic list of versions, including hide markers.
  function inspect(count,local=count) {
    assert(Number.isSafeInteger(count) && count>0 && count<=10000,'missing floor');
    const found = new Set();
    for(const {info,bytes} of versions) {
      assert.equal(info.action,'upload','hidden or unfinished version');
      const match = /^stop\/(\d{16})-([a-f0-9]{64})$/.exec(info.fileName);
      assert(match,'unexpected name');
      const n = Number(match[1]);
      assert(n>0 && n<=count && n<=local,'unreconciled sequence');
      assert(!found.has(n),'duplicate version');
      assert(pins.has(n),'missing pin');
      checkArchiveCopy(pins.get(n),canonical(info),bytes,now);
      decode(n,bytes);
      found.add(n);
    }
    assert.equal(found.size,count,'gap');
    assert(!uncertain && pins.size===count && local===count,'uncertain history');
    return {latestProven:false,authorizes_execution:false};
  }
  return {append,inspect,versions};
}
const record = Buffer.from('fixture entry');
test('encrypted records bind epoch and sequence',()=>{
  const bytes=encode(1,record);
  assert.deepEqual(decode(1,bytes),record);
  assert.throws(()=>decode(2,bytes));
  assert.throws(()=>decode(1,bytes,2));
  bytes[28]^=1;
  assert.throws(()=>decode(1,bytes));
});
test('complete inventory can never approve recovery',()=>{
  const f=fixture(); f.append(record); f.append(record);
  f.versions.reverse();
  assert.deepEqual(f.inspect(2),{latestProven:false,authorizes_execution:false});
  assert.throws(()=>f.inspect(0),/floor/);
  assert.throws(()=>f.inspect(1),/unreconciled/);
  assert.throws(()=>f.inspect(2,1),/unreconciled/);
});
test('hidden, duplicated, missing and tampered versions deny',()=>{
  for(const change of [v=>v[1].info.action='hide',v=>v.push(v[0]),v=>v.shift(),
    v=>v[0].bytes[0]^=1,v=>v[1].info.fileRetention.value.mode='governance']) {
    const f=fixture(); f.append(record); f.append(record);
    change(f.versions);
    assert.throws(()=>f.inspect(2));
  }
});
test('ambiguous write never retries or replays',()=>{
  const f=fixture();
  assert.throws(()=>f.append(record,true),/lost/);
  assert.throws(()=>f.append(record),/unresolved/);
  assert.throws(()=>f.inspect(1),/missing pin/);
  assert.equal(f.versions.length,1);
});
test('trial and proposed archive caps include encryption overhead',()=>{
  for(const cap of [10000000,5000000000]) {
    const f=fixture(cap-record.length-27,cap);
    assert.throws(()=>f.append(record),/cap/);
    assert.equal(f.versions.length,0);
  }
});
