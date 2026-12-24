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
