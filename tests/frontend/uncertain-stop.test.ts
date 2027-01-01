import assert from 'node:assert/strict';
import {test} from 'node:test';
import {controllerMutationAllowed} from '../../src/command-center.ts';

const normalSupervisor={stop_state:'STARTUP_DENY',stop_latched:true,dispatch_allowed:false};
test('an uncertain pre-stop outcome denies ordinary dashboard mutations even for a retained terminal view',()=>{
 for(const status of ['FAILED','INTERRUPTED','CANCELLED','READY','BLOCKED']){
  assert.equal(controllerMutationAllowed(normalSupervisor,{status,error:'ADMITTED_BEFORE_STOP_OUTCOME_UNCERTAIN'}),false,status);
 }
});
test('a healthy observation or an ordinary model failure still permits normal preview controls',()=>{
 assert.equal(controllerMutationAllowed(normalSupervisor,{status:'IDLE',error:null}),true);
 assert.equal(controllerMutationAllowed(normalSupervisor,{status:'FAILED',error:'MODEL_RECOVERY_EXHAUSTED'}),true);
 assert.equal(controllerMutationAllowed(normalSupervisor,{status:'FAILED',error:'CONTROLLER_LOST'}),false);
});
