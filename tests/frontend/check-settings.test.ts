import assert from 'node:assert/strict';
import test from 'node:test';
import {checkSettingsSession,type CheckSettings} from '../../src/app/check-settings.ts';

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
