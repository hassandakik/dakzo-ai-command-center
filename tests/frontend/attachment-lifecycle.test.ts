import assert from 'node:assert/strict';
import test from 'node:test';
import {createAttachmentQueue,uploadAttachmentBatch} from '../../src/app/composer-state.ts';

test('navigation during encoding prevents native upload and releases the entire batch',async()=>{
 const q=createAttachmentQueue<{id:string}>(),read=Promise.withResolvers<string>();
 let live=true,uploads=0,reads=0,notices=0;
 const done=uploadAttachmentBatch(q.reserve(['a','b']),()=>live,()=>{reads++;return read.promise},async()=>{uploads++;return {id:'saved'}},()=>{notices++});
 assert.equal(q.get().pending,2);live=false;read.resolve('encoded');await done;
 assert.deepEqual({reads,uploads,notices},{reads:1,uploads:0,notices:0});
 assert.deepEqual(q.get(),{files:[],pending:0});
});
test('an upload already in flight after navigation cannot add a chip or deliver a notice',async()=>{
 const q=createAttachmentQueue<{id:string}>(),started=Promise.withResolvers<void>(),reply=Promise.withResolvers<{id:string}>();
 let live=true,notices=0;
 const done=uploadAttachmentBatch(q.reserve(['a','b']),()=>live,async f=>f,()=>{started.resolve();return reply.promise},()=>{notices++});
 await started.promise;live=false;reply.resolve({id:'old'});await done;
 assert.equal(notices,0);assert.deepEqual(q.get(),{files:[],pending:0});
});
test('a rejected operation releases even reservations that have not started',async()=>{
 const q=createAttachmentQueue<{id:string}>(3);
 await assert.rejects(uploadAttachmentBatch(q.reserve(['a','b','c']),()=>true,async()=>{throw Error('unexpected')},async()=>({id:'unused'}),()=>{}),/unexpected/);
 assert.deepEqual(q.get(),{files:[],pending:0});assert.equal(q.reserve(['x','y','z']).length,3);
});
test('handled read and upload failures do not prevent the remaining files from being attached',async()=>{
 const q=createAttachmentQueue<{id:string}>(),notices:string[]=[];
 await uploadAttachmentBatch(q.reserve(['unreadable','failed','empty','last']),()=>true,async f=>f==='unreadable'?undefined:f==='empty'?'':f,async(f,data)=>f==='failed'?undefined:{id:f+data},saved=>notices.push(saved.id));
 assert.deepEqual(q.get(),{files:[{id:'empty'},{id:'lastlast'}],pending:0});assert.deepEqual(notices,['empty','lastlast']);
});
