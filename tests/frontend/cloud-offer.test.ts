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
