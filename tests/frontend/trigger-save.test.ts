import assert from 'node:assert/strict';
import {test} from 'node:test';
import {afterTriggerSave,triggerWriter} from '../../src/app/trigger-save.ts';
test('two submissions before the first returns only dispatch one create',async()=>{
 const writer=triggerWriter();let writes=0,finish!:()=>void;
 const pending=new Promise<void>(resolve=>{finish=resolve});
 const first=writer.run(async()=>{writes++;await pending});
 assert.equal(writer.busy,true);
 assert.equal(await writer.run(async()=>{writes++}),false);
 finish();assert.equal(await first,true);assert.equal(writes,1);assert.equal(writer.busy,false);
});
test('a rejected write releases the guard for retry',async()=>{
 const writer=triggerWriter();
 await assert.rejects(writer.run(async()=>{throw Error('offline')}));
 assert.equal(writer.busy,false);assert.equal(await writer.run(async()=>{}),true);
});
test('only the exact saved editor draft is cleared',()=>{
 const old={name:'first'},newer={name:'second'};
 assert.equal(afterTriggerSave(old,old,true),null);
 assert.equal(afterTriggerSave(newer,old,true),newer);
 assert.equal(afterTriggerSave(old,old,false),old);
 assert.equal(afterTriggerSave(null,old,true),null);
});
