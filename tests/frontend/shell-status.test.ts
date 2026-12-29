import assert from 'node:assert/strict';
import test from 'node:test';
import {shellBlocked,shellStatusPoll} from '../../src/app/shell-status.ts';

const deferred=<T>()=>Promise.withResolvers<T>();
const tick=()=>new Promise<void>(resolve=>setImmediate(resolve));
const status=(unread=0,blocked:string|null=null)=>({unread,blocked,active:[] as string[]});
test('local stop cannot be cleared by delayed healthy observations',()=>{
 assert.equal(shellBlocked(null,'pending'),'STATUS_UNAVAILABLE');
 assert.equal(shellBlocked('CONTROLLER_LOST','pending'),'CONTROLLER_LOST');
 assert.equal(shellBlocked('EMERGENCY_STOP_LATCHED','pending'),'EMERGENCY_STOP_LATCHED');
 assert.equal(shellBlocked(null,'confirmed'),'EMERGENCY_STOP_LATCHED');
 assert.equal(shellBlocked(null,null),null);
});
test('event bursts behind a stalled status read retain only one trailing poll',async()=>{
 const first=deferred<ReturnType<typeof status>>(),second=deferred<ReturnType<typeof status>>();
 let calls=0,active=0,max=0;const seen:number[]=[];
 const p=shellStatusPoll(async()=>{active++;max=Math.max(max,active);try{return await (++calls===1?first.promise:second.promise)}finally{active--}},async()=>[],s=>seen.push(s.unread),assert.fail,()=>false,assert.fail);
 const a=p.poll();await tick();const burst=Array.from({length:100},()=>p.poll());
 assert.equal(calls,1);first.resolve(status(1));await tick();assert.equal(calls,2);
 second.resolve(status(2));await Promise.all([a,...burst]);assert.equal(max,1);assert.deepEqual(seen,[1,2]);p.close();
});
test('stalled notice read cannot delay controller denial; trailing notice batches are bounded and deduplicated',async()=>{
 const first=deferred<{id:number;read:number}[]>(),second=deferred<{id:number;read:number}[]>();
 let calls=0,noticeCalls=0,active=0,max=0;const seen:number[]=[],observed:(string|null)[]=[];
 const p=shellStatusPoll(async()=>{calls++;return status(calls-1,calls>=3?'CONTROLLER_LOST':null)},async()=>{active++;max=Math.max(max,active);try{return await (++noticeCalls===1?first.promise:second.promise)}finally{active--}},s=>observed.push(s.blocked),assert.fail,()=>false,n=>seen.push(n.id));
 await p.poll();await p.poll();await tick();assert.equal(noticeCalls,1);
 for(let i=0;i<10;i++)await p.poll();
 assert.equal(calls,12);assert.equal(observed.at(-1),'CONTROLLER_LOST');assert.equal(noticeCalls,1);
 first.resolve([{id:42,read:0}]);await tick();assert.equal(noticeCalls,2);
 second.resolve([{id:43,read:0},{id:42,read:0},{id:43,read:0},{id:44,read:1}]);await tick();
 assert.equal(max,1);assert.equal(noticeCalls,2);assert.deepEqual(seen,[42,43]);p.close();
});
test('closing during a notification read prevents stale delivery and queued notice reads',async()=>{
 const gate=deferred<{id:number;read:number}[]>();let calls=0,noticeCalls=0;
 const p=shellStatusPoll(async()=>status(++calls-1),()=>{noticeCalls++;return gate.promise},()=>{},assert.fail,()=>false,assert.fail);
 await p.poll();await p.poll();await tick();await p.poll();p.close();gate.resolve([{id:42,read:0}]);await tick();await p.poll();assert.equal(calls,3);assert.equal(noticeCalls,1);
});
test('notice failure is not status failure, but actual status failure denies work and retries',async()=>{
 let calls=0,errors=0;const seen:number[]=[];
 const p=shellStatusPoll(async()=>{if(++calls===3)throw Error('status');return status(calls===1?0:1)},async()=>{throw Error('notices')},s=>seen.push(s.unread),()=>errors++,()=>false,assert.fail);
 await p.poll();await p.poll();await tick();assert.equal(errors,0);await p.poll();assert.equal(errors,1);await p.poll();assert.deepEqual(seen,[0,1,1]);p.close();
});
test('quiet mode enabled during a pending notice suppresses delivery',async()=>{
 let calls=0,quiet=false;const gate=deferred<{id:number;read:number}[]>();
 const p=shellStatusPoll(async()=>status(++calls===1?0:1),()=>gate.promise,()=>{},assert.fail,()=>quiet,assert.fail);
 await p.poll();await p.poll();await tick();quiet=true;gate.resolve([{id:1,read:0}]);await tick();p.close();
});
test('observed quiet invalidates a pending batch even after quiet ends',async()=>{
 let calls=0,noticeCalls=0;const gate=deferred<{id:number;read:number}[]>();const seen:number[]=[];
 const p=shellStatusPoll(async()=>({...status(++calls===1?0:1),quiet:calls===3}),()=>{noticeCalls++;return gate.promise},()=>{},assert.fail,()=>false,n=>seen.push(n.id));
 await p.poll();await p.poll();await tick();await p.poll();await p.poll();gate.resolve([{id:1,read:0}]);await tick();assert.equal(noticeCalls,1);assert.deepEqual(seen,[]);p.close();
});
test('late first response is rejected at the observation deadline',async()=>{
 let now=0,denied=0;const gate=deferred<ReturnType<typeof status>>(),seen:number[]=[];
 const p=shellStatusPoll(()=>gate.promise,async()=>[],s=>seen.push(s.unread),()=>denied++,()=>false,assert.fail,()=>now);
 try{const waiting=p.poll();await tick();now=3000;gate.resolve(status(1));await waiting;
 assert.deepEqual(seen,[]);assert.equal(denied,1)}finally{p.close()}
});
test('healthy observation expires independently of a stalled RPC and fresh recovery uses dispatch time',async(t)=>{
 t.mock.timers.enable({apis:['setTimeout']});
 let now=0,calls=0;const gate=deferred<ReturnType<typeof status>>(),seen:string[]=[];
 const p=shellStatusPoll(async()=>++calls===2?gate.promise:status(),async()=>[],()=>seen.push('healthy'),()=>seen.push('unavailable'),()=>false,assert.fail,()=>now);
 try{await p.poll();now=1000;t.mock.timers.tick(1000);const stalled=p.poll();await tick();
 now=3000;t.mock.timers.tick(2000);assert.deepEqual(seen,['healthy','unavailable']);
 now=4000;gate.resolve(status());await stalled;assert.equal(seen.at(-1),'unavailable');
 await p.poll();assert.equal(seen.at(-1),'healthy');assert.equal(calls,3)}finally{p.close()}
});
test('invalid clock denies reads and closing cancels expiry callbacks',async(t)=>{
 t.mock.timers.enable({apis:['setTimeout']});let now=0,reads=0,denied=0;
 const p=shellStatusPoll(async()=>{reads++;return status()},async()=>[],()=>{},()=>denied++,()=>false,assert.fail,()=>now);
 try{await p.poll();now=NaN;await p.poll();assert.equal(reads,1);assert.ok(denied>0);const count=denied;
 p.close();t.mock.timers.tick(5000);assert.equal(denied,count)}finally{p.close()}
});
test('malformed controller status is denied rather than applied as healthy',async()=>{
 const good={...status(),quiet:false,waiting:null};
 const invalid:unknown[]=[null,[],{}, {...good,blocked:undefined},{...good,blocked:''},{...good,blocked:'  '},{...good,blocked:false},{...good,blocked:0},
  {...good,unread:undefined},{...good,unread:-1},{...good,unread:0.5},{...good,unread:Infinity},{...good,unread:Number.MAX_SAFE_INTEGER+1},{...good,unread:'0'},
  {...good,active:undefined},{...good,active:null},{...good,active:'task'},{...good,active:[null]},{...good,quiet:0},{...good,waiting:[] }];
 const seen:unknown[]=[];let reply:unknown=good;
 const p=shellStatusPoll(async()=>reply as typeof good,async()=>[],s=>seen.push(s),()=>seen.push('unavailable'),()=>false,assert.fail);
 try{
  await p.poll();
  for(const value of invalid){reply=value;await p.poll()}
  reply={...good,blocked:'CONTROLLER_LOST'};await p.poll();
  reply=good;await p.poll();
  assert.deepEqual(seen,[good,...invalid.map(()=> 'unavailable'),{...good,blocked:'CONTROLLER_LOST'},good]);
 }finally{p.close()}
});
test('malformed status invalidates a stalled notice batch even after a fresh healthy status',async()=>{
 const gate=deferred<{id:number;read:number}[]>();let reply:unknown=status(),denied=0;const seen:number[]=[];
 const p=shellStatusPoll(async()=>reply as ReturnType<typeof status>,()=>gate.promise,()=>{},()=>denied++,()=>false,n=>seen.push(n.id));
 try{
  await p.poll();reply=status(1);await p.poll();await tick();
  reply={...status(1),blocked:undefined};await p.poll();reply=status(1);await p.poll();
  gate.resolve([{id:42,read:0}]);await tick();assert.equal(denied,1);assert.deepEqual(seen,[]);
 }finally{p.close()}
});

