import assert from 'node:assert/strict';
import test from 'node:test';
import * as polling from '../../src/status-poll.ts';

// Exercise the production clock if present, otherwise the old wall clock.
const fixture=()=>{
 let wall=10_000,mono=100;
 const create=(polling as unknown as {createObservationClock?:(wall:()=>number,mono:()=>number)=>()=>number}).createObservationClock;
 const now=create?create(()=>wall,()=>mono):()=>wall;
 return {now,advance:(w:number,m:number)=>{wall+=w;mono+=m}};
};
const state=()=>({pending:{current:false},stopPending:{current:false},refreshing:{current:false},revision:{current:0}});

test('a wall clock correction cannot make a four-second IPC reply fresh',async()=>{
 const f=fixture(),s=state(),seen:string[]=[];
 const gate=Promise.withResolvers<string>();
 const work=polling.runStatusPoll(s,()=>gate.promise,v=>seen.push(v),()=>seen.push('unavailable'),f.now);
 f.advance(1000,4000);gate.resolve('stale');await work;
 assert.deepEqual(seen,['unavailable']);
});
test('wall elapsed time still expires a reply if the monotonic clock pauses during sleep',async()=>{
 const f=fixture(),s=state(),seen:string[]=[];
 const gate=Promise.withResolvers<string>();
 const work=polling.runStatusPoll(s,()=>gate.promise,v=>seen.push(v),()=>seen.push('unavailable'),f.now);
 f.advance(4000,0);gate.resolve('stale');await work;
 assert.deepEqual(seen,['unavailable']);
});
test('a backward wall clock cannot revive a previously expired observation',()=>{
 const f=fixture(),observed=f.now();
 f.advance(4000,4000);assert.ok(f.now()-observed>3000);
 f.advance(-3500,100);assert.ok(f.now()-observed>3000);
});
test('monotonic rollback is sticky uncertainty and cannot restore old observations',()=>{
 const f=fixture();f.now();f.advance(20,-1);assert.ok(Number.isNaN(f.now()));
 f.advance(20,40);assert.ok(Number.isNaN(f.now()));
});
test('ordinary short observations preserve the exact freshness window',()=>{
 const f=fixture(),observed=f.now();f.advance(3000,3000);assert.equal(f.now()-observed,3000);
 f.advance(1,1);assert.equal(f.now()-observed,3001);
});

test('a malformed dashboard reply invalidates the previous observation instead of rejecting the poll',async()=>{
 const f=fixture(),s=state();
 let latest:string|null='previous healthy observation',denials=0;
 const unavailable=()=>{latest=null;denials++};
 await polling.runStatusPoll(s,async()=>null as {supervisor:string}|null,v=>{latest=v!.supervisor},unavailable,f.now);
 assert.equal(latest,null);assert.equal(denials,1);assert.equal(s.refreshing.current,false);
 await polling.runStatusPoll(s,async()=>({supervisor:'fresh'}),v=>{latest=v.supervisor},unavailable,f.now);
 assert.equal(latest,'fresh');assert.equal(denials,1);
});

test('an exception after partial publication clears admission even if the stop latch advanced the revision',async()=>{
 const f=fixture(),s=state();let latest:string|null=null,denials=0,latched=false;
 await polling.runStatusPoll(s,async()=>({supervisor:'stopped'}),v=>{
  latched=true;++s.revision.current;latest=v.supervisor;throw Error('malformed snapshot field');
 },()=>{latest=null;denials++},f.now);
 assert.equal(latched,true);assert.equal(latest,null);assert.equal(denials,1);assert.equal(s.refreshing.current,false);
});

test('a malformed observation cannot poison the queued full refresh',async()=>{
 const f=fixture(),s=state(),reads:polling.ControllerReads={},gate=Promise.withResolvers<null>();
 const seen:string[]=[];
 const a=polling.coordinateReads(reads,s,false,[()=>polling.runStatusPoll(s,()=>gate.promise,()=>{throw Error('malformed')},()=>seen.push('unavailable'),f.now)]);
 await Promise.resolve();
 const b=polling.coordinateReads(reads,s,true,[()=>polling.runStatusPoll(s,async()=> 'fresh',v=>seen.push(v),()=>seen.push('unavailable'),f.now)]);
 gate.resolve(null);await Promise.all([a,b]);
 assert.deepEqual(seen,['unavailable','fresh']);assert.equal(s.refreshing.current,false);
});
