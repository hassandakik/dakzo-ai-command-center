// Validate native registry replies before passing them to React. A malformed row
// must not take down the Engine Room, including its emergency-stop controls.
const record=(v:unknown):v is Record<string,unknown>=>typeof v==='object'&&v!==null&&!Array.isArray(v);
const str=(v:unknown)=>typeof v==='string';
const integer=(v:unknown)=>typeof v==='number'&&Number.isSafeInteger(v);
const base=(v:unknown):v is Record<string,unknown>=>record(v)&&str(v.id)&&str(v.state);

export function requireTaskRows<T>(rows:T):T{
 if(!Array.isArray(rows)||!rows.every(row=>base(row)&&(row.blocker===null||str(row.blocker))&&integer(row.version)))
  throw new Error('Request registry response malformed');
 return rows;
}
export function requireIntegrationRows<T>(rows:T):T{
 if(!Array.isArray(rows)||!rows.every(row=>base(row)&&(row.file_count===null||(typeof row.file_count==='number'&&Number.isInteger(row.file_count)&&row.file_count>=0&&row.file_count<=0xffffffff))&&typeof row.evidence_verified==='boolean'))
  throw new Error('Integration history response malformed');
 return rows;
}

// The synthetic dashboard view is rendered directly and also carries consent
// and evidence flags. Validate the native wire fields before publishing it.
const nonnegative=(v:unknown)=>typeof v==='number'&&Number.isSafeInteger(v)&&v>=0;
const u32=(v:unknown)=>typeof v==='number'&&Number.isInteger(v)&&v>=0&&v<=0xffffffff;
const nullableString=(v:unknown)=>v===null||str(v);
const nullableU32=(v:unknown)=>v===null||u32(v);
export function requireDashboardView<T>(view:T):T{
 if(!record(view)||!str(view.run_id)||(view.mode!=='count'&&view.mode!=='hold')||
  !['review_only','can_start','stop_latched','termination_confirmed','stop_confirmed','evidence_verified'].every(key=>typeof view[key]==='boolean')||
  !str(view.task_state)||!str(view.worker_state)||!nullableString(view.task_id)||!nullableString(view.operation_state)||
  !nullableU32(view.host_pid)||!nullableU32(view.worker_pid)||!nonnegative(view.stop_generation)||!nonnegative(view.active_leases)||!nonnegative(view.unresolved_operations)||
  !(view.stop_latency_ms===null||nonnegative(view.stop_latency_ms))||!nullableString(view.termination_reason)||!nullableU32(view.file_count)||!nullableString(view.evidence_sha256)||!nullableString(view.error))
  throw new Error('Dashboard lab response malformed');
 return view;
}

// Model results include nested render data and consent/evidence flags. Check
// their wire types, not the truthiness of a controller's claimed verification.
const positive=(v:unknown)=>typeof v==='number'&&Number.isSafeInteger(v)&&v>0;
const modelResources=(v:unknown)=>record(v)&&nonnegative(v.loaded_bytes)&&nonnegative(v.vram_bytes)&&(v.context_length===null||nonnegative(v.context_length));
const modelInfo=(v:unknown)=>record(v)&&['name','digest','parameters','quantization'].every(key=>str(v[key]))&&nonnegative(v.size_bytes);
const modelCase=(v:unknown)=>record(v)&&str(v.id)&&str(v.expected)&&nullableString(v.answer)&&nullableString(v.explanation)&&typeof v.passed==='boolean'&&
 ['elapsed_ms','prompt_tokens','load_ns','total_ns'].every(key=>nonnegative(v[key]))&&positive(v.output_tokens)&&positive(v.eval_ns)&&(v.resources===null||modelResources(v.resources));
export function requireModelView<T>(view:T):T{
 if(!record(view)||(view.mode!=='evaluate'&&view.mode!=='cancel')||!['run_id','model','model_digest','status','phase'].every(key=>str(view[key]))||
  !['review_only','can_start','cancellation_requested','cancelled_while_waiting_for_generation','client_request_ended','provider_compute_stopped_verified','evidence_verified'].every(key=>typeof view[key]==='boolean')||
  !['current_case','total_cases','completed_cases','passed_cases','elapsed_ms','case_budget_seconds','run_budget_seconds'].every(key=>nonnegative(view[key]))||
  !nullableString(view.server_version)||!(view.model_info===null||modelInfo(view.model_info))||!Array.isArray(view.cases)||!view.cases.every(modelCase)||
  !nullableString(view.evidence_sha256)||!nullableString(view.error))throw new Error('Model evaluation response malformed');
 return view;
}

// Repository analysis uses signed risk results and nullable observations.
// Reject malformed wire data before publishing consent or evidence to React.
export function requireRepositoryLiveView<T>(view:T):T{
 if(!record(view)||!['run_id','source_run_id','prior_run_id','model','model_digest','status','phase'].every(key=>str(view[key]))||
  !['review_only','can_start','cancellation_requested','cancelled_in_flight','client_request_ended','provider_compute_stopped_verified','evidence_verified'].every(key=>typeof view[key]==='boolean')||
  !u32(view.requests_sent)||!u32(view.total_requests)||!['elapsed_ms','run_seconds','request_seconds','context_tokens','output_tokens'].every(key=>nonnegative(view[key]))||
  !nullableString(view.ai_status)||!(view.ai_checks===null||nonnegative(view.ai_checks))||!(view.deterministic_checks===null||nonnegative(view.deterministic_checks))||
  !(view.risk_result===null||integer(view.risk_result))||!Array.isArray(view.recommendations)||!view.recommendations.every(str)||
  !(view.source_snapshot_unchanged===null||typeof view.source_snapshot_unchanged==='boolean')||!nullableString(view.evidence_sha256)||!nullableString(view.error))throw new Error('Live repository response malformed');
 return view;
}

export function requireDashboardAvailability(available:unknown,view:unknown):void{
 if(typeof available!=='boolean'||view===undefined||(!available&&view!==null))throw new Error('Dashboard availability malformed');
}

export function requireTaskSubmissionId(id:unknown):void{
 if(typeof id!=='string'||id.length!==36||!/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(id))throw new Error('Task submission response malformed');
}
