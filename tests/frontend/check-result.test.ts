import assert from 'node:assert/strict';
import test from 'node:test';
import {checkShowsNoFindings,confirmPracticeFix,type PracticeFixState} from '../../src/app/check-settings.ts';

const complete={checked_ms:123,findings:[],error:null,online_error:null,running:false};
const loaded={loading:false,error:''};

test('only a completed, unfiltered empty check shows no problems',()=>{
 assert.equal(checkShowsNoFindings(complete,loaded,false,false),true);
 assert.equal(checkShowsNoFindings({...complete,checked_ms:null},loaded,false,false),false);
 assert.equal(checkShowsNoFindings({...complete,findings:[{key:'ignored'}]},loaded,false,false),false);
 assert.equal(checkShowsNoFindings(complete,loaded,false,true),false);
});
test('failed or incomplete local and online checks do not show a clean result',()=>{
 assert.equal(checkShowsNoFindings({...complete,error:'CHECK_FAILED'},loaded,false,false),false);
 assert.equal(checkShowsNoFindings({...complete,online_error:'CHECK_TOO_MANY_FILES'},loaded,false,false),false);
 assert.equal(checkShowsNoFindings({...complete,online_error:'OFFLINE'},loaded,false,false),false);
});
test('a stale result cannot show a clean check during a refresh, failure or new run',()=>{
 assert.equal(checkShowsNoFindings(complete,{...loaded,loading:true},false,false),false);
 assert.equal(checkShowsNoFindings(complete,{...loaded,error:'IPC_FAILED'},false,false),false);
 assert.equal(checkShowsNoFindings(complete,loaded,true,false),false);
 assert.equal(checkShowsNoFindings({...complete,running:true},loaded,false,false),false);
});

const practice={git:true,branch:'work',head:'a'.repeat(40),protected:false,fix:{id:'fix-1',files:['package.json','src/x.ts']}};
test('practice fix accepts only the exact freshly read approval snapshot',async()=>{
 let calls=0;
 const approve=(fresh:PracticeFixState)=>confirmPracticeFix(practice,async()=>true,async()=>{calls++;return fresh},()=>true);
 assert.equal(await approve(practice),true);
 for(const change of [{branch:'other'},{head:'b'.repeat(40)},{protected:true},{git:false},{fix:null},{fix:{id:'fix-2',files:practice.fix.files}},{fix:{id:'fix-1',files:['package.json']}},{fix:{id:'fix-1',files:['src/x.ts','package.json']}}]){
  await assert.rejects(approve({...practice,...change}),/CI_OUTDATED/);
 }
 assert.equal(calls,9);
});
test('practice approval does not read or dispatch after cancel or closing the view',async()=>{
 const forbidden=async()=>{throw Error('unexpected read')};
 assert.equal(await confirmPracticeFix(practice,async()=>false,forbidden,()=>true),false);
 let live=true;
 assert.equal(await confirmPracticeFix(practice,async()=>{live=false;return true},forbidden,()=>live),false);
 live=true;
 assert.equal(await confirmPracticeFix(practice,async()=>true,async()=>{live=false;return practice},()=>live),false);
});
test('practice approval fails closed on missing state and read failure',async()=>{
 await assert.rejects(confirmPracticeFix(practice,async()=>true,async()=>({...practice,head:''}),()=>true),/CI_OUTDATED/);
 await assert.rejects(confirmPracticeFix(practice,async()=>true,async()=>{throw Error('IPC_FAILED')},()=>true),/IPC_FAILED/);
 await assert.rejects(confirmPracticeFix({...practice,fix:null},async()=>true,async()=>practice,()=>true),/CI_OUTDATED/);
});
