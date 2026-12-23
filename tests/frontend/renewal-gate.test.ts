import test from 'node:test';
import assert from 'node:assert/strict';
import {renewalGate} from '../../src/app/renewal-gate.ts';

test('update cannot be requested again during confirmation, launch or exit',async()=>{
 const gate=renewalGate(),busy:boolean[]=[];gate.mount(v=>busy.push(v));
 let approve!:(yes:boolean)=>void,finish!:()=>void,calls=0,launches=0;
 const first=gate.run(()=>{calls++;return new Promise(r=>{approve=r})},()=>{launches++;return new Promise<void>(r=>{finish=r})});
 const again=()=>gate.run(async()=>{calls++;return true},async()=>{launches++});
 assert.equal(gate.busy,true);assert.equal(await again(),false);
 approve(true);await Promise.resolve();assert.equal(launches,1);assert.equal(await again(),false);
 finish();assert.equal(await first,true);assert.equal(await again(),false);
 assert.deepEqual([calls,launches,busy,gate.busy],[1,1,[false,true,true],true]);
});

test('cancelled or failed update can be retried but not launched after cancellation',async()=>{
 const gate=renewalGate();gate.mount(()=>{});let launches=0;
 assert.equal(await gate.run(async()=>false,async()=>{launches++}),false);
 assert.equal(launches,0);assert.equal(gate.busy,false);
 await assert.rejects(gate.run(async()=>true,async()=>{throw Error('installer failed')}),/installer failed/);
 assert.equal(gate.busy,false);assert.equal(await gate.run(async()=>true,async()=>{launches++}),true);
 assert.equal(launches,1);
});

test('leaving the update page invalidates a pending confirmation; a started launch stays locked across remounts',async()=>{
 const gate=renewalGate(),old:boolean[]=[],fresh:boolean[]=[];let dispose=gate.mount(v=>old.push(v));
 let approve!:(yes:boolean)=>void,launches=0;
 const first=gate.run(()=>new Promise(r=>{approve=r}),async()=>{launches++});
 dispose();dispose=gate.mount(v=>fresh.push(v));approve(true);
 assert.equal(await first,false);assert.equal(launches,0);
 let finish!:()=>void;const second=gate.run(async()=>true,()=>{launches++;return new Promise<void>(r=>{finish=r})});
 await Promise.resolve();dispose();gate.mount(v=>fresh.push(v));
 assert.equal(await gate.run(async()=>true,async()=>{launches++}),false);
 finish();assert.equal(await second,true);assert.equal(launches,1);assert.equal(gate.busy,true);
});
