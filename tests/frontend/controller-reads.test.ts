import assert from 'node:assert/strict';
import test from 'node:test';
import {coordinateReads,runStatusPoll,beginStatusMutation,currentStatusMutation,type ControllerReads} from '../../src/status-poll.ts';
import {controllerMutationAllowed,controllerActionCurrent,type ControllerObservation} from '../../src/command-center.ts';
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
 let finished=false;
 const joined=coordinateReads(reads,s,true,[async()=>{calls++}]).then(()=>{finished=true});await tick();
 try{assert.equal(finished,false);assert.equal(calls,1)}finally{gate.resolve();await Promise.all([first,joined]);}
 assert.equal(finished,true);assert.equal(calls,1);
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

const composedState=()=>({pending:{current:false},stopPending:{current:false},refreshing:{current:false},revision:{current:0}});
const normal={stop_state:'STARTUP_DENY',stop_latched:true,dispatch_allowed:false};
const stopped={...normal,stop_state:'EMERGENCY_STOPPED'};
const dev={error:null};

test('composed queue, dashboard poll and action gate reject a stale pre-stop snapshot and deny actions on fresh stop',async()=>{
 const s=composedState(),reads:ControllerReads={},gate=Promise.withResolvers<typeof normal>();
 let now=0,latest:ControllerObservation<typeof normal>|null=null,loads=0;const seen:string[]=[];
 const poll=(load:()=>Promise<typeof normal>)=>runStatusPoll(s,async()=>{loads++;return load()},(value,observedAt)=>{latest={value,observedAt};seen.push(value.stop_state)},()=>{latest=null;seen.push('unavailable')},()=>now);
 const first=coordinateReads(reads,s,false,[()=>poll(()=>gate.promise)]);
 await Promise.resolve();assert.equal(loads,1);
 const old=coordinateReads(reads,s,true,[()=>poll(async()=>normal)]);
 const action=beginStatusMutation(s)!;assert.equal(currentStatusMutation(s,action),true);
 s.stopPending.current=true;++s.revision.current;assert.equal(currentStatusMutation(s,action),false);
 s.pending.current=false;s.stopPending.current=false;now=100;
 const fresh=coordinateReads(reads,s,true,[()=>poll(async()=>stopped)]);
 gate.resolve(normal);await Promise.all([first,old,fresh]);
 assert.equal(loads,2);assert.deepEqual(seen,['EMERGENCY_STOPPED']);
 assert.equal(controllerActionCurrent(latest,stopped,100,100),true);
 assert.equal(controllerMutationAllowed(stopped,dev),false);
 assert.equal(controllerActionCurrent(latest,normal,0,100),false);
});

test('queued registry observation starts its freshness clock at actual load, not when queued',async()=>{
 const s=composedState(),reads:ControllerReads={},first=Promise.withResolvers<string>(),second=Promise.withResolvers<string>(),started=Promise.withResolvers<void>();
 let now=1000;const seen:unknown[]=[];
 const poll=(load:()=>Promise<string>)=>runStatusPoll(s,load,(v,at)=>seen.push([v,at]),()=>seen.push('unavailable'),()=>now);
 const a=coordinateReads(reads,s,false,[()=>poll(()=>first.promise)]);await Promise.resolve();
 const b=coordinateReads(reads,s,true,[()=>poll(()=>{started.resolve();return second.promise})]);
 now=6000;first.resolve('old');await started.promise;now=8999;second.resolve('new');await Promise.all([a,b]);
 assert.deepEqual(seen,['unavailable',['new',6000]]);
});

for(const stop of [true,false]){
 test(`invalidated queued refresh settles on the next timer tick (${stop?'during stop':'after revision change'}) without overlapping IPC`,async()=>{
  const s=state(),reads:ControllerReads={},gate=deferred(),seen:string[]=[];
  const active=coordinateReads(reads,s,false,[async()=>{seen.push('active');await gate.promise}]);await tick();
  let settled=false;
  const queued=coordinateReads(reads,s,true,[async()=>{seen.push('stale')}]).then(()=>{settled=true});
  ++s.revision.current;s.stopPending.current=stop;
  await coordinateReads(reads,s,false,[async()=>{seen.push('timer')}]);await tick();
  try{assert.equal(settled,true);assert.deepEqual(seen,['active']);assert.ok(reads.active);assert.equal(reads.queued,undefined);}
  finally{gate.resolve();await Promise.all([active,queued]);}
  s.stopPending.current=false;
  await coordinateReads(reads,s,true,[async()=>{seen.push('fresh')}]);
  assert.deepEqual(seen,['active','fresh']);
 });
}


test('coalesced queued registry callers wait for the same completion',async()=>{
 const s=state(),reads:ControllerReads={},activeGate=deferred(),registryGate=deferred(),seen:string[]=[];
 const active=coordinateReads(reads,s,false,[async()=>{await activeGate.promise}]);await tick();
 const first=coordinateReads(reads,s,true,[async()=>{seen.push('registry');await registryGate.promise}]);
 let finished=false;
 const joined=coordinateReads(reads,s,true,[async()=>{seen.push('duplicate')}]).then(()=>{finished=true});await tick();
 try{assert.equal(finished,false);activeGate.resolve();await active;await tick();assert.equal(finished,false);assert.deepEqual(seen,['registry']);}
 finally{activeGate.resolve();registryGate.resolve();await Promise.all([active,first,joined]);}
 assert.equal(finished,true);assert.deepEqual(seen,['registry']);
});
test('coalesced queued callers are both released by revision invalidation',async()=>{
 const s=state(),reads:ControllerReads={},gate=deferred();const active=coordinateReads(reads,s,false,[async()=>{await gate.promise}]);await tick();
 let settled=0,calls=0;
 const first=coordinateReads(reads,s,true,[async()=>{calls++}]).then(()=>{settled++});
 const joined=coordinateReads(reads,s,true,[async()=>{calls++}]).then(()=>{settled++});await tick();
 try{assert.equal(settled,0);++s.revision.current;await coordinateReads(reads,s,false,[]);await tick();assert.equal(settled,2);assert.equal(calls,0);assert.ok(reads.active);}
 finally{gate.resolve();await Promise.all([active,first,joined]);}
 assert.equal(calls,0);
});
test('coalesced registry callers receive the same rejection without replaying a read',async()=>{
 for(const queued of [false,true]){
  const s=state(),reads:ControllerReads={},gate=deferred(),hold=deferred();let calls=0;
  const active=queued?coordinateReads(reads,s,false,[async()=>{await hold.promise}]):Promise.resolve();await tick();
  const first=coordinateReads(reads,s,true,[async()=>{calls++;await gate.promise;throw Error('synthetic registry error')}]);
  const joined=coordinateReads(reads,s,true,[async()=>{calls++}]);
  const checked=Promise.all([assert.rejects(first,/synthetic registry error/),assert.rejects(joined,/synthetic registry error/)]);
  hold.resolve();await active;gate.resolve();await checked;assert.equal(calls,1);
 }
});
