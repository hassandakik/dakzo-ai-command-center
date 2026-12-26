import assert from 'node:assert/strict';
import test from 'node:test';
import {offersCloud} from '../../src/app/cloud-offer.ts';
import {ceiling,dollars} from '../../src/app/money.ts';

const m=(status:string,error:string|null=null)=>({role:'assistant',status,error}) as Parameters<typeof offersCloud>[0];
const r=(more:object={})=>({feedback:0,...more}) as Parameters<typeof offersCloud>[1];
test('a cloud AI is offered only where a stronger model could help',()=>{
 assert.equal(offersCloud(m('failed','ANSWER_UNREADABLE'),r()),true);assert.equal(offersCloud(m('failed','NO_LOCAL_MODELS'),r()),true);
 assert.equal(offersCloud(m('done'),r({feedback:-1})),true);assert.equal(offersCloud(m('done'),r({verdict:{state:'failed'}})),true);
 for(const e of ['EMERGENCY_STOP_LATCHED','ASSISTANT_STORE_FULL','PERMISSION_OFF'])assert.equal(offersCloud(m('failed',e),r()),false,e);
 assert.equal(offersCloud(m('done'),r()),false);assert.equal(offersCloud(m('stopped','CANCELLED'),r()),false);
 // Not after an answer that already came from one.
 assert.equal(offersCloud(m('failed','CLOUD_UNSURE'),r({cloud:{to:'claude'}})),false);
});
test('a highest amount is never shown lower than it is',()=>{assert.equal(ceiling(162_000_001),'$0.17');assert.equal(dollars(6_000_000),'$0.0060');assert.equal(dollars(0),'$0.00')});

test('safety, authorization, recovery and unknown failures do not offer a paid fallback',()=>{
 for(const code of ['CONTROLLER_LOST','RECOVERY_BLOCKED','CONTAINER_RECOVERY_PENDING','CONTAINER_RECOVERY_FAILED','DEVELOPMENT_STATE_UNAVAILABLE','APP_LOCKED','CHAT_HELD','REJECTED_BY_OWNER','TIME_LIMIT_REACHED','TOKEN_LIMIT_REACHED','STEP_LIMIT_REACHED','CANCELLED','AUTHORIZATION_REQUIRED','AUTHORIZATION_REJECTED','COMMIT_NEEDS_REVIEW','UNKNOWN_ERROR',null,'']){
  assert.equal(offersCloud(m('failed',code),r({feedback:-1})),false,String(code));
 }
});
test('interrupted or contradictory message states are not evidence for a cloud recommendation',()=>{
 for(const status of ['interrupted','stopped','streaming','unknown'])assert.equal(offersCloud(m(status),r({feedback:-1,verdict:{state:'failed'}})),false,status);
 assert.equal(offersCloud(m('done','CONTROLLER_LOST'),r({feedback:-1})),false);
});
test('known local model and transport failures still allow the advisory option',()=>{
 for(const code of ['ANSWER_UNREADABLE','NO_LOCAL_MODELS','NO_VISION_MODEL','MODEL_UNAVAILABLE','LOCAL_SERVER_UNAVAILABLE','MODEL_OUT_OF_MEMORY','MODEL_TOOLS_UNSUPPORTED','MODEL_USED_NO_TOOL','TIMEOUT','TRANSPORT_ERROR','RESPONSE_INCOMPLETE','EMPTY_RESPONSE','SERVER_REJECTED','INVALID_JSON','RESPONSE_LIMIT'])assert.equal(offersCloud(m('failed',code),r()),true,code);
});
