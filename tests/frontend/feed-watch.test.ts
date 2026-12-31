import test from 'node:test';
import assert from 'node:assert/strict';
import {createFeedGate,runFeedBatch,runFeedRead} from '../../src/app/feed-watch.ts';
import {shellStatusPoll} from '../../src/app/shell-status.ts';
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
 const gate=createFeedGate(()=>0),initial=gate.admission();gate.observe(false,3000);assert.equal(initial(),false);
 const old=gate.admission(),due=deferred<string[]>(),seen:string[]=[];
 const run=runFeedBatch(old,()=>due.promise,async id=>{seen.push(id);return {text:''}},async()=>{seen.push('save')},()=>seen.push('changed'));
 gate.observe(true);gate.observe(false,3000);due.resolve(['one']);await run;
 assert.deepEqual(seen,[]);assert.equal(old(),false);assert.equal(gate.admission()(),true);
});
test('local stop invalidates admitted work and cannot be cleared by healthy polls',()=>{
 const gate=createFeedGate(()=>0);gate.observe(false,3000);const old=gate.admission();assert.equal(old(),true);
 gate.stop();gate.observe(false,3000);assert.equal(old(),false);assert.equal(gate.admission()(),false);
});

test('a manual read denied at dispatch makes no provider request',async()=>{
 const gate=createFeedGate(()=>0),seen:string[]=[];
 await runFeedRead(gate.admission(),async()=>{seen.push('read');return {id:'one',text:'calendar'}},async()=>{seen.push('save')});
 assert.deepEqual(seen,[]);
});
test('a manual read already in flight cannot save after local stop',async()=>{
 const gate=createFeedGate(()=>0);gate.observe(false,3000);
 const response=deferred<{id:string,text:string}>(),seen:string[]=[];
 const run=runFeedRead(gate.admission(),()=>{seen.push('read');return response.promise},async()=>{seen.push('save')});
 gate.stop();response.resolve({id:'one',text:'calendar'});await run;assert.deepEqual(seen,['read']);
});
test('a delayed manual response cannot save after controller loss and recovery',async()=>{
 const gate=createFeedGate(()=>0);gate.observe(false,3000);
 const response=deferred<{id:string,text:string}>(),seen:string[]=[];
 const run=runFeedRead(gate.admission(),()=>{seen.push('read');return response.promise},async()=>{seen.push('save')});
 gate.observe(true);gate.observe(false,3000);response.resolve({id:'one',text:'calendar'});await run;assert.deepEqual(seen,['read']);
});
test('an admitted manual read saves the returned calendar and propagates provider errors',async()=>{
 const gate=createFeedGate(()=>0);gate.observe(false,3000);const seen:string[]=[];
 await runFeedRead(gate.admission(),async()=>({id:'new',text:'calendar'}),async(id,text)=>{seen.push(id+':'+text)});
 assert.deepEqual(seen,['new:calendar']);
 await assert.rejects(runFeedRead(gate.admission(),async()=>{throw Error('provider')},async()=>assert.fail('save')),/provider/);
 await assert.rejects(runFeedRead(gate.admission(),async()=>({id:'new',text:''}),async()=>{throw Error('save')}),/save/);
});

