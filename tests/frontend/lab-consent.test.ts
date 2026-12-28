import assert from 'node:assert/strict';
import test from 'node:test';
import {labConsentScope,retainLabConsent,type LabKind} from '../../src/lab-consent.ts';
const supervisor={controller_pid:123,stop_generation:4,stop_state:'STARTUP_DENY',stop_latched:true,dispatch_allowed:false};
const ready={run_id:'run',can_start:true,review_only:false};
const dashboard={...ready,mode:'hold',stop_generation:0,stop_latched:true,task_id:null,error:null};
const model={...ready,model:'model',model_digest:'digest',status:'READY',phase:'IDLE',current_case:0,completed_cases:0,passed_cases:0,cases:[],server_version:null,model_info:null,elapsed_ms:0,cancellation_requested:false,cancelled_while_waiting_for_generation:false,client_request_ended:false,provider_compute_stopped_verified:false,evidence_verified:false,evidence_sha256:null,error:null,mode:'evaluate',total_cases:4,case_budget_seconds:60,run_budget_seconds:180};
const repository={...ready,model:'model',model_digest:'digest',status:'READY',phase:'AWAITING_CONSENT',requests_sent:0,elapsed_ms:0,ai_status:null,ai_checks:null,deterministic_checks:null,risk_result:null,recommendations:[],cancellation_requested:false,cancelled_in_flight:false,client_request_ended:false,provider_compute_stopped_verified:false,source_snapshot_unchanged:null,evidence_verified:false,evidence_sha256:null,error:null,source_run_id:'source',prior_run_id:'prior',total_requests:2,run_seconds:180,request_seconds:60,context_tokens:1024,output_tokens:192};
const labs=[['dashboard',dashboard],['model',model],['repository',repository]] as const;
test('lab consent survives identical observations but never a changed controller or run',()=>{
 for(const [kind,view] of labs){
  const scope=labConsentScope(kind,view,supervisor);assert.notEqual(scope,null);
  assert.equal(retainLabConsent(scope,kind,{...view},{...supervisor}),scope);
  assert.equal(retainLabConsent(null,kind,view,supervisor),null);
  assert.equal(retainLabConsent(scope,kind,{...view,run_id:'different'},supervisor),null);
  for(const changed of [{...supervisor,controller_pid:124},{...supervisor,stop_generation:5},{...supervisor,stop_state:'EMERGENCY_STOPPED'},{...supervisor,stop_latched:false},{...supervisor,dispatch_allowed:true},null])assert.equal(retainLabConsent(scope,kind,view,changed),null);
  for(const changed of [{...view,can_start:false},{...view,review_only:true},{...view,can_start:'true'},null])assert.equal(retainLabConsent(scope,kind,changed,supervisor),null);
 }
});
test('lab consent is bound to the selected worker action and its generation',()=>{
 const scope=labConsentScope('dashboard',dashboard,supervisor);assert.notEqual(scope,null);
 for(const changed of [{...dashboard,mode:'count'},{...dashboard,stop_generation:1},{...dashboard,mode:'other'}])assert.equal(retainLabConsent(scope,'dashboard',changed,supervisor),null);
});
test('model consent is bound to the pinned model, probe and budget',()=>{
 const scope=labConsentScope('model',model,supervisor);assert.notEqual(scope,null);
 for(const [key,value] of Object.entries({model:'replacement',model_digest:'new',status:'RUNNING',phase:'RUNNING',mode:'cancel',total_cases:1,case_budget_seconds:61,run_budget_seconds:181}))assert.equal(retainLabConsent(scope,'model',{...model,[key]:value},supervisor),null);
});
test('repository consent is bound to source and prior analysis, model and budget',()=>{
 const scope=labConsentScope('repository',repository,supervisor);assert.notEqual(scope,null);
 for(const [key,value] of Object.entries({source_run_id:'new',prior_run_id:'new',model:'replacement',model_digest:'new',status:'RUNNING',phase:'RUNNING',total_requests:3,run_seconds:181,request_seconds:61,context_tokens:1025,output_tokens:193}))assert.equal(retainLabConsent(scope,'repository',{...repository,[key]:value},supervisor),null);
});
test('consent cannot cross lab families or survive a denied observation followed by readiness',()=>{
 for(const [kind,view] of labs){
  const scope=labConsentScope(kind,view,supervisor);assert.notEqual(scope,null);
  for(const [other,otherView] of labs)if(kind!==other)assert.equal(retainLabConsent(scope,other,otherView,supervisor),null);
  const revoked=retainLabConsent(scope,kind,{...view,can_start:false},supervisor);
  assert.equal(retainLabConsent(revoked,kind,view,supervisor),null);
 }
});
test('dashboard consent rejects readiness contradicted by native task, latch or error fields',()=>{
 const scope=labConsentScope('dashboard',dashboard,supervisor);assert.notEqual(scope,null);
 for(const changed of [{...dashboard,stop_latched:false},{...dashboard,task_id:'existing'},{...dashboard,error:'unavailable'},{...dashboard,task_id:undefined}]){
  assert.equal(labConsentScope('dashboard',changed,supervisor),null);
  assert.equal(retainLabConsent(scope,'dashboard',changed,supervisor),null);
 }
});
test('model readiness must describe an untouched native evaluation',()=>{
 const scope=labConsentScope('model',model,supervisor);assert.notEqual(scope,null);
 for(const [key,value] of Object.entries({status:'RUNNING',phase:'CHECKING_LOCAL_MODEL',current_case:1,completed_cases:1,passed_cases:1,cases:[{}],elapsed_ms:1,cancellation_requested:true,cancelled_while_waiting_for_generation:true,client_request_ended:true,provider_compute_stopped_verified:true,evidence_verified:true,evidence_sha256:'old',error:'unavailable',server_version:'old',model_info:{}})){
  assert.equal(labConsentScope('model',{...model,[key]:value},supervisor),null,key);
  assert.equal(retainLabConsent(scope,'model',{...model,[key]:value},supervisor),null,key);
 }
 assert.equal(labConsentScope('model',{...model,error:undefined},supervisor),null);
});
test('repository readiness must describe an untouched native analysis',()=>{
 const scope=labConsentScope('repository',repository,supervisor);assert.notEqual(scope,null);
 for(const [key,value] of Object.entries({status:'RUNNING',phase:'REVIEW',requests_sent:1,elapsed_ms:1,ai_status:'PASSED',ai_checks:0,deterministic_checks:0,risk_result:0,recommendations:['old'],cancellation_requested:true,cancelled_in_flight:true,client_request_ended:true,provider_compute_stopped_verified:true,source_snapshot_unchanged:true,evidence_verified:true,evidence_sha256:'old',error:'unavailable'})){
  assert.equal(labConsentScope('repository',{...repository,[key]:value},supervisor),null,key);
  assert.equal(retainLabConsent(scope,'repository',{...repository,[key]:value},supervisor),null,key);
 }
 assert.equal(labConsentScope('repository',{...repository,error:undefined},supervisor),null);
});
