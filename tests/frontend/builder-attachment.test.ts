import test from 'node:test';
import assert from 'node:assert/strict';
import {builderAttachment} from '../../src/app/builder-attachment.ts';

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