test('an expired observation denies a delayed manual response before the expiry timer runs',async()=>{
 let now=0;const gate=createFeedGate(()=>now),response=deferred<{id:string,text:string}>(),seen:string[]=[];
 gate.observe(false,3000);
 const run=runFeedRead(gate.admission(),()=>{seen.push('read');return response.promise},async()=>{seen.push('save')});
 now=3000;response.resolve({id:'one',text:'calendar'});await run;
 assert.deepEqual(seen,['read']);assert.equal(gate.admission()(),false);
});
test('a fresh observation after an unobserved expiry cannot revive an old batch',async()=>{
 let now=0;const gate=createFeedGate(()=>now),due=deferred<string[]>(),seen:string[]=[];
 gate.observe(false,3000);const old=gate.admission();
 const run=runFeedBatch(old,()=>due.promise,async id=>{seen.push(id);return {text:''}},async()=>{seen.push('save')},()=>seen.push('changed'));
 now=3000;gate.observe(false,6000);due.resolve(['one']);await run;
 assert.deepEqual(seen,[]);assert.equal(old(),false);assert.equal(gate.admission()(),true);
});
test('fresh renewal without a gap keeps an existing batch admitted',()=>{
 let now=0;const gate=createFeedGate(()=>now);gate.observe(false,3000);const old=gate.admission();
 now=2000;gate.observe(false,5000);now=3000;assert.equal(old(),true);
 now=5000;assert.equal(old(),false);
});
test('missing, invalid or already expired observation deadlines deny admission',()=>{
 let now=10;const gate=createFeedGate(()=>now);
 for(const deadline of [undefined,NaN,Infinity,10,9]){gate.observe(false,deadline);assert.equal(gate.admission()(),false)}
 gate.observe(false,20);const old=gate.admission();assert.equal(old(),true);
 now=NaN;assert.equal(old(),false);gate.observe(false,30);assert.equal(gate.admission()(),false);
});
test('the status poll supplies the dispatch-based deadline to the calendar gate',async()=>{
 let now=0;const gate=createFeedGate(()=>now),response=deferred<{blocked:null;active:string[];unread:number}>();
 const p=shellStatusPoll(()=>response.promise,async()=>[],(s,deadline)=>gate.observe(!!s.blocked,deadline),()=>gate.observe(true),()=>false,assert.fail,()=>now);
 try{const running=p.poll();await tick();now=2000;response.resolve({blocked:null,active:[],unread:0});await running;
 const old=gate.admission();assert.equal(old(),true);now=3000;assert.equal(old(),false)}finally{p.close()}
});

test('a controller-confirmed emergency stop survives healthy observations and poll cleanup',()=>{
 let now=0;const gate=createFeedGate(()=>now);
 assert.equal(gate.observeStatus(null,3000),null);const old=gate.admission();assert.equal(old(),true);
 assert.equal(gate.observeStatus('EMERGENCY_STOP_LATCHED',3000),'EMERGENCY_STOP_LATCHED');
 gate.observe(true);now=4000;
 assert.equal(gate.observeStatus('CONTROLLER_LOST',7000),'EMERGENCY_STOP_LATCHED');
 assert.equal(gate.observeStatus(null,7000),'EMERGENCY_STOP_LATCHED');
 assert.equal(old(),false);assert.equal(gate.admission()(),false);
});
test('ordinary controller denial still permits a fresh recovery without reviving old work',()=>{
 const gate=createFeedGate(()=>0);gate.observeStatus(null,3000);const old=gate.admission();
 assert.equal(gate.observeStatus('CONTROLLER_LOST',3000),'CONTROLLER_LOST');
 assert.equal(gate.observeStatus(null,3000),null);
 assert.equal(old(),false);assert.equal(gate.admission()(),true);
});
test('a confirmed controller stop prevents new calendar reads after a healthy reply',async()=>{
 const gate=createFeedGate(()=>0);let blocked:string|null=null;const observed:(string|null)[]=[],seen:string[]=[];
 const p=shellStatusPoll(async()=>({blocked,active:[],unread:0}),async()=>[],(s,deadline)=>{observed.push(gate.observeStatus(s.blocked,deadline))},()=>gate.observe(true),()=>false,assert.fail,()=>0);
 try{
  await p.poll();blocked='EMERGENCY_STOP_LATCHED';await p.poll();blocked=null;await p.poll();
  await runFeedRead(gate.admission(),async()=>{seen.push('read');return {id:'one',text:''}},async()=>{seen.push('save')});
  assert.deepEqual(seen,[]);assert.deepEqual(observed,[null,'EMERGENCY_STOP_LATCHED','EMERGENCY_STOP_LATCHED']);
 }finally{p.close()}
});

