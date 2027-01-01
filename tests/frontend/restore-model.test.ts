import test from 'node:test';
import assert from 'node:assert/strict';
import {restoreEarlierModel} from '../../src/app/model-download.ts';
const backup='fixture:backup',shown={back:[backup],loading:null,error:null};
const yes=async()=>true,never=async()=>assert.fail('unexpected restore');
test('restore only after current backup list is rechecked',async()=>{
 const steps:string[]=[];
 assert.equal(await restoreEarlierModel(backup,shown,async()=>{steps.push('confirm');return true},async()=>{steps.push('refresh');return shown},()=>true,async()=>{steps.push('apply')}),'restored');
 assert.deepEqual(steps,['confirm','refresh','apply']);
});
test('stale, ambiguous, busy or failed backup list cannot restore',async()=>{
 for(const fresh of [{...shown,back:[]},{...shown,back:[backup,backup]},{...shown,loading:{}},{...shown,error:'failed'}]){
  assert.equal(await restoreEarlierModel(backup,shown,yes,async()=>fresh,()=>true,never),'stale');
 }
});
test('restriction during confirmation or refresh prevents dispatch',async()=>{
 let allowed=true;
 assert.equal(await restoreEarlierModel(backup,shown,async()=>{allowed=false;return true},never,()=>allowed,never),'stale');
 allowed=true;
 assert.equal(await restoreEarlierModel(backup,shown,yes,async()=>{allowed=false;return shown},()=>allowed,never),'stale');
});
test('cancelled confirmation does not refresh or dispatch',async()=>{
 assert.equal(await restoreEarlierModel(backup,shown,async()=>false,never,()=>true,never),'cancelled');
});
test('refresh errors propagate without restoring',async()=>{
 await assert.rejects(restoreEarlierModel(backup,shown,yes,async()=>{throw Error('offline')},()=>true,never),/offline/);
});
