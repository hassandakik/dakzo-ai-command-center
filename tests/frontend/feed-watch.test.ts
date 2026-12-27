import test from 'node:test';
import assert from 'node:assert/strict';
import {createFeedGate,runFeedBatch,runFeedRead} from '../../src/app/feed-watch.ts';
const deferred=<T>()=>Promise.withResolvers<T>();
const tick=()=>new Promise<void>(resolve=>setImmediate(resolve));

test('a stopped watch dispatches no due request',async()=>{
 await runFeedBatch(()=>false,async()=>{assert.fail('due')},async()=>{assert.fail('read')},async()=>{assert.fail('save')},()=>assert.fail('changed'));
});
test('a late due response cannot dispatch any calendar reads',async()=>{
 let allowed=true;const gate=deferred<string[]>(),seen:string[]=[];
 const run=runFeedBatch(()=>allowed,()=>gate.promise,async id=>{seen.push(id);return {text:''}},async()=>{seen.push('save')},()=>seen.push('changed'));
 allowed=false;gate.resolve(['one','two']);await run;assert.deepEqual(seen,[]);
});
test('a late calendar response cannot save or dispatch another read after denial',async()=>{
 let allowed=true;const gate=deferred<{text:string}>(),seen:string[]=[];
 const run=runFeedBatch(()=>allowed,async()=>['one','two'],id=>{seen.push(id);return gate.promise},async()=>{seen.push('save')},()=>seen.push('changed'));
 await tick();allowed=false;gate.resolve({text:'calendar'});await run;assert.deepEqual(seen,['one']);
});
test('a save already dispatched is not claimed cancelled but cannot continue the batch',async()=>{
 let allowed=true;const gate=deferred<void>(),seen:string[]=[];
 const run=runFeedBatch(()=>allowed,async()=>['one','two'],async id=>{seen.push(id);return {text:id}},async id=>{seen.push('save '+id);await gate.promise},()=>seen.push('changed'));
 await tick();allowed=false;gate.resolve();await run;assert.deepEqual(seen,['one','save one']);
});
test('healthy batch continues after an individual failure and announces completion',async()=>{
 const seen:string[]=[];
 await runFeedBatch(()=>true,async()=>['one','two'],async id=>{seen.push(id);if(id==='one')throw Error('failed');return {text:'calendar'}},async(id,text)=>{seen.push(id+':'+text)},()=>seen.push('changed'));
 assert.deepEqual(seen,['one','two','two:calendar','changed']);
});
test('an empty batch does not announce changes',async()=>{
 await runFeedBatch(()=>true,async()=>[],async()=>{assert.fail('read')},async()=>{assert.fail('save')},()=>assert.fail('changed'));
});
test('controller denial invalidates an old batch even across immediate recovery',async()=>{
 const gate=createFeedGate(),initial=gate.admission();gate.observe(false);assert.equal(initial(),false);
 const old=gate.admission(),due=deferred<string[]>(),seen:string[]=[];
 const run=runFeedBatch(old,()=>due.promise,async id=>{seen.push(id);return {text:''}},async()=>{seen.push('save')},()=>seen.push('changed'));
 gate.observe(true);gate.observe(false);due.resolve(['one']);await run;
 assert.deepEqual(seen,[]);assert.equal(old(),false);assert.equal(gate.admission()(),true);
});
test('local stop invalidates admitted work and cannot be cleared by healthy polls',()=>{
 const gate=createFeedGate();gate.observe(false);const old=gate.admission();assert.equal(old(),true);
 gate.stop();gate.observe(false);assert.equal(old(),false);assert.equal(gate.admission()(),false);
});

test('a manual read denied at dispatch makes no provider request',async()=>{
 const gate=createFeedGate(),seen:string[]=[];
 await runFeedRead(gate.admission(),async()=>{seen.push('read');return {id:'one',text:'calendar'}},async()=>{seen.push('save')});
 assert.deepEqual(seen,[]);
});
test('a manual read already in flight cannot save after local stop',async()=>{
 const gate=createFeedGate();gate.observe(false);
 const response=deferred<{id:string,text:string}>(),seen:string[]=[];
 const run=runFeedRead(gate.admission(),()=>{seen.push('read');return response.promise},async()=>{seen.push('save')});
 gate.stop();response.resolve({id:'one',text:'calendar'});await run;assert.deepEqual(seen,['read']);
});
test('a delayed manual response cannot save after controller loss and recovery',async()=>{
 const gate=createFeedGate();gate.observe(false);
 const response=deferred<{id:string,text:string}>(),seen:string[]=[];
 const run=runFeedRead(gate.admission(),()=>{seen.push('read');return response.promise},async()=>{seen.push('save')});
 gate.observe(true);gate.observe(false);response.resolve({id:'one',text:'calendar'});await run;assert.deepEqual(seen,['read']);
});
test('an admitted manual read saves the returned calendar and propagates provider errors',async()=>{
 const gate=createFeedGate();gate.observe(false);const seen:string[]=[];
 await runFeedRead(gate.admission(),async()=>({id:'new',text:'calendar'}),async(id,text)=>{seen.push(id+':'+text)});
 assert.deepEqual(seen,['new:calendar']);
 await assert.rejects(runFeedRead(gate.admission(),async()=>{throw Error('provider')},async()=>assert.fail('save')),/provider/);
 await assert.rejects(runFeedRead(gate.admission(),async()=>({id:'new',text:''}),async()=>{throw Error('save')}),/save/);
});
