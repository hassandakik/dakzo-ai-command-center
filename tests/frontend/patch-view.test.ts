import assert from 'node:assert/strict';
import test from 'node:test';
import {requirePatchView,patchConsentScope,currentPatchConsent} from '../../src/patch-view.ts';
const validation={status:'VALIDATED',syntax_ok:true,exit_code:0,elapsed_ms:12,tests:[{name:'test_known',passed:true}],evidence_sha256:'a'};
const summary={proposal_run_id:'proposal',proposal_sha256:'a',original_failed_sha256:'b',prior_validation_sha256:'c',
 approval_sha256:'d',plan_sha256:'e',target:'fixture.py',unified_diff:'--- a\n+++ b',preimage_sha256:'f',postimage_sha256:'g',
 current_manifest_sha256:'h',apply_sha256:null,rollback_sha256:null,validation};
const view={run_id:'run',status:'READY',review_only:false,authorization_closed:false,can_apply:true,can_validate:false,can_rollback:false,summary,error:null};
test('patch view accepts native nullable and populated observations',()=>{
 for(const v of [view,{...view,summary:null,can_apply:false},{...view,summary:{...summary,validation:null}},{...view,summary:{...summary,validation:{...validation,exit_code:-1,syntax_ok:false}}}])assert.equal(requirePatchView(v),v);
});
test('patch view rejects non-boolean controls and malformed top-level values',()=>{
 for(const v of [null,[],{...view,status:42},{...view,error:{}},...['review_only','authorization_closed','can_apply','can_validate','can_rollback'].map(k=>({...view,[k]:'false'}))])assert.throws(()=>requirePatchView(v),/malformed/);
});
test('patch view rejects malformed summary and diff before rendering',()=>{
 for(const s of [[],{...summary,unified_diff:null},{...summary,approval_sha256:4},{...summary,apply_sha256:false},{...summary,rollback_sha256:{}},{...summary,target:{}}])assert.throws(()=>requirePatchView({...view,summary:s}),/malformed/);
});
test('patch view rejects malformed validation results and test evidence',()=>{
 for(const v of [{...validation,tests:null},{...validation,tests:[{name:'test',passed:'false'}]},{...validation,tests:[null]}, {...validation,status:{}},{...validation,syntax_ok:1},{...validation,exit_code:2147483648},{...validation,elapsed_ms:-1},{...validation,evidence_sha256:null}])assert.throws(()=>requirePatchView({...view,summary:{...summary,validation:v}}),/malformed/);
});

const supervisor={controller_pid:123,stop_generation:4,stop_state:'STARTUP_DENY',stop_latched:true,dispatch_allowed:false};
test('patch consent remains current only for the same exact observed scope',()=>{
 const scope=patchConsentScope(view,supervisor,'apply');assert.notEqual(scope,null);
 const binding={action:'apply' as const,scope:scope!};
 assert.equal(currentPatchConsent(binding,{...view,summary:{...summary}},{...supervisor}),'apply');
 for(const changed of [{...view,run_id:'replacement'},{...view,status:'changed'},
  ...['approval_sha256','target','unified_diff','current_manifest_sha256','preimage_sha256','postimage_sha256','proposal_sha256','plan_sha256'].map(key=>({...view,summary:{...summary,[key]:'changed'}})),
  {...view,summary:{...summary,apply_sha256:'new'}},{...view,summary:{...summary,validation:{...validation,evidence_sha256:'new'}}}])
  assert.equal(currentPatchConsent(binding,changed,supervisor),null);
 for(const changed of [{...supervisor,controller_pid:124},{...supervisor,stop_generation:5}])assert.equal(currentPatchConsent(binding,view,changed),null);
});
test('patch consent is never current for a denied, unavailable or different action',()=>{
 const binding={action:'apply' as const,scope:patchConsentScope(view,supervisor,'apply')!};
 for(const unavailable of [null,{...view,summary:null},{...view,can_apply:false,can_validate:true},{...view,authorization_closed:true},{...view,review_only:true}])assert.equal(currentPatchConsent(binding,unavailable,supervisor),null);
 for(const unavailable of [null,{...supervisor,stop_state:'EMERGENCY_STOPPED'},{...supervisor,stop_latched:false},{...supervisor,dispatch_allowed:true}])assert.equal(currentPatchConsent(binding,view,unavailable),null);
 assert.equal(patchConsentScope(view,supervisor,'validate'),null);
 const next={...view,can_apply:false,can_validate:true};const scope=patchConsentScope(next,supervisor,'validate');assert.notEqual(scope,null);
 assert.equal(currentPatchConsent({action:'validate',scope:scope!},next,supervisor),'validate');
});
