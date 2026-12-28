// Bind a one-shot checkbox to the precise observed lab authorization. The
// native controller still owns admission; this only prevents consent transfer.
export type LabKind='dashboard'|'model'|'repository';
const record=(v:unknown):v is Record<string,unknown>=>typeof v==='object'&&v!==null&&!Array.isArray(v);
const text=(v:unknown)=>typeof v==='string'&&v.length>0;
const counter=(v:unknown)=>typeof v==='number'&&Number.isSafeInteger(v)&&v>=0;
export function labConsentScope(kind:LabKind,view:unknown,supervisor:unknown):string|null{
 if(!record(view)||!record(supervisor)||view.review_only!==false||view.can_start!==true||
  supervisor.stop_state!=='STARTUP_DENY'||supervisor.stop_latched!==true||supervisor.dispatch_allowed!==false||
  !counter(supervisor.controller_pid)||supervisor.controller_pid===0||!counter(supervisor.stop_generation)||!text(view.run_id))return null;
 const base=[kind,supervisor.controller_pid,supervisor.stop_generation,view.run_id];
 if(kind==='dashboard'){
  if((view.mode!=='count'&&view.mode!=='hold')||view.stop_generation!==0||view.stop_latched!==true||view.task_id!==null||view.error!==null)return null;
  return JSON.stringify([...base,view.mode,view.stop_generation]);
 }
 if(!text(view.model)||!text(view.model_digest)||view.status!=='READY'||view.error!==null||view.elapsed_ms!==0||
  view.cancellation_requested!==false||view.client_request_ended!==false||view.provider_compute_stopped_verified!==false||
  view.evidence_verified!==false||view.evidence_sha256!==null)return null;
 if(kind==='model'){
  if(view.phase!=='IDLE'||view.current_case!==0||view.completed_cases!==0||view.passed_cases!==0||
   !Array.isArray(view.cases)||view.cases.length!==0||view.server_version!==null||view.model_info!==null||
   view.cancelled_while_waiting_for_generation!==false)return null;
  if((view.mode!=='evaluate'&&view.mode!=='cancel')||![view.total_cases,view.case_budget_seconds,view.run_budget_seconds].every(counter))return null;
  return JSON.stringify([...base,view.model,view.model_digest,view.status,view.phase,view.mode,view.total_cases,view.case_budget_seconds,view.run_budget_seconds]);
 }
 if(kind!=='repository'||view.phase!=='AWAITING_CONSENT'||view.requests_sent!==0||view.ai_status!==null||
  view.ai_checks!==null||view.deterministic_checks!==null||view.risk_result!==null||
  !Array.isArray(view.recommendations)||view.recommendations.length!==0||view.cancelled_in_flight!==false||
  view.source_snapshot_unchanged!==null||!text(view.source_run_id)||!text(view.prior_run_id)||![view.total_requests,view.run_seconds,view.request_seconds,view.context_tokens,view.output_tokens].every(counter))return null;
 return JSON.stringify([...base,view.model,view.model_digest,view.status,view.phase,view.source_run_id,view.prior_run_id,view.total_requests,view.run_seconds,view.request_seconds,view.context_tokens,view.output_tokens]);
}
export function retainLabConsent(binding:string|null,kind:LabKind,view:unknown,supervisor:unknown):string|null{
 return binding!==null&&labConsentScope(kind,view,supervisor)===binding?binding:null;
}
