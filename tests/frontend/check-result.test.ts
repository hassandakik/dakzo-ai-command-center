import assert from 'node:assert/strict';
import test from 'node:test';
import {checkShowsNoFindings} from '../../src/app/check-settings.ts';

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