test('manual refresh waits for an automatic snapshot to finish saving',async()=>{
 const saving=deferred<void>(),seen:string[]=[];
 const automatic=runFeedBatch(()=>true,async()=>['one'],async()=>{seen.push('auto read');return {text:'old'}},async()=>{seen.push('auto save');await saving.promise;seen.push('auto saved')},()=>{});
 await tick();
 const manual=runFeedRead(()=>true,async()=>{seen.push('manual read');return {id:'one',text:'new'}},async()=>{seen.push('manual save')});
 await tick();saving.resolve();await Promise.all([automatic,manual]);
 assert.deepEqual(seen,['auto read','auto save','auto saved','manual read','manual save']);
});
test('automatic refresh cannot overtake an initial subscription or manual read',async()=>{
 const response=deferred<{id:string,text:string}>(),seen:string[]=[];
 const manual=runFeedRead(()=>true,()=>{seen.push('manual read');return response.promise},async()=>{seen.push('manual save')});
 const automatic=runFeedBatch(()=>true,async()=>['one'],async()=>{seen.push('auto read');return {text:'new'}},async()=>{seen.push('auto save')},()=>{});
 await tick();response.resolve({id:'one',text:'old'});await Promise.all([manual,automatic]);
 assert.deepEqual(seen,['manual read','manual save','auto read','auto save']);
});
test('queued refresh rechecks its original admission after denial and recovery',async()=>{
 const gate=createFeedGate(()=>0),response=deferred<{id:string,text:string}>(),seen:string[]=[];
 gate.observe(false,3000);
 const first=runFeedRead(gate.admission(),()=>response.promise,async()=>{seen.push('first save')});
 const queued=runFeedRead(gate.admission(),async()=>{seen.push('queued read');return {id:'one',text:''}},async()=>{seen.push('queued save')});
 await tick();gate.observe(true);gate.observe(false,3000);response.resolve({id:'one',text:''});await Promise.all([first,queued]);
 assert.deepEqual(seen,[]);
 await runFeedRead(gate.admission(),async()=>({id:'one',text:'fresh'}),async()=>{seen.push('fresh save')});
 assert.deepEqual(seen,['fresh save']);
});
test('provider or save failure releases the reservation for the next refresh',async()=>{
 for(const failSave of [false,true]){
  const seen:string[]=[];
  const failed=runFeedRead(()=>true,async()=>{if(!failSave)throw Error('provider');return {id:'one',text:''}},async()=>{throw Error('save')});
  const checked=assert.rejects(failed,failSave?/save/:/provider/);
  const next=runFeedRead(()=>true,async()=>({id:'one',text:'new'}),async()=>{seen.push('next save')});
  await Promise.all([checked,next]);assert.deepEqual(seen,['next save']);
 }
});

