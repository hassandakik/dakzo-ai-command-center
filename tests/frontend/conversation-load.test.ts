import assert from 'node:assert/strict';
import test from 'node:test';
import {conversationLoader} from '../../src/app/conversation-load.ts';

const deferred=<T>()=>Promise.withResolvers<T>();
const tick=()=>new Promise<void>(resolve=>setImmediate(resolve));

test('initial read and refreshes are serialized, with only one trailing read',async()=>{
 const first=deferred<string>(),second=deferred<string>(),seen:unknown[]=[];
 let calls=0,active=0,max=0;
 const loader=conversationLoader(async()=>{active++;max=Math.max(max,active);try{return await (++calls===1?first.promise:second.promise)}finally{active--}},(v,initial)=>seen.push([v,initial]),assert.fail);
 const a=loader.load();await tick();
 const queued=Array.from({length:100},()=>loader.load());
 assert.equal(calls,1);first.resolve('initial');await tick();
 assert.equal(calls,2);assert.deepEqual(seen,[['initial',true]]);
 second.resolve('fresh');await Promise.all([a,...queued]);
 assert.equal(max,1);assert.deepEqual(seen,[['initial',true],['fresh',false]]);
});
test('closed conversation drops late data and does not execute queued reads',async()=>{
 const first=deferred<string>(),seen:string[]=[];let calls=0;
 const old=conversationLoader(()=>{calls++;return first.promise},v=>seen.push(v),assert.fail);
 const a=old.load();await tick();const b=old.load();old.close();
 const next=conversationLoader(async()=> 'new',v=>seen.push(v),assert.fail);
 await next.load();first.resolve('old');await Promise.all([a,b,old.load()]);
 assert.equal(calls,1);assert.deepEqual(seen,['new']);
});
test('close during throttling prevents the native read',async()=>{
 const waiting=deferred<void>();let calls=0;
 const loader=conversationLoader(async()=>{calls++;return 'old'},assert.fail,assert.fail,()=>waiting.promise);
 const work=loader.load();await tick();loader.close();waiting.resolve();await work;assert.equal(calls,0);
});
test('failed initial read still services queued retry and initializes on success',async()=>{
 const first=deferred<string>(),seen:unknown[]=[];let calls=0;
 const loader=conversationLoader(()=>++calls===1?first.promise:Promise.resolve('recovered'),(v,initial)=>seen.push([v,initial]),()=>seen.push('error'));
 const a=loader.load();await tick();const b=loader.load();first.reject(Error('synthetic'));await Promise.all([a,b]);
 assert.equal(calls,2);assert.deepEqual(seen,['error',['recovered',true]]);
});
test('a failed read after closing cannot report an error in the new view',async()=>{
 const first=deferred<string>(),seen:unknown[]=[];
 const loader=conversationLoader(()=>first.promise,v=>seen.push(v),e=>seen.push(e));
 const a=loader.load();await tick();loader.close();first.reject(Error('old'));await a;assert.deepEqual(seen,[]);
});
