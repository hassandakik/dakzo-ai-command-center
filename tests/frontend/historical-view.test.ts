import assert from 'node:assert/strict';
import test from 'node:test';
import {requireRepositoryReview,requireRealSourceReview} from '../../src/historical-view.ts';
const repo={source_run_id:'s',analysis_run_id:'a',single_run_id:'b',focused_run_id:'c',source_evidence_sha256:'h',source_manifest_sha256:'h',source_context_sha256:'h',analysis_evidence_sha256:'h',single_evidence_sha256:'h',focused_evidence_sha256:'h',model:'local',model_digest:'h',source_bytes:20,context_bytes:30,files:[{relative_path:'src/a.py',bytes:20,lines:2,sha256:'h'}],analysis_checks_passed:1,single_model_status:'FAILED',single_model_checks:1,focused_model_status:'FAILED',focused_model_checks:2,deterministic_checks:4,comparisons:[{label:'check',single_ai:false,focused_ai:true,deterministic:true}],module:'pricing',symbol:'discount',main_import_line:1,test_import_line:2,existing_percent:10,assertion_line:3,has_twenty_test:false,twenty_expected:80,risk_result:-20,return_line:4,percent_validated:false,recommendations:['review']};
const real={source_run_id:'s',source_commit:'c',source_evidence_sha256:'h',source_manifest_sha256:'h',analysis_run_id:'a',analysis_commit:'c',analysis_evidence_sha256:'h',audit_commit:'c',model:'local',model_digest:'h',elapsed_ms:10,completed_requests:1,source_bytes:20,source_lines:2,lexical_candidates:1,original_ai_status:'FAILED',strict_checks:0,total_checks:1,notation_only:1,exact_or_source_spelling:1,substantive_errors:0,verified_source_facts:1,files:[{source_path:'src/a.rs',git_blob_oid:'h',bytes:20,lines:2,sha256:'h',lexical_candidates:1}],facts:[{case_id:'case',source_path:'src/a.rs',field:'first_fact',source_line:1,source_line_sha256:'h',canonical_value:'a',source_spelling:'A',observed_value:null,observed_line:null,classification:'NOTATION_ONLY'}]};
const view=(summary:unknown)=>({run_id:'run',status:'COMPLETE',review_only:true,evidence_sha256:'h',summary,error:null});
test('historical review accepts populated and rejected native projections',()=>{
 const rejected={run_id:'run',status:'UNCERTAIN',review_only:true,evidence_sha256:null,summary:null,error:'REJECTED'};
 for(const [guard,summary] of [[requireRepositoryReview,repo],[requireRealSourceReview,real]] as const){const v=view(summary);assert.equal(guard(v),v);assert.equal(guard(rejected),rejected)}
});
test('historical review rejects false review-only or missing evidence bindings',()=>{
 for(const [guard,summary] of [[requireRepositoryReview,repo],[requireRealSourceReview,real]] as const){const v=view(summary);for(const bad of [null,{...v,review_only:false},{...v,review_only:'true'},{...v,evidence_sha256:null},{...v,evidence_sha256:''},{...v,summary:null},{...v,error:'REJECTED'}])assert.throws(()=>guard(bad),/malformed/)}
});
test('repository review rejects malformed nested comparisons and render data',()=>{
 for(const bad of [{...repo,comparisons:null},{...repo,comparisons:[{...repo.comparisons[0],deterministic:'false'}]},{...repo,files:[null]},{...repo,recommendations:[{}]},{...repo,has_twenty_test:1},{...repo,risk_result:NaN}])assert.throws(()=>requireRepositoryReview(view(bad)),/malformed/);
});
test('real-source review rejects malformed nested facts and numeric display fields',()=>{
 for(const bad of [{...real,files:null},{...real,facts:[null]},{...real,facts:[{...real.facts[0],classification:42}]},{...real,facts:[{...real.facts[0],observed_line:'1'}]},{...real,source_bytes:null},{...real,strict_checks:-1}])assert.throws(()=>requireRealSourceReview(view(bad)),/malformed/);
});