test('a delayed notice reply cannot publish after observation expiry before its timer fires',async()=>{
 let now=0,calls=0,denied=0;const seen:number[]=[];
 const gate=deferred<{id:number;read:number}[]>();
 const p=shellStatusPoll(async()=>status(++calls-1),()=>gate.promise,()=>{},()=>denied++,()=>false,n=>seen.push(n.id),()=>now);
 try{
  await p.poll();await p.poll();await tick();
  now=3000;gate.resolve([{id:1,read:0}]);await tick();
  assert.deepEqual(seen,[]);assert.equal(denied,1);
 }finally{p.close()}
});
test('a fresh status reply cannot revive a pending notice from before an unobserved expiry',async()=>{
 let now=0,calls=0,denied=0;const seen:number[]=[];
 const notice=deferred<{id:number;read:number}[]>(),renewal=deferred<ReturnType<typeof status>>();
 const p=shellStatusPoll(async()=>++calls===3?renewal.promise:status(calls-1),()=>notice.promise,()=>{},()=>denied++,()=>false,n=>seen.push(n.id),()=>now);
 try{
  await p.poll();await p.poll();await tick();
  now=2000;const pending=p.poll();await tick();now=3000;renewal.resolve(status(1));await pending;
  notice.resolve([{id:1,read:0}]);await tick();assert.deepEqual(seen,[]);assert.equal(denied,1);
 }finally{p.close()}
});
test('a continuous renewal does not invalidate an outstanding notice',async()=>{
 let now=0,calls=0,denied=0;const seen:number[]=[];
 const gate=deferred<{id:number;read:number}[]>();
 const p=shellStatusPoll(async()=>status(Math.min(++calls-1,1)),()=>gate.promise,()=>{},()=>denied++,()=>false,n=>seen.push(n.id),()=>now);
 try{
  await p.poll();await p.poll();await tick();now=2000;await p.poll();now=3000;
  gate.resolve([{id:1,read:0}]);await tick();assert.deepEqual(seen,[1]);assert.equal(denied,0);
 }finally{p.close()}
});
