import assert from 'node:assert/strict';
import {test} from 'node:test';
import {cleanupSession,type CleanupFinding} from '../../src/app/cleanup-session.ts';
const item:CleanupFinding={path:'src/a.ts',name:'unused',line:1,lines:2,state:'confirmed'};
const key='src/a.ts:unused';
function deferred<T>(){let resolve!:(value:T)=>void;const promise=new Promise<T>(r=>{resolve=r});return {promise,resolve}}
test('a changed report invalidates an in-flight scan',async()=>{
 const s=cleanupSession();s.mount();const d=deferred<CleanupFinding[]>();
 const first=s.scan('old.info',()=>d.promise);s.invalidate();d.resolve([item]);assert.equal(await first,null);
 const next=await s.scan('new.info',async()=>[item]);assert.equal(next?.report,'new.info');
});
test('failed rescan invalidates previous results and releases reservation',async()=>{
 const s=cleanupSession();s.mount();const old=await s.scan('',async()=>[item]);
 assert.equal(await s.scan('',async()=>undefined),null);assert.equal(s.busy,false);
 assert.equal(await s.prepare(old,[key],async()=>{assert.fail('stale removal')}),false);
});
test('duplicate submits cannot dispatch duplicate proposals or reuse a scan',async()=>{
 const s=cleanupSession();s.mount();const scan=await s.scan('report',async()=>[item]);const d=deferred<boolean>();let writes=0;
 const first=s.prepare(scan,[key],(r,c)=>{writes++;assert.equal(r,'report');assert.deepEqual(c,[key]);return d.promise});
 assert.equal(await s.prepare(scan,[key],async()=>{assert.fail('duplicate')}),false);
 assert.equal(await s.scan('',async()=>{assert.fail('overlapping scan')}),null);
 d.resolve(true);assert.equal(await first,true);assert.equal(writes,1);
 assert.equal(await s.prepare(scan,[key],async()=>{assert.fail('reused scan')}),false);
});
test('closed view cannot publish scan results or prepare a removal',async()=>{
 const s=cleanupSession();const close=s.mount();const d=deferred<CleanupFinding[]>();const first=s.scan('',()=>d.promise);close();d.resolve([item]);assert.equal(await first,null);
 assert.equal(await s.scan('',async()=>{assert.fail('closed scan')}),null);
 assert.equal(await s.prepare(null,[key],async()=>{assert.fail('closed write')}),false);
});
test('ambiguous, non-confirmed and duplicate selections are rejected',async()=>{
 const s=cleanupSession();s.mount();const scan=await s.scan('',async()=>[item,{...item,line:9},{...item,name:'used',state:'ran'},{...item,name:'unique'}]);
 const write=async()=>{assert.fail('unapproved selection')};
 assert.equal(await s.prepare(scan,[key],write),false);
 assert.equal(await s.prepare(scan,['src/a.ts:used'],write),false);
 assert.equal(await s.prepare(scan,['src/a.ts:unique','src/a.ts:unique'],write),false);
 assert.equal(await s.prepare(scan,['src/a.ts:unique'],async()=>true),true);
});
test('a rejected proposal requires a new scan and an unmounted write cannot announce success',async()=>{
 const s=cleanupSession();const close=s.mount();const scan=await s.scan('',async()=>[item]);
 await assert.rejects(s.prepare(scan,[key],async()=>{throw Error('offline')}));assert.equal(s.busy,false);
 assert.equal(await s.prepare(scan,[key],async()=>true),false);
 const next=await s.scan('',async()=>[item]);const d=deferred<boolean>();const pending=s.prepare(next,[key],()=>d.promise);close();d.resolve(true);assert.equal(await pending,false);
});
