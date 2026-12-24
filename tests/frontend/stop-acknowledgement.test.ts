import assert from 'node:assert/strict';
import test from 'node:test';
import {requestDevelopmentCancellation} from '../../src/command-center.ts';

test('resolved native state-lock failure is not a cancellation acknowledgement',async()=>{
 let calls=0;
 const response={status:'FAILED',error:'DEVELOPMENT_STATE_UNAVAILABLE'};
 await assert.rejects(requestDevelopmentCancellation(async()=>{calls++;return response}),/acknowledgement unavailable/);
 assert.equal(calls,1);
});

test('acknowledged requests preserve the actual view without claiming termination',async()=>{
 for(const status of ['IDLE','READY','BLOCKED','INTERRUPTED','COMPLETED','ROLLED_BACK','FAILED','CANCELLED','CANCELLING']){
  const response={status,error:status==='FAILED'?'MODEL_UNAVAILABLE':null,run_id:'retained'};
  assert.equal(await requestDevelopmentCancellation(async()=>response),response,status);
 }
});

test('unexpected active or malformed responses are not stop acknowledgements',async()=>{
 for(const response of [null,undefined,{},'CANCELLED',{status:'CANCELLED'},{status:'CANCELLING',error:12},{status:'PLANNING',error:null},{status:'UNKNOWN',error:null}]){
  await assert.rejects(requestDevelopmentCancellation(async()=>response),/acknowledgement unavailable/);
 }
});

test('transport rejection remains a rejection and is not converted to acknowledgement',async()=>{
 const failure=new Error('IPC unavailable');
 await assert.rejects(requestDevelopmentCancellation(async()=>{throw failure}),error=>error===failure);
});
