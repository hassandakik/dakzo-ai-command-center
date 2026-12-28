import assert from 'node:assert/strict';
import test from 'node:test';
import {requirePatchView} from '../../src/patch-view.ts';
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