test('a queued manual read expires without releasing the active save reservation',async t=>{
 t.mock.timers.enable({apis:['setTimeout']});
 const saving=deferred<void>(),seen:string[]=[];
 const first=runFeedRead(()=>true,async()=>({id:'one',text:'old'}),async()=>{seen.push('saving');await saving.promise;seen.push('saved')});
 await tick();
 let expired=false;
 const queued=runFeedRead(()=>true,async()=>{seen.push('expired read');return {id:'one',text:''}},async()=>{seen.push('expired save')}).catch(e=>{assert.equal(e.code,'FEED_REFRESH_BUSY');expired=true});
 t.mock.timers.tick(60_000);await tick();
 const expiredWhileActive=expired;
 const next=runFeedRead(()=>true,async()=>{seen.push('next read');return {id:'one',text:'new'}},async()=>{seen.push('next save')});
 await tick();const beforeRelease=[...seen];saving.resolve();await Promise.all([first,queued,next]);
 assert.equal(expiredWhileActive,true);assert.deepEqual(beforeRelease,['saving']);assert.deepEqual(seen,['saving','saved','next read','next save']);
});
test('a busy automatic batch stops without dispatching further feeds or announcing a change',async t=>{
 t.mock.timers.enable({apis:['setTimeout']});
 const response=deferred<{id:string,text:string}>(),seen:string[]=[];
 const first=runFeedRead(()=>true,()=>response.promise,async()=>{seen.push('first save')});
 let done=false;
 const batch=runFeedBatch(()=>true,async()=>['one','two'],async id=>{seen.push(id);return {text:id}},async()=>{seen.push('auto save')},()=>{seen.push('changed')}).then(()=>{done=true});
 await tick();t.mock.timers.tick(60_000);await tick();const doneWhileActive=done;
 response.resolve({id:'one',text:'old'});await Promise.all([first,batch]);
 assert.equal(doneWhileActive,true);assert.deepEqual(seen,['first save']);
});
test('the waiting queue has a bounded capacity and preserves the original active operation',async()=>{
 const response=deferred<{id:string,text:string}>(),seen:string[]=[];
 const first=runFeedRead(()=>true,()=>response.promise,async()=>{seen.push('first save')});
 const waiting=Array.from({length:10},(_,i)=>runFeedRead(()=>true,async()=>({id:String(i),text:''}),async id=>{seen.push(id)}));
 let refused=false;
 const excess=runFeedRead(()=>true,async()=>({id:'excess',text:''}),async id=>{seen.push(id)}).catch(e=>{assert.equal(e.code,'FEED_REFRESH_BUSY');refused=true});
 await tick();const refusedWhileActive=refused;response.resolve({id:'first',text:''});await Promise.all([first,...waiting,excess]);
 assert.equal(refusedWhileActive,true);assert.deepEqual(seen,['first save',...Array.from({length:10},(_,i)=>String(i))]);
});
test('a delayed timeout callback cannot admit an over-age queued read',async t=>{
 const now=Date.now();t.mock.timers.enable({apis:['Date'],now});
 const response=deferred<{id:string,text:string}>(),seen:string[]=[];
 const first=runFeedRead(()=>true,()=>response.promise,async()=>{seen.push('first save')});
 const waiting=runFeedRead(()=>true,async()=>{seen.push('late read');return {id:'one',text:''}},async()=>{seen.push('late save')});
 const rejected=assert.rejects(waiting,{code:'FEED_REFRESH_BUSY'});
 t.mock.timers.setTime(now+60_001);response.resolve({id:'one',text:''});await Promise.all([first,rejected]);
 assert.deepEqual(seen,['first save']);
});
test('a denied queued read expires silently without reviving on recovery',async t=>{
 t.mock.timers.enable({apis:['setTimeout']});
 const gate=createFeedGate(()=>0),response=deferred<{id:string,text:string}>(),seen:string[]=[];gate.observe(false,3000);
 const first=runFeedRead(gate.admission(),()=>response.promise,async()=>{seen.push('first save')});
 let done=false;
 const queued=runFeedRead(gate.admission(),async()=>{seen.push('old read');return {id:'one',text:''}},async()=>{seen.push('old save')}).then(()=>{done=true});
 gate.observe(true);gate.observe(false,3000);t.mock.timers.tick(60_000);await tick();const doneWhileActive=done;
 response.resolve({id:'one',text:''});await Promise.all([first,queued]);assert.equal(doneWhileActive,true);assert.deepEqual(seen,[]);
});

test('invalidated queued reads do not crowd out a fresh admission during a stalled native call',async()=>{
 const gate=createFeedGate(()=>0),response=deferred<{id:string,text:string}>(),seen:string[]=[];gate.observe(false,3000);
 const first=runFeedRead(gate.admission(),()=>response.promise,async()=>{seen.push('old save')});
 const waiting=Array.from({length:10},()=>runFeedRead(gate.admission(),async()=>{seen.push('old read');return {id:'old',text:''}},async()=>{seen.push('old save')}));
 gate.observe(true);gate.observe(false,3000);
 let settled=0;for(const p of waiting)void p.then(()=>{settled++});
 const fresh=runFeedRead(gate.admission(),async()=>{seen.push('fresh read');return {id:'fresh',text:''}},async()=>{seen.push('fresh save')}).then(()=>true,()=>false);
 await tick();const settledWhileActive=settled,beforeRelease=[...seen];response.resolve({id:'old',text:''});await Promise.all([first,...waiting]);
 assert.equal(await fresh,true);assert.equal(settledWhileActive,10);assert.deepEqual(beforeRelease,[]);assert.deepEqual(seen,['fresh read','fresh save']);
});
