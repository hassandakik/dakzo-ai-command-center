import test from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { checkArchiveCopy } from './b2-readback.mjs';

const json = x => Buffer.from(JSON.stringify(x));
const data = Buffer.from('synthetic encrypted archive');
const hash = createHash('sha256').update(data).digest('hex');
const now = 1800000000000;
const expected = {
  accountId:'account', bucketId:'bucket', fileId:'4_z_123', fileName:'stop/'+hash,
  sha256:hash, requiredUntil:now+90000, length:data.length
};
const retention = {mode:'compliance', retainUntilTimestamp:expected.requiredUntil};
const info = {
  accountId:'account', bucketId:'bucket', fileId:'4_z_123', fileName:expected.fileName,
  action:'upload', uploadTimestamp:now-1, contentLength:data.length,
  fileRetention:{isClientAuthorizedToRead:true,value:retention}
};
const run = (patch={},bytes=data,pin=expected,at=now) =>
  checkArchiveCopy(json(pin),json({...info,...patch}),bytes,at);

test('matching retained version has no authority or freshness claim',()=>{
  assert.deepEqual(run(),{copyMatches:true,latestProven:false,authorizes_execution:false});
});
test('same name with replaced version, different bucket or wrong action fails',()=>{
  for(const key of ['accountId','bucketId','fileId','fileName','action'])
    assert.throws(()=>run({[key]:'other'}));
});
test('deny governance, hidden settings, legal hold alone and missing retention',()=>{
  for(const fileRetention of [null,{}, {isClientAuthorizedToRead:false,value:retention},
    {isClientAuthorizedToRead:true,value:null},
    {isClientAuthorizedToRead:true,value:{...retention,mode:'governance'}}])
    assert.throws(()=>run({fileRetention,legalHold:{value:'on'}}));
});
test('reject insufficient retention, expired window, future upload and bad clock',()=>{
  for(const until of [now,expected.requiredUntil-1,null,'1900000000000'])
    assert.throws(()=>run({fileRetention:{isClientAuthorizedToRead:true,
      value:{...retention,retainUntilTimestamp:until}}}));
  assert.throws(()=>run({uploadTimestamp:now+1}));
  for(const at of [expected.requiredUntil,NaN,-1,0]) assert.throws(()=>run({},data,expected,at));
});
test('validate actual downloaded bytes, length and independently pinned digest',()=>{
  assert.throws(()=>run({},Buffer.alloc(data.length)));
  assert.throws(()=>run({contentLength:1}));
  assert.throws(()=>run({},data,{...expected,sha256:'0'.repeat(64)}));
  assert.throws(()=>run({},Buffer.alloc(1048577)));
});
test('reject duplicate metadata keys and malformed expectations',()=>{
  const duplicate = Buffer.from('{"action":"hide",'+JSON.stringify(info).slice(1));
  assert.throws(()=>checkArchiveCopy(json(expected),duplicate,data,now));
  assert.throws(()=>run({},data,{...expected,fileId:''}));
  assert.throws(()=>run({},data,{...expected,requiredUntil:null}));
});
