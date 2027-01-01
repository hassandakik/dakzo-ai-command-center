import test from 'node:test';
import assert from 'node:assert/strict';
import {modelDownloadConsent,type DownloadLook} from '../../src/app/model-download.ts';
const look:DownloadLook={name:'fixture:latest',digest:'a'.repeat(64),state:'new',room:true,size:1024,free:6*2**30,memory:2048,fit:'good',licence:'fixture licence'};
const yes=()=>true;
const defer=<T,>()=>{let resolve!:(value:T)=>void;const promise=new Promise<T>(r=>{resolve=r});return {promise,resolve}};
test('only one request for the exact inspected name and digest',async()=>{
 const session=modelDownloadConsent();const inspected=(await session.inspect(yes,async()=>look,look.name))!;
 let calls=0;const wait=defer<void>();
 const apply=async(name:string,digest:string)=>{assert.equal(name,look.name);assert.equal(digest,look.digest);calls++;await wait.promise};
 assert.equal(await session.submit({...inspected,digest:'different'},yes,apply),false);
 const first=session.submit(inspected,yes,apply);
 assert.equal(await session.submit(inspected,yes,apply),false);wait.resolve();assert.equal(await first,true);
 assert.equal(await session.submit(inspected,yes,apply),false);assert.equal(calls,1);
});
test('closing or revoking access invalidates a pending lookup',async()=>{
 const session=modelDownloadConsent();const wait=defer<DownloadLook>();
 const first=session.inspect(yes,()=>wait.promise,look.name);assert.equal(await session.inspect(yes,async()=>look,look.name),null);
 session.invalidate();wait.resolve(look);assert.equal(await first,null);
 assert.equal(await session.submit(look,yes,async()=>assert.fail('unexpected dispatch')),false);
 let allowed=true;const second=defer<DownloadLook>();const lookup=session.inspect(()=>allowed,()=>second.promise,look.name);
 allowed=false;second.resolve(look);assert.equal(await lookup,null);
});
test('changed permissions, duplicate version and insufficient room cannot dispatch',async()=>{
 for(const offer of [{...look,state:'same' as const},{...look,room:false},look]){
  const session=modelDownloadConsent();const inspected=(await session.inspect(yes,async()=>offer,look.name))!;
  assert.equal(await session.submit(inspected,()=>offer!==look,async()=>assert.fail('unexpected dispatch')),false);
 }
});
test('failed submission consumes the confirmation and requires a fresh lookup',async()=>{
 const session=modelDownloadConsent();const inspected=(await session.inspect(yes,async()=>look,look.name))!;
 await assert.rejects(session.submit(inspected,yes,async()=>{throw Error('fixture failure')}));
 assert.equal(await session.submit(inspected,yes,async()=>assert.fail('retry')),false);
 const fresh=(await session.inspect(yes,async()=>look,look.name))!;
 assert.equal(await session.submit(fresh,yes,async()=>{}),true);
});
test('caller mutation cannot change pinned consent and reopening requires new inspection',async()=>{
 const session=modelDownloadConsent();const source={...look};const inspected=(await session.inspect(yes,async()=>source,look.name))!;
 source.digest='changed';inspected.digest='changed';
 assert.equal(await session.submit(inspected,yes,async()=>assert.fail('changed digest')),false);
 session.invalidate();assert.equal(await session.submit(look,yes,async()=>assert.fail('closed')),false);
});
test('a lookup cannot authorize a different model or malformed fingerprint or state',async()=>{
 const malformed=[{...look,name:'other:latest'},{...look,digest:'short'},{...look,digest:'a'.repeat(64)+'\n'},{...look,digest:'g'.repeat(64)},{...look,state:'unknown'},{...look,room:'true'},null];
 for(const result of malformed){
  const session=modelDownloadConsent();
  assert.equal(await session.inspect(yes,async()=>result as DownloadLook,look.name),null);
  assert.equal(await session.submit(look,yes,async()=>assert.fail('unexpected dispatch')),false);
 }
});
test('an unknown or insufficient measured disk capacity cannot authorize a download',async()=>{
 for(const free of [null,0,look.size,look.size+5*2**30]){
  const session=modelDownloadConsent();const inspected=(await session.inspect(yes,async()=>({...look,free}),look.name))!;
  assert.equal(inspected.room,false);
  assert.equal(await session.submit(inspected,yes,async()=>assert.fail('unexpected dispatch')),false);
 }
});
test('invalid displayed metadata and changed approval facts cannot dispatch',async()=>{
 for(const fields of [{size:0},{size:-1},{size:NaN},{size:1.5},{size:Number.MAX_SAFE_INTEGER+1},{free:-1},{free:Infinity},{free:undefined},{memory:0},{memory:Infinity},{fit:'invalid'},{licence:undefined},{licence:12}]){
  const session=modelDownloadConsent();assert.equal(await session.inspect(yes,async()=>({...look,...fields} as DownloadLook),look.name),null);
 }
 for(const fields of [{size:2048},{free:look.free!+1},{memory:4096},{fit:'tight'},{licence:null}]){
  const session=modelDownloadConsent();const inspected=(await session.inspect(yes,async()=>look,look.name))!;
  assert.equal(await session.submit({...inspected,...fields} as DownloadLook,yes,async()=>assert.fail('changed facts')),false);
 }
});
