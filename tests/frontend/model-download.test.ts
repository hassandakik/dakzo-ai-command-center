import test from 'node:test';
import assert from 'node:assert/strict';
import {modelDownloadConsent,type DownloadLook} from '../../src/app/model-download.ts';
const look:DownloadLook={name:'fixture:latest',digest:'sha256:fixture',state:'new',room:true};
const yes=()=>true;
const defer=<T,>()=>{let resolve!:(value:T)=>void;const promise=new Promise<T>(r=>{resolve=r});return {promise,resolve}};
test('only one request for the exact inspected name and digest',async()=>{
 const session=modelDownloadConsent();const inspected=(await session.inspect(yes,async()=>look))!;
 let calls=0;const wait=defer<void>();
 const apply=async(name:string,digest:string)=>{assert.equal(name,look.name);assert.equal(digest,look.digest);calls++;await wait.promise};
 assert.equal(await session.submit({...inspected,digest:'different'},yes,apply),false);
 const first=session.submit(inspected,yes,apply);
 assert.equal(await session.submit(inspected,yes,apply),false);wait.resolve();assert.equal(await first,true);
 assert.equal(await session.submit(inspected,yes,apply),false);assert.equal(calls,1);
});
test('closing or revoking access invalidates a pending lookup',async()=>{
 const session=modelDownloadConsent();const wait=defer<DownloadLook>();
 const first=session.inspect(yes,()=>wait.promise);assert.equal(await session.inspect(yes,async()=>look),null);
 session.invalidate();wait.resolve(look);assert.equal(await first,null);
 assert.equal(await session.submit(look,yes,async()=>assert.fail('unexpected dispatch')),false);
 let allowed=true;const second=defer<DownloadLook>();const lookup=session.inspect(()=>allowed,()=>second.promise);
 allowed=false;second.resolve(look);assert.equal(await lookup,null);
});
test('changed permissions, duplicate version and insufficient room cannot dispatch',async()=>{
 for(const offer of [{...look,state:'same' as const},{...look,room:false},look]){
  const session=modelDownloadConsent();const inspected=(await session.inspect(yes,async()=>offer))!;
  assert.equal(await session.submit(inspected,()=>offer!==look,async()=>assert.fail('unexpected dispatch')),false);
 }
});
test('failed submission consumes the confirmation and requires a fresh lookup',async()=>{
 const session=modelDownloadConsent();const inspected=(await session.inspect(yes,async()=>look))!;
 await assert.rejects(session.submit(inspected,yes,async()=>{throw Error('fixture failure')}));
 assert.equal(await session.submit(inspected,yes,async()=>assert.fail('retry')),false);
 const fresh=(await session.inspect(yes,async()=>look))!;
 assert.equal(await session.submit(fresh,yes,async()=>{}),true);
});
test('caller mutation cannot change pinned consent and reopening requires new inspection',async()=>{
 const session=modelDownloadConsent();const source={...look};const inspected=(await session.inspect(yes,async()=>source))!;
 source.digest='changed';inspected.digest='changed';
 assert.equal(await session.submit(inspected,yes,async()=>assert.fail('changed digest')),false);
 session.invalidate();assert.equal(await session.submit(look,yes,async()=>assert.fail('closed')),false);
});
