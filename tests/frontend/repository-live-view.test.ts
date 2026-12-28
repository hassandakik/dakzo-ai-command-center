import assert from 'node:assert/strict';
import test from 'node:test';
import {requireRepositoryLiveView} from '../../src/registry-view.ts';

const ready={run_id:'live',source_run_id:'source',prior_run_id:'prior',model:'model',model_digest:'a'.repeat(64),review_only:false,can_start:true,status:'READY',phase:'NOT_STARTED',requests_sent:0,total_requests:1,elapsed_ms:0,run_seconds:180,request_seconds:60,context_tokens:1024,output_tokens:128,ai_status:null,ai_checks:null,deterministic_checks:null,risk_result:null,recommendations:[],cancellation_requested:false,cancelled_in_flight:false,client_request_ended:false,provider_compute_stopped_verified:false,source_snapshot_unchanged:null,evidence_sha256:null,evidence_verified:false,error:null};
test('live repository accepts native ready and signed negative risk results',()=>{
 assert.equal(requireRepositoryLiveView(ready),ready);
 const complete={...ready,review_only:true,can_start:false,status:'COMPLETE',phase:'FINISHED',requests_sent:1,ai_status:'PASSED',ai_checks:4,deterministic_checks:4,risk_result:-20,recommendations:['inert recommendation'],source_snapshot_unchanged:true,evidence_verified:true,evidence_sha256:'b'.repeat(64)};
 assert.equal(requireRepositoryLiveView(complete),complete);
});
test('live repository rejects malformed render fields and counts',()=>{
 for(const bad of [null,[],{}, {...ready,phase:{}},{...ready,status:[]},{...ready,source_run_id:null},{...ready,prior_run_id:{}},{...ready,model_digest:[]},{...ready,requests_sent:-1},{...ready,total_requests:0x100000000},{...ready,elapsed_ms:NaN},{...ready,context_tokens:1.5},{...ready,output_tokens:Infinity},{...ready,ai_status:{}},{...ready,ai_checks:-1},{...ready,deterministic_checks:undefined},{...ready,risk_result:1.5},{...ready,recommendations:null},{...ready,recommendations:[{}]},{...ready,error:{}}])assert.throws(()=>requireRepositoryLiveView(bad),/malformed/);
});
test('live repository rejects truthy substitutes for consent and evidence flags',()=>{
 for(const key of ['review_only','can_start','cancellation_requested','cancelled_in_flight','client_request_ended','provider_compute_stopped_verified','source_snapshot_unchanged','evidence_verified'])assert.throws(()=>requireRepositoryLiveView({...ready,[key]:'false'}),/malformed/);
 assert.throws(()=>requireRepositoryLiveView({...ready,evidence_sha256:{}}),/malformed/);
});
