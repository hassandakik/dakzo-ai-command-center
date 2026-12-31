import test from 'node:test';
import assert from 'node:assert/strict';
import {builderAttachment,builderTableInput,builderActions,builderSnapshotReady} from '../../src/app/builder-attachment.ts';

test('replacing a file blocks submission and an older reply cannot replace the new selection',async()=>{
 const s=builderAttachment<string>(),old=Promise.withResolvers<string>(),started=Promise.withResolvers<void>();
 await s.select('first',()=>true,async f=>f,async f=>f);
 const a=s.select('old',()=>true,async f=>f,()=>{started.resolve();return old.promise});
 await started.promise;
 assert.deepEqual(s.get(),{file:null,pending:true,failed:false});
 await s.select('new',()=>true,async f=>f,async f=>f);
 old.resolve('old');await a;
 assert.deepEqual(s.get(),{file:'new',pending:false,failed:false});
});
test('clearing or leaving during a read prevents the upload',async()=>{
 const s=builderAttachment<string>(),r=Promise.withResolvers<string>();let uploads=0;
 const a=s.select('old',()=>true,()=>r.promise,async f=>{uploads++;return f});
 s.clear();r.resolve('encoded');await a;
 assert.equal(uploads,0);assert.deepEqual(s.get(),{file:null,pending:false,failed:false});
 let live=true;const r2=Promise.withResolvers<string>();
 const b=s.select('left',()=>live,()=>r2.promise,async f=>{uploads++;return f});
 live=false;r2.resolve('encoded');await b;assert.equal(uploads,0);
});
test('a failed replacement cannot silently reuse the previous file and can be explicitly cleared',async()=>{
 const s=builderAttachment<string>();
 await s.select('first',()=>true,async f=>f,async f=>f);
 await s.select('bad',()=>true,async()=>undefined,async f=>f);
 assert.deepEqual(s.get(),{file:null,pending:false,failed:true});
 await assert.rejects(s.select('bad',()=>true,async f=>f,async()=>{throw Error('failed')}),/failed/);
 assert.deepEqual(s.get(),{file:null,pending:false,failed:true});
 s.clear();assert.deepEqual(s.get(),{file:null,pending:false,failed:false});
});

test('a pasted table and a selected file cannot silently compete for dialogue input',async()=>{
 const s=builderAttachment<{id:string}>();
 const input=(table:string)=>builderTableInput(table,s.get());
 assert.deepEqual(input('Name,Qty\nAda,2'),{kind:'ready',table:'Name,Qty\nAda,2',attachment:null});
 await s.select('sheet',()=>true,async f=>f,async f=>({id:f}));
 assert.deepEqual(input('Name,Qty\nAda,2'),{kind:'conflict'});
 assert.deepEqual(input(' \n\t '),{kind:'ready',table:'',attachment:'sheet'});
 s.clear();
 assert.deepEqual(input('Name,Qty\nAda,2'),{kind:'ready',table:'Name,Qty\nAda,2',attachment:null});
});
test('the input decision uses the latest attachment state and never falls back during upload or failure',async()=>{
 const s=builderAttachment<{id:string}>(),r=Promise.withResolvers<string>();
 const a=s.select('sheet',()=>true,()=>r.promise,async f=>({id:f}));
 assert.deepEqual(builderTableInput('pasted',s.get()),{kind:'pending'});
 r.resolve('encoded');await a;
 await s.select('bad',()=>true,async()=>undefined,async f=>({id:f}));
 assert.deepEqual(builderTableInput('pasted',s.get()),{kind:'failed'});
 s.clear();
 assert.deepEqual(builderTableInput('',s.get()),{kind:'ready',table:'',attachment:null});
});

test('builder mutations reserve synchronously and do not queue duplicate actions',async()=>{
 const s=builderActions(),r=Promise.withResolvers<boolean>();let calls=0;
 const a=s.run(()=>{calls++;return r.promise});
 assert.deepEqual(s.get(),{busy:true,revision:0});
 assert.equal(await s.run(async()=>{calls++;return true}),false);
 assert.equal(calls,1);r.resolve(true);assert.equal(await a,true);
 assert.deepEqual(s.get(),{busy:false,revision:1});
 assert.equal(await s.run(async()=>{calls++;return true}),true);assert.equal(calls,2);
});
test('remount observes a pending builder operation and its settlement revision',async()=>{
 const s=builderActions(),r=Promise.withResolvers<boolean>();
 const old:unknown[]=[],current:unknown[]=[];
 const unmount=s.subscribe(()=>old.push(s.get()));
 const a=s.run(()=>r.promise);unmount();
 assert.deepEqual(s.get(),{busy:true,revision:0});
 const dispose=s.subscribe(()=>current.push(s.get()));
 r.resolve(false);assert.equal(await a,false);dispose();
 assert.deepEqual(old,[{busy:true,revision:0}]);
 assert.deepEqual(current,[{busy:false,revision:1}]);
});
test('a failed builder mutation releases the reservation and refreshes readers',async()=>{
 const s=builderActions();
 await assert.rejects(s.run(async()=>{throw Error('native error')}),/native error/);
 assert.deepEqual(s.get(),{busy:false,revision:1});
 assert.equal(await s.run(async()=>false),false);
 assert.deepEqual(s.get(),{busy:false,revision:2});
});

test('a second mutation from a stale dialogue snapshot is rejected after settlement',async()=>{
 const s=builderActions();let calls=0;
 const mutate=async()=>{calls++;return true};
 const renderedRevision=s.get().revision;
 assert.equal(await s.run(mutate,renderedRevision),true);
 // The old dialogue is still on screen while its replacement is loading.
 assert.equal(await s.run(mutate,renderedRevision),false);
 assert.equal(calls,1);
 assert.equal(await s.run(mutate,s.get().revision),true);
 assert.equal(calls,2);
});

test('only a successfully loaded snapshot for the current revision and app version enables mutations',()=>{
 const current={revision:2,version:5};
 assert.equal(builderSnapshotReady(current,2,5,false,''),true);
 assert.equal(builderSnapshotReady(null,2,5,false,''),false);
 assert.equal(builderSnapshotReady(current,3,5,false,''),false);
 assert.equal(builderSnapshotReady(current,2,6,false,''),false);
 assert.equal(builderSnapshotReady(current,2,5,true,''),false);
 assert.equal(builderSnapshotReady(current,2,5,false,'unavailable'),false);
});
