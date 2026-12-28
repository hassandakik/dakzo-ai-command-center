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
