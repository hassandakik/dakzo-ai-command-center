import assert from 'node:assert/strict';
import test from 'node:test';
import {shellBlocked,shellStatusPoll} from '../../src/app/shell-status.ts';

const deferred=<T>()=>Promise.withResolvers<T>();
const tick=()=>new Promise<void>(resolve=>setImmediate(resolve));
const status=(unread=0,blocked:string|null=null)=>({unread,blocked});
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
test('notification read remains inside the single flight and delivers once',async()=>{
 const gate=deferred<{id:number;read:number}[]>();let calls=0;const seen:number[]=[];
 const p=shellStatusPoll(async()=>status(++calls===1?0:1),()=>gate.promise,()=>{},assert.fail,()=>false,n=>seen.push(n.id));
 await p.poll();const a=p.poll();await tick();const b=p.poll();await tick();assert.equal(calls,2);
 gate.resolve([{id:42,read:0}]);await Promise.all([a,b]);assert.equal(calls,3);assert.deepEqual(seen,[42]);p.close();
});
test('closing during a notification read prevents stale delivery and queued status',async()=>{
 const gate=deferred<{id:number;read:number}[]>();let calls=0;
 const p=shellStatusPoll(async()=>status(++calls===1?0:1),()=>gate.promise,()=>{},assert.fail,()=>false,assert.fail);
 await p.poll();const a=p.poll();await tick();const b=p.poll();p.close();gate.resolve([{id:42,read:0}]);await Promise.all([a,b]);assert.equal(calls,2);
});
test('notice failure is not status failure, but actual status failure denies work and retries',async()=>{
 let calls=0,errors=0;const seen:number[]=[];
 const p=shellStatusPoll(async()=>{if(++calls===3)throw Error('status');return status(calls===1?0:1)},async()=>{throw Error('notices')},s=>seen.push(s.unread),()=>errors++,()=>false,assert.fail);
 await p.poll();await p.poll();assert.equal(errors,0);await p.poll();assert.equal(errors,1);await p.poll();assert.deepEqual(seen,[0,1,1]);p.close();
});
test('quiet mode enabled during a pending notice suppresses delivery',async()=>{
 let calls=0,quiet=false;const gate=deferred<{read:number}[]>();
 const p=shellStatusPoll(async()=>status(++calls===1?0:1),()=>gate.promise,()=>{},assert.fail,()=>quiet,assert.fail);
 await p.poll();const a=p.poll();await tick();quiet=true;gate.resolve([{read:0}]);await a;p.close();
});
