import assert from 'node:assert/strict';
import {test} from 'node:test';
import {architectureNotes,architectureReviewSession,sameReviewSnapshot,type ReviewSnapshot} from '../../src/app/architecture-review.ts';
const base:ReviewSnapshot={commit:'a',seal:'s',problem:null,gates:[{id:'architecture',state:'ok'}],review:{notes:{structure:'old notes'}}};
test('only current review notes can be reused',()=>{
 assert.deepEqual(architectureNotes(base),{structure:'old notes'});
 assert.deepEqual(architectureNotes({...base,gates:[{id:'architecture',state:'failed'}]}),{structure:'old notes'});
 for(const state of ['stale','missing'])assert.deepEqual(architectureNotes({...base,gates:[{id:'architecture',state}]}),{});
 assert.deepEqual(architectureNotes({...base,problem:'dirty'}),{});
 const notes=architectureNotes(base);notes.structure='edited';assert.equal(base.review?.notes.structure,'old notes');
});
test('commit, delivery seal and dirty state invalidate the opened review',()=>{
 assert.equal(sameReviewSnapshot(base,{...base}),true);
 for(const current of [{...base,commit:'b'},{...base,seal:'new'},{...base,problem:'dirty'},{...base,commit:null}])assert.equal(sameReviewSnapshot(base,current),false);
});
test('fresh mismatch cannot write the old notes',async()=>{
 let writes=0;const session=architectureReviewSession(base);
 await assert.rejects(session.submit(async()=>({...base,seal:'new'}),async()=>{writes++;return true}),{code:'DELIVERY_CHANGED'});
 assert.equal(writes,0);
});
test('concurrent submit is refused; valid current review writes once',async()=>{
 let writes=0;const session=architectureReviewSession(base);
 let resolve!:(v:ReviewSnapshot)=>void;const reading=new Promise<ReviewSnapshot>(r=>{resolve=r});
 const write=async()=>{writes++;return true};const first=session.submit(()=>reading,write);
 assert.equal(await session.submit(async()=>base,write),false);resolve(base);assert.equal(await first,true);assert.equal(writes,1);
});
test('closing while reading prevents submission',async()=>{
 let writes=0;const session=architectureReviewSession(base);
 let resolve!:(v:ReviewSnapshot)=>void;const reading=new Promise<ReviewSnapshot>(r=>{resolve=r});
 const first=session.submit(()=>reading,async()=>{writes++;return true});session.close();resolve(base);assert.equal(await first,false);assert.equal(writes,0);
});
test('failed preflight does not write and can be retried',async()=>{
 let writes=0;const session=architectureReviewSession(base);const write=async()=>{writes++;return true};
 await assert.rejects(session.submit(async()=>{throw Error('read failed')},write));assert.equal(writes,0);
 assert.equal(await session.submit(async()=>base,write),true);assert.equal(writes,1);
});
test('successful review cannot be submitted again even before the dialog unmounts',async()=>{
 let writes=0;const session=architectureReviewSession(base);
 const write=async()=>{writes++;return true};
 assert.equal(await session.submit(async()=>base,write),true);
 assert.equal(await session.submit(async()=>base,write),false);
 assert.equal(writes,1);
});
test('unsuccessful or rejected write does not consume the review session',async()=>{
 const session=architectureReviewSession(base);let writes=0;
 assert.equal(await session.submit(async()=>base,async()=>{writes++;return false}),false);
 await assert.rejects(session.submit(async()=>base,async()=>{writes++;throw Error('write failed')}));
 assert.equal(await session.submit(async()=>base,async()=>{writes++;return true}),true);
 assert.equal(await session.submit(async()=>base,async()=>{writes++;return true}),false);
 assert.equal(writes,3);
});
