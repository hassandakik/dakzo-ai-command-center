import assert from 'node:assert/strict';
import test from 'node:test';
import {createDraftStore,createAttachmentQueue,draftScope} from '../../src/app/composer-state.ts';
test('new chat drafts cannot alias across projects or a conversation called new',()=>{
 const s=createDraftStore(),a=draftScope(null,'A'),b=draftScope(null,'B'),none=draftScope(null,''),existing=draftScope('new','A');
 s.write(a,'private A');s.write(b,'private B');s.write(none,'unscoped');
 assert.equal(s.get(a).text,'private A');assert.equal(s.get(b).text,'private B');assert.equal(s.get(none).text,'unscoped');assert.equal(s.get(existing).text,'');
 assert.equal(draftScope(null,null),none);assert.notEqual(draftScope('a,b','c'),draftScope('a','b,c'));
});
test('reassigning a conversation isolates its project draft',()=>{
 const s=createDraftStore(),a=draftScope('chat','A'),b=draftScope('chat','B');s.write(a,'A');assert.equal(s.get(b).text,'');s.write(b,'B');assert.equal(s.get(a).text,'A');
});
test('a delayed successful send cannot erase a newer draft even when text is identical',async()=>{
 const s=createDraftStore(),key=draftScope(null,'A');s.write(key,'same');const submitted=s.get(key);
 const response=Promise.withResolvers<void>(),done=response.promise.then(()=>s.clearIfCurrent(key,submitted));
 s.write(key,'different');s.write(key,'same');response.resolve();assert.equal(await done,false);assert.equal(s.get(key).text,'same');
});
test('successful send clears its exact draft and notifies a reopened subscriber',()=>{
 const s=createDraftStore(),key=draftScope(null,'A');s.write(key,'sent');const submitted=s.get(key),seen:string[]=[];
 const unsubscribe=s.subscribe(()=>seen.push(s.get(key).text));assert.equal(s.clearIfCurrent(key,submitted),true);assert.deepEqual(seen,['']);unsubscribe();s.write(key,'later');assert.deepEqual(seen,['']);
});
test('overlapping attachment batches reserve all pending slots synchronously',()=>{
 const q=createAttachmentQueue<{id:string}>(),a=q.reserve(Array.from({length:8},(_,i)=>`a${i}`)),b=q.reserve(['b0','b1','b2','b3']);
 assert.equal(a.length,8);assert.equal(b.length,2);assert.equal(q.get().pending,10);assert.equal(q.reserve(['c']).length,0);
 for(const x of [...b,...a])x.settle({id:x.file});assert.equal(q.get().files.length,10);assert.equal(q.get().pending,0);
});
test('failure and removal free slots and double settlement cannot release extra capacity',()=>{
 const q=createAttachmentQueue<{id:string}>(2),[a,b]=q.reserve(['a','b']);a.settle();a.settle({id:'late'});assert.equal(q.get().pending,1);
 const [c]=q.reserve(['c','d']);c.settle({id:'c'});b.settle({id:'b'});assert.equal(q.reserve(['d']).length,0);q.remove('c');assert.equal(q.reserve(['d','e']).length,1);
});
test('attachment queues are instance-local and clearing does not drop pending reservations',()=>{
 const a=createAttachmentQueue<{id:string}>(1),b=createAttachmentQueue<{id:string}>(1),[slot]=a.reserve(['old']);a.clear([]);assert.equal(a.reserve(['other']).length,0);assert.equal(b.reserve(['new']).length,1);slot.settle({id:'old'});assert.deepEqual(b.get().files,[]);
});
test('an unscoped draft moves to the chosen project without losing text or touching other projects',()=>{
 const s=createDraftStore(),none=draftScope(null,''),a=draftScope(null,'A'),b=draftScope(null,'B');
 s.write(none,'typed first');s.write(b,'private B');s.move(none,a);
 assert.equal(s.get(a).text,'typed first');assert.equal(s.get(none).text,'');assert.equal(s.get(b).text,'private B');
 s.move(none,a);assert.equal(s.get(a).text,'typed first');
 s.write(none,'more');s.move(none,a);assert.equal(s.get(a).text,'typed first\n\nmore');
 s.move(a,a);assert.equal(s.get(a).text,'typed first\n\nmore');
});
test('a file added while a message is sent stays for the next one',()=>{
 const q=createAttachmentQueue<{id:string}>(),[first]=q.reserve(['a']);first.settle({id:'a'});const sent=q.get().files;
 const [later]=q.reserve(['b']);later.settle({id:'b'});q.clear(sent);assert.deepEqual(q.get(),{files:[{id:'b'}],pending:0});
});
