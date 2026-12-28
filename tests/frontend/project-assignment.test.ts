import test from 'node:test';
import assert from 'node:assert/strict';
import {createProjectAssignment} from '../../src/app/project-assignment.ts';

const deferred=()=>{let resolve!:()=>void;const promise=new Promise<void>(r=>{resolve=r});return {promise,resolve}};
test('project must be observed, including an explicitly disconnected chat',()=>{
 const gate=createProjectAssignment();
 assert.equal(gate.matches(''),false);
 gate.observe(null);assert.equal(gate.matches(''),true);
 gate.observe('A');assert.equal(gate.matches(''),false);assert.equal(gate.matches('A'),true);
 gate.invalidate();assert.equal(gate.matches('A'),false);
});
test('rapid project changes and sends cannot enter a pending mutation',async()=>{
 const gate=createProjectAssignment(),wait=deferred();let entered=0;
 const change=gate.run(async()=>{entered++;await wait.promise;gate.observe('B');return true});
 assert.equal(gate.getBusy(),true);
 assert.equal(await gate.run(async()=>{entered++}),undefined);
 assert.equal(entered,1);wait.resolve();assert.equal(await change,true);
 assert.equal(gate.getBusy(),false);assert.equal(gate.matches('B'),true);
});
test('failed write and failed readback leave assignment unknown until fresh observation',async()=>{
 const gate=createProjectAssignment();gate.observe('A');
 await assert.rejects(gate.run(async()=>{gate.invalidate();throw Error('write failed')}));
 assert.equal(gate.getBusy(),false);assert.equal(gate.matches('A'),false);assert.equal(gate.matches('B'),false);
 gate.observe('A');assert.equal(gate.matches('A'),true);
});
test('readback of a different project never authorizes the stale selection',async()=>{
 const gate=createProjectAssignment();gate.observe('A');
 await gate.run(async()=>{gate.invalidate();gate.observe('B')});
 assert.equal(gate.matches('A'),false);assert.equal(gate.matches('B'),true);
});
test('subscribers see synchronous acquisition and release even after failure',async()=>{
 const gate=createProjectAssignment(),states:boolean[]=[];
 const off=gate.subscribe(()=>states.push(gate.getBusy()));
 await assert.rejects(gate.run(async()=>{throw Error('read failed')}));
 off();await gate.run(async()=>true);
 assert.deepEqual(states,[true,false]);
});
test('malformed native project readback revokes assignment instead of authorizing a disconnected chat',()=>{
 const gate=createProjectAssignment();
 for(const value of [undefined,'',' ',' A ',0,false,{},[]]){
  gate.observe('A');
  assert.throws(()=>gate.observe(value as string|null),/unexpected project assignment/i);
  assert.equal(gate.matches('A'),false);
  assert.equal(gate.matches(''),false);
 }
 gate.observe(null);assert.equal(gate.matches(''),true);
 gate.observe('A');assert.equal(gate.matches('A'),true);
});
test('an awaited operation cannot resume with a changed or rebound project',async()=>{
 const gate=createProjectAssignment(),wait=deferred();gate.observe('A');
 const captured=gate.capture('A');let sent=0;
 const task=gate.run(async()=>{await wait.promise;if(captured())sent++});
 gate.observe('B');gate.observe('A');wait.resolve();await task;
 assert.equal(sent,0);assert.equal(gate.capture('A')(),true);
});
test('same-project refresh preserves a capture; failed or unknown readback revokes it',()=>{
 const gate=createProjectAssignment();const unknown=gate.capture('A');gate.observe('A');
 assert.equal(unknown(),false);const captured=gate.capture('A');
 gate.observe('A');assert.equal(captured(),true);
 assert.throws(()=>gate.observe(undefined));gate.observe('A');assert.equal(captured(),false);
 const fresh=gate.capture('A');gate.invalidate();gate.observe('A');assert.equal(fresh(),false);
 gate.observe(null);const disconnected=gate.capture('');gate.observe(null);assert.equal(disconnected(),true);
});
