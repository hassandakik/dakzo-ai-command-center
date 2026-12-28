// Historical reports remain read-only. Reject malformed native projections
// before publishing controller observations or rendering evidence.
const record=(v:unknown):v is Record<string,unknown>=>typeof v==='object'&&v!==null&&!Array.isArray(v);
const str=(v:unknown)=>typeof v==='string';
const bool=(v:unknown)=>typeof v==='boolean';
const integer=(v:unknown)=>typeof v==='number'&&Number.isSafeInteger(v);
const count=(v:unknown)=>typeof v==='number'&&Number.isSafeInteger(v)&&v>=0;
const nullableString=(v:unknown)=>v===null||str(v);
const repositorySummary=(v:unknown)=>record(v)&&['source_run_id','analysis_run_id','single_run_id','focused_run_id',
 'source_evidence_sha256','source_manifest_sha256','source_context_sha256','analysis_evidence_sha256','single_evidence_sha256','focused_evidence_sha256',
 'model','model_digest','single_model_status','focused_model_status','module','symbol'].every(k=>str(v[k]))&&
 ['source_bytes','context_bytes','analysis_checks_passed','single_model_checks','focused_model_checks','deterministic_checks','main_import_line','test_import_line','assertion_line','return_line'].every(k=>count(v[k]))&&
 ['existing_percent','twenty_expected','risk_result'].every(k=>integer(v[k]))&&bool(v.has_twenty_test)&&bool(v.percent_validated)&&
 Array.isArray(v.files)&&v.files.every(f=>record(f)&&str(f.relative_path)&&str(f.sha256)&&count(f.bytes)&&count(f.lines))&&
 Array.isArray(v.comparisons)&&v.comparisons.every(c=>record(c)&&str(c.label)&&bool(c.single_ai)&&bool(c.focused_ai)&&bool(c.deterministic))&&
 Array.isArray(v.recommendations)&&v.recommendations.every(str);
const realSourceSummary=(v:unknown)=>record(v)&&['source_run_id','source_commit','source_evidence_sha256','source_manifest_sha256',
 'analysis_run_id','analysis_commit','analysis_evidence_sha256','audit_commit','model','model_digest','original_ai_status'].every(k=>str(v[k]))&&
 ['elapsed_ms','completed_requests','source_bytes','source_lines','lexical_candidates','strict_checks','total_checks','notation_only','exact_or_source_spelling','substantive_errors','verified_source_facts'].every(k=>count(v[k]))&&
 Array.isArray(v.files)&&v.files.every(f=>record(f)&&str(f.source_path)&&str(f.git_blob_oid)&&str(f.sha256)&&count(f.bytes)&&count(f.lines)&&count(f.lexical_candidates))&&
 Array.isArray(v.facts)&&v.facts.every(f=>record(f)&&['case_id','source_path','field','source_line_sha256','canonical_value','source_spelling','classification'].every(k=>str(f[k]))&&count(f.source_line)&&nullableString(f.observed_value)&&(f.observed_line===null||count(f.observed_line)));
function requireHistoricalView<T>(view:T,summary:(v:unknown)=>boolean):T{
 if(!record(view)||!str(view.run_id)||!str(view.status)||view.review_only!==true||!nullableString(view.error)||
  !(view.summary===null?view.evidence_sha256===null:typeof view.evidence_sha256==='string'&&view.evidence_sha256.length>0&&view.error===null&&summary(view.summary)))
  throw new Error('Historical review response malformed');
 return view;
}
export const requireRepositoryReview=<T>(view:T):T=>requireHistoricalView(view,repositorySummary);
export const requireRealSourceReview=<T>(view:T):T=>requireHistoricalView(view,realSourceSummary);
