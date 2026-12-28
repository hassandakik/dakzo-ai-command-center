import assert from 'node:assert/strict';
import test from 'node:test';
import {labConsentScope,retainLabConsent,type LabKind} from '../../src/lab-consent.ts';
const supervisor={controller_pid:123,stop_generation:4,stop_state:'STARTUP_DENY',stop_latched:true,dispatch_allowed:false};
const ready={run_id:'run',can_start:true,review_only:false};
const dashboard={...ready,mode:'hold',stop_generation:0,stop_latched:true,task_id:null,error:null};
const model={...ready,model:'model',model_digest:'digest',status:'READY',phase:'NOT_STARTED',mode:'evaluate',total_cases:4,case_budget_seconds:60,run_budget_seconds:180};
const repository={...ready,model:'model',model_digest:'digest',status:'READY',phase:'NOT_STARTED',source_run_id:'source',prior_run_id:'prior',total_requests:2,run_seconds:180,request_seconds:60,context_tokens:1024,output_tokens:192};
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
