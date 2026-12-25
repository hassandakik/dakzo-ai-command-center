import assert from 'node:assert/strict';
import test from 'node:test';
import {applyDelta} from '../../src/app/logic.ts';
import type {Conversation} from '../../src/app/api.ts';

const chat=(content:string,status='streaming')=>({id:'c',messages:[{id:'m',role:'assistant',content,status}],runs:[]}) as unknown as Conversation;
const delta=(text:string,length:number,conversation_id='c')=>({conversation_id,message_id:'m',text,length});
test('ignore a delta belonging to a different conversation',()=>{
 const current=chat('Hel');
 assert.deepEqual(applyDelta(current,delta('lo',5,'other')),{conversation:current,gap:false});
});
test('ignore late deltas after a terminal answer is read',()=>{
 for(const status of ['done','stopped','failed','interrupted']){
  const current=chat('Hel',status);
  assert.deepEqual(applyDelta(current,delta('lo',5)),{conversation:current,gap:false});
 }
});
test('a conflicting overlapping or duplicate delta requires an authoritative reload',()=>{
 const current=chat('Hel');
 assert.deepEqual(applyDelta(current,delta('Xlo',5)),{conversation:current,gap:true});
 assert.deepEqual(applyDelta(current,delta('X',3)),{conversation:current,gap:true});
});
test('reject malformed offsets, preserve valid overlap and UTF-16 positions',()=>{
 const current=chat('Hel');
 for(const length of [NaN,Infinity,-1,2.5,1])assert.deepEqual(applyDelta(current,delta('lo',length)),{conversation:current,gap:true});
 assert.equal(applyDelta(current,delta('llo',5)).conversation.messages[0].content,'Hello');
 assert.deepEqual(applyDelta(current,delta('el',3)),{conversation:current,gap:false});
 assert.equal(applyDelta(chat('é'),delta('😀',3)).conversation.messages[0].content,'é😀');
});
