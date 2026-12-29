import assert from 'node:assert/strict';
import test from 'node:test';
import {checkSettingsSession,readCheckSettings,type CheckSettings} from '../../src/app/check-settings.ts';

const settings:CheckSettings={every:60,online:false,max_lines:800};
const deferred=<T>()=>Promise.withResolvers<T>();

test('a non-consent setting change preserves fresh online opt-out and other fields',async()=>{
 const writes:CheckSettings[]=[];
 const session=checkSettingsSession(async()=>settings,async s=>{writes.push(s)});
 assert.equal(await session.change({every:1440}),true);
 assert.deepEqual(writes,[{every:1440,online:false,max_lines:800}]);
});
test('closing a project while reading prevents any write, including online opt-in',async()=>{
 const pending=deferred<CheckSettings>();let writes=0;
 const session=checkSettingsSession(()=>pending.promise,async()=>{writes++});
 const change=session.change({online:true});session.close();pending.resolve(settings);
 assert.equal(await change,false);assert.equal(writes,0);
 assert.equal(await session.change({online:true}),false);
});
test('concurrent settings actions are refused while the first read or write is pending',async()=>{
 const pending=deferred<CheckSettings>(),write=deferred<void>();const writes:CheckSettings[]=[];
 const session=checkSettingsSession(()=>pending.promise,async s=>{writes.push(s);await write.promise});
 const first=session.change({max_lines:1500});assert.equal(session.busy,true);
 assert.equal(await session.change({online:true}),false);pending.resolve(settings);await Promise.resolve();
 assert.equal(await session.change({every:1440}),false);write.resolve();
 assert.equal(await first,true);assert.equal(session.busy,false);assert.deepEqual(writes,[{...settings,max_lines:1500}]);
});
test('late write completion cannot report success to a closed view',async()=>{
 const write=deferred<void>();let calls=0;
 const session=checkSettingsSession(async()=>settings,()=>{calls++;return write.promise});
 const change=session.change({every:0});await Promise.resolve();assert.equal(calls,1);
 session.close();write.resolve();assert.equal(await change,false);
});
test('live errors are reported and the session can retry; closed errors are suppressed',async()=>{
 let calls=0;const session=checkSettingsSession(async()=>settings,async()=>{if(++calls===1)throw Error('synthetic')});
 await assert.rejects(session.change({every:0}),/synthetic/);assert.equal(session.busy,false);
 assert.equal(await session.change({every:0}),true);
 const pending=deferred<CheckSettings>();const old=checkSettingsSession(()=>pending.promise,assert.fail);
 const change=old.change({online:true});old.close();pending.reject(Error('old'));assert.equal(await change,false);
});

test('remount of the same project waits for an in-flight opt-in before reading and saving opt-out',async()=>{
 let stored={...settings};const started=deferred<void>(),finish=deferred<void>();const seen:string[]=[];
 const old=checkSettingsSession(async()=>stored,async s=>{seen.push('old write');started.resolve();await finish.promise;stored=s},'project-a');
 const optIn=old.change({online:true});await started.promise;old.close();
 const fresh=checkSettingsSession(async()=>{seen.push('fresh read');return stored},async s=>{seen.push('fresh write');stored=s},'project-a');
 const optOut=fresh.change({online:false});
 await new Promise<void>(r=>setImmediate(r));const before=[...seen];
 finish.resolve();await Promise.all([optIn,optOut]);
 assert.deepEqual(before,['old write']);
 assert.deepEqual(seen,['old write','fresh read','fresh write']);assert.equal(stored.online,false);
});
test('closed queued sessions are skipped, other projects can proceed, and a failed predecessor releases the queue',async()=>{
 const started=deferred<void>(),finish=deferred<void>();const seen:string[]=[];
 const old=checkSettingsSession(async()=>settings,async()=>{started.resolve();await finish.promise;throw Error('write failed')},'project-a');
 const first=old.change({online:true});const rejected=assert.rejects(first,/write failed/);await started.promise;
 const closed=checkSettingsSession(async()=>{seen.push('closed read');return settings},async()=>{seen.push('closed write')},'project-a');
 const queued=closed.change({every:0});closed.close();
 const fresh=checkSettingsSession(async()=>{seen.push('fresh read');return settings},async()=>{seen.push('fresh write')},'project-a');
 const next=fresh.change({max_lines:1500});
 const other=checkSettingsSession(async()=>settings,async()=>{seen.push('other write')},'project-b');
 await other.change({online:true});const before=[...seen];finish.resolve();await rejected;
 assert.equal(await queued,false);assert.equal(await next,true);
 assert.deepEqual(before,['other write']);assert.deepEqual(seen,['other write','fresh read','fresh write']);
});

