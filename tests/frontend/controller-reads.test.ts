import assert from 'node:assert/strict';
import test from 'node:test';
import {coordinateReads,type ControllerReads} from '../../src/status-poll.ts';
const state=()=>({pending:{current:false},stopPending:{current:false},revision:{current:0}});
const deferred=()=>{let resolve!:()=>void;const promise=new Promise<void>(r=>resolve=r);return {promise,resolve}};
const tick=()=>new Promise<void>(r=>setImmediate(r));

test('superseded registry requests settle while the active controller call is stalled',async()=>{
 const s=state(),reads:ControllerReads={},gate=deferred(),seen:number[]=[],settled:number[]=[];
 const active=coordinateReads(reads,s,false,[async()=>{seen.push(0);await gate.promise}]);
 await tick();
 const queued:Promise<void>[]=[];
 for(let i=1;i<=100;i++){s.revision.current=i;queued.push(coordinateReads(reads,s,true,[async()=>{seen.push(i)}]).then(()=>{settled.push(i)}));}
 await tick();
 try{assert.equal(settled.length,99);assert.deepEqual(seen,[0]);}finally{gate.resolve();await Promise.all([active,...queued]);}
 assert.deepEqual(seen,[0,100]);assert.equal(settled.length,100);
});
test('timer ticks never queue while a registry refresh is waiting',async()=>{
 const s=state(),reads:ControllerReads={},gate=deferred(),seen:string[]=[];
 const active=coordinateReads(reads,s,false,[async()=>{await gate.promise}]);await tick();
 const queued=coordinateReads(reads,s,true,[async()=>{seen.push('registry')}]);
 for(let i=0;i<50;i++)await coordinateReads(reads,s,false,[async()=>{seen.push('timer')}]);
 gate.resolve();await Promise.all([active,queued]);assert.deepEqual(seen,['registry']);
});
test('same-revision registry requests are coalesced',async()=>{
 const s=state(),reads:ControllerReads={},gate=deferred();let calls=0;
 const first=coordinateReads(reads,s,true,[async()=>{calls++;await gate.promise}]);await tick();
 await coordinateReads(reads,s,true,[async()=>{calls++}]);gate.resolve();await first;assert.equal(calls,1);
});
test('stop revision invalidates queued reads and the remaining active steps',async()=>{
 const s=state(),reads:ControllerReads={},gate=deferred(),seen:string[]=[];
 const first=coordinateReads(reads,s,false,[async()=>{await gate.promise},async()=>{seen.push('stale active')}]);await tick();
 const queued=coordinateReads(reads,s,true,[async()=>{seen.push('stale queued')}]);
 s.stopPending.current=true;++s.revision.current;
 await coordinateReads(reads,s,true,[async()=>{seen.push('during stop')}]);s.stopPending.current=false;
 gate.resolve();await Promise.all([first,queued]);assert.deepEqual(seen,[]);
 await coordinateReads(reads,s,true,[async()=>{seen.push('fresh')}]);assert.deepEqual(seen,['fresh']);
});
test('failed active read rejects its caller without poisoning the queued refresh',async()=>{
 const s=state(),reads:ControllerReads={},gate=deferred();let count=0;
 const first=coordinateReads(reads,s,false,[async()=>{await gate.promise;throw Error('synthetic')}]);
 const rejected=assert.rejects(first,/synthetic/);await tick();
 const queued=coordinateReads(reads,s,true,[async()=>{count++}]);gate.resolve();await Promise.all([rejected,queued]);assert.equal(count,1);
});
test('a superseding refresh still waits for native IPC and does not overlap',async()=>{
 const s=state(),reads:ControllerReads={},gate=deferred();let inFlight=0,max=0;
 const step=async()=>{inFlight++;max=Math.max(max,inFlight);await gate.promise;inFlight--};
 const first=coordinateReads(reads,s,true,[step]);await tick();
 s.revision.current++;const next=coordinateReads(reads,s,true,[step]);await tick();assert.equal(inFlight,1);
 gate.resolve();await Promise.all([first,next]);assert.equal(max,1);assert.equal(inFlight,0);
});
test('a new revision can replace a queued request after a stop without executing stale work',async()=>{
 const s=state(),reads:ControllerReads={},gate=deferred(),seen:string[]=[];
 const first=coordinateReads(reads,s,false,[async()=>{await gate.promise}]);await tick();
 const stale=coordinateReads(reads,s,true,[async()=>{seen.push('stale')}]);
 s.stopPending.current=true;++s.revision.current;s.stopPending.current=false;
 const fresh=coordinateReads(reads,s,true,[async()=>{seen.push('fresh')}]);await tick();
 let settled=false;void stale.then(()=>{settled=true});await tick();
 try{assert.equal(settled,true)}finally{gate.resolve();await Promise.all([first,stale,fresh]);}
 assert.deepEqual(seen,['fresh']);
});