test('a remounted project does not display opt-out while an older opt-in is still saving',async()=>{
 let stored={...settings};const started=deferred<void>(),finish=deferred<void>();let reads=0;
 const old=checkSettingsSession(async()=>stored,async s=>{started.resolve();await finish.promise;stored=s},'project-display');
 const optIn=old.change({online:true});await started.promise;old.close();
 const view=readCheckSettings('project-display',async()=>{reads++;return stored});
 await new Promise<void>(r=>setImmediate(r));const before=reads;
 finish.resolve();await optIn;const shown=await view;
 assert.equal(before,0);assert.equal(shown.online,true);
});
test('a view read follows queued writes even when a successor is queued after the read started',async()=>{
 let stored={...settings};const started=deferred<void>(),finish=deferred<void>(),nextStarted=deferred<void>(),nextFinish=deferred<void>();let reads=0;
 const old=checkSettingsSession(async()=>stored,async s=>{started.resolve();await finish.promise;stored=s},'project-display');
 const optIn=old.change({online:true});await started.promise;old.close();
 const view=readCheckSettings('project-display',async()=>{reads++;return stored});
 const fresh=checkSettingsSession(async()=>stored,async s=>{nextStarted.resolve();await nextFinish.promise;stored=s},'project-display');
 const optOut=fresh.change({online:false});finish.resolve();await nextStarted.promise;
 const before=reads;nextFinish.resolve();await Promise.all([optIn,optOut]);const shown=await view;
 assert.equal(before,0);assert.equal(shown.online,false);
});
test('a waiting display read does not block other projects and resumes after a failed write',async()=>{
 const started=deferred<void>(),finish=deferred<void>();let reads=0;
 const old=checkSettingsSession(async()=>settings,async()=>{started.resolve();await finish.promise;throw Error('failed')},'project-display');
 const write=old.change({online:true});const rejected=assert.rejects(write,/failed/);await started.promise;
 const view=readCheckSettings('project-display',async()=>{reads++;return settings});
 const other=await readCheckSettings('other-project',async()=>({...settings,online:true}));const before=reads;
 finish.resolve();await rejected;assert.deepEqual(await view,settings);assert.equal(before,0);assert.equal(other.online,true);
});

test('a delayed display snapshot cannot revive online access after a newer opt-out completes',async()=>{
 let stored={...settings,online:true},reads=0;
 const first=deferred<CheckSettings>();
 const view=readCheckSettings('overlap',()=>++reads===1?first.promise:Promise.resolve(stored));
 const old=stored;
 const session=checkSettingsSession(async()=>stored,async s=>{stored=s},'overlap');
 await session.change({online:false});first.resolve(old);
 assert.equal((await view).online,false);assert.equal(reads,2);
});
test('a read invalidated during IPC waits for the new write and returns the committed settings',async()=>{
 let stored={...settings},reads=0;
 const first=deferred<CheckSettings>(),finish=deferred<void>(),started=deferred<void>();
 const view=readCheckSettings('overlap',()=>++reads===1?first.promise:Promise.resolve(stored));
 const session=checkSettingsSession(async()=>stored,async s=>{started.resolve();await finish.promise;stored=s},'overlap');
 const write=session.change({online:true});await started.promise;first.resolve(stored);
 let settled=false;void view.then(()=>{settled=true});await new Promise<void>(r=>setImmediate(r));const early=settled;
 finish.resolve();await write;
 assert.equal(early,false);assert.equal((await view).online,true);assert.equal(reads,2);
});
test('overlapping display readers retry independently; a different project is not invalidated',async()=>{
 let stored={...settings,online:true},aReads=0,bReads=0,otherReads=0;
 const a=deferred<CheckSettings>(),b=deferred<CheckSettings>(),other=deferred<CheckSettings>();
 const one=readCheckSettings('overlap',()=>++aReads===1?a.promise:Promise.resolve(stored));
 const two=readCheckSettings('overlap',()=>++bReads===1?b.promise:Promise.resolve(stored));
 const separate=readCheckSettings('separate',()=>{otherReads++;return other.promise});
 const old=stored;await checkSettingsSession(async()=>stored,async s=>{stored=s},'overlap').change({online:false});
 a.resolve(old);b.resolve(old);other.resolve(old);
 assert.equal((await one).online,false);assert.equal((await two).online,false);assert.equal((await separate).online,true);
 assert.deepEqual([aReads,bReads,otherReads],[2,2,1]);
});
test('an invalidated read error is retried but a current read error is surfaced',async()=>{
 let stored={...settings},reads=0;const first=deferred<CheckSettings>();
 const view=readCheckSettings('overlap',()=>++reads===1?first.promise:Promise.resolve(stored));
 const result=view.catch(e=>e);
 await checkSettingsSession(async()=>stored,async s=>{stored=s},'overlap').change({online:true});
 first.reject(Error('obsolete read'));assert.deepEqual(await result,stored);assert.equal(reads,2);
 await assert.rejects(readCheckSettings('overlap',async()=>{throw Error('current read')}),/current read/);
});
