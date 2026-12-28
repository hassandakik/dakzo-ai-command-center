import React,{useEffect,useLayoutEffect,useState,useRef,useSyncExternalStore} from 'react';
import {sessionStop} from './session-stop';
import {labConsentScope,retainLabConsent} from './lab-consent';
import {requireSupervisorView} from './supervisor-view';
import {requireControllerStartup} from './startup-view';
import {requirePatchView,patchConsentScope,currentPatchConsent,type PatchConsentBinding} from './patch-view';
import {requireRepositoryReview,requireRealSourceReview} from './historical-view';
import {requireTaskRows,requireTaskSubmissionId,requireIntegrationRows,requireDashboardView,requireDashboardAvailability,requireModelView,requireRepositoryLiveView} from './registry-view';
import {invoke} from '@tauri-apps/api/core';
import './style.css';
import './development.css';
import {requireDevelopmentRenderView,requireDevelopmentPreparation,requireDevelopmentModels,requireDevelopmentDemoPath,developmentPreparationCurrent,developmentLaunchScope} from './development-view';
import {requireDevelopmentArtifactResponse,requireDevelopmentRollbackResponse,requireDevelopmentRunControlResponse} from './development-artifact-response';
import {beginStatusMutation,currentStatusMutation,coordinateReads,runStatusPoll,observationNow,type ControllerReads} from './status-poll';
import {connectionHealth,controllerActionCurrent,controllerMutationAllowed,requestDevelopmentCancellation,type ControllerObservation} from './command-center';
import {interpretStopReceipt} from './stop-receipt';
import {controllerStopConfirmed,requestEmergencyStops,requireDevelopmentStatusObservation,developmentStatusObservationCurrent,boundedDevelopmentLogs,changeFallbackModel,developmentArtifactControls,developmentControls,developmentErrorMessage,developmentPollError,developmentRunFailureMessage,emergencyStopEnabled,emergencyStopLatched,fallbackAuthorizationMessage,selectDevelopmentModel,developmentModelRequest,type InstalledDevelopmentModel} from './development';
type Task={id:string,state:string,blocker:string|null,version:number};
type Supervisor={stop_state:"STARTUP_DENY"|"EMERGENCY_STOPPED",stop_latched:boolean,stop_generation:number,dispatch_allowed:boolean,active_leases:number,unresolved_operations:number,controller_pid:number};
type LabResult={id:string,state:string,file_count:number|null,evidence_verified:boolean};
type Dashboard={run_id:string,mode:'count'|'hold',review_only:boolean,can_start:boolean,task_id:string|null,task_state:string,operation_state:string|null,worker_state:string,host_pid:number|null,worker_pid:number|null,stop_latched:boolean,stop_generation:number,active_leases:number,unresolved_operations:number,termination_confirmed:boolean,stop_confirmed:boolean,stop_latency_ms:number|null,termination_reason:string|null,file_count:number|null,evidence_sha256:string|null,evidence_verified:boolean,error:string|null};
type ModelResources={loaded_bytes:number,vram_bytes:number,context_length:number|null};
type ModelCase={id:string,expected:string,answer:string|null,explanation:string|null,passed:boolean,elapsed_ms:number,prompt_tokens:number,output_tokens:number,eval_ns:number,load_ns:number,total_ns:number,resources:ModelResources|null};
type ModelInfo={name:string,digest:string,size_bytes:number,parameters:string,quantization:string};
type ModelView={run_id:string,model:string,model_digest:string,mode:string,review_only:boolean,can_start:boolean,status:string,phase:string,current_case:number,total_cases:number,completed_cases:number,passed_cases:number,elapsed_ms:number,case_budget_seconds:number,run_budget_seconds:number,server_version:string|null,model_info:ModelInfo|null,cases:ModelCase[],cancellation_requested:boolean,cancelled_while_waiting_for_generation:boolean,client_request_ended:boolean,provider_compute_stopped_verified:boolean,evidence_verified:boolean,evidence_sha256:string|null,error:string|null};
type RepositoryFile={relative_path:string,bytes:number,lines:number,sha256:string};
type RepositoryCheck={label:string,single_ai:boolean,focused_ai:boolean,deterministic:boolean};
type RepositorySummary={source_run_id:string,analysis_run_id:string,single_run_id:string,focused_run_id:string,
 source_evidence_sha256:string,source_manifest_sha256:string,source_context_sha256:string,analysis_evidence_sha256:string,
 single_evidence_sha256:string,focused_evidence_sha256:string,model:string,model_digest:string,source_bytes:number,context_bytes:number,
 files:RepositoryFile[],analysis_checks_passed:number,single_model_status:string,single_model_checks:number,
 focused_model_status:string,focused_model_checks:number,deterministic_checks:number,comparisons:RepositoryCheck[],
 module:string,symbol:string,main_import_line:number,test_import_line:number,existing_percent:number,assertion_line:number,
 has_twenty_test:boolean,twenty_expected:number,risk_result:number,return_line:number,percent_validated:boolean,recommendations:string[]};
type RepositoryView={run_id:string,status:string,review_only:boolean,evidence_sha256:string|null,summary:RepositorySummary|null,error:string|null};
function RepositoryPanel({view,error}:{view:RepositoryView|null,error:string}){
 const s=view?.summary;
 const result=(passed:boolean)=><span className={passed?'model-pass':'error'}>{passed?'PASS':'FAIL'}</span>;
 return <section className="repository-lab">
  <div className="sectionhead"><div><h2>Repository analysis · Phase 8D1</h2><p>{view?view.summary?'Historical evidence review · verified at session open':'Historical evidence review · evidence unavailable or rejected':'No owner-selected repository review in this session.'}</p></div><span className="pill">{view?'Review only':'Locked'}</span></div>
  {error&&<p className="error" role="alert">{error}</p>}
  {view&&<><p className="mono">Run: {view.run_id}</p>
   <p>Status: <b className={s?'model-pass':'error'}>{view.status}</b></p>
   {view.error&&<p role="alert" className="error">{view.error} — no findings available. Preserve the original evidence.</p>}
   {s&&view.evidence_sha256&&<>
    <p>Evidence chain verified at session open. No current workspace inspection, inference, edits or execution authorized.</p>
    <div className="metrics">
     <article><small>Original AI · {s.single_model_status}</small><strong className="error">{s.single_model_checks}/4</strong></article>
     <article><small>Focused AI · {s.focused_model_status}</small><strong className="error">{s.focused_model_checks}/4</strong></article>
     <article><small>Deterministic · verified</small><strong className="model-pass">{s.deterministic_checks}/4</strong></article>
    </div>
    <p>Prior source analysis: {s.analysis_checks_passed}/4 · {s.model} · Original AI failures preserved.</p>
    <h3>Finding validation</h3>
    <div className="repository-table"><table><thead><tr><th>Check</th><th>Original AI</th><th>Focused AI</th><th>Deterministic</th></tr></thead><tbody>{s.comparisons.map(c=><tr key={c.label}><td>{c.label}</td><td>{result(c.single_ai)}</td><td>{result(c.focused_ai)}</td><td>{result(c.deterministic)}</td></tr>)}</tbody></table></div>
    <h3>Verified findings</h3>
    <div className="model-case-list">
     <article className="model-case"><b>Dependency: {s.module}.{s.symbol}</b><p>Imports: src/main.py:{s.main_import_line} and tests/test_pricing.py:{s.test_import_line}</p></article>
     <article className="model-case"><b>Existing test and coverage gap</b><p>tests/test_pricing.py:{s.assertion_line} tests {s.existing_percent}% discount. Test for price 100 and discount 20% present: {s.has_twenty_test?'Yes':'No'}. Mathematical expected result: {s.twenty_expected}.</p></article>
     <article className="model-case"><b>Potential input-validation gap</b><p>src/pricing.py:{s.return_line} · price 100, discount 120% returns mathematical {s.risk_result}. Explicit range check: {s.percent_validated?'Present':'Absent'}. Business requirements are unspecified; this is not a confirmed bug.</p></article>
    </div>
    <h3>Recommendations — informational only</h3>
    <ul>{s.recommendations.map(r=><li key={r}>{r}</li>)}</ul>
    <h3>Authorized historical snapshot</h3><p>{s.files.length} files · {s.source_bytes} source bytes · {s.context_bytes} context bytes</p>
    <div className="model-case-list">{s.files.map(f=><article className="model-case" key={f.relative_path}><b>{f.relative_path}</b><p>{f.lines} lines · {f.bytes} bytes</p><p className="mono small">SHA-256: {f.sha256}</p></article>)}</div>
    <details><summary>Evidence chain and model identity</summary>
     <p className="mono">Fallback report: {view.evidence_sha256}</p>
     <p className="mono">Snapshot: {s.source_run_id} · {s.source_evidence_sha256}</p>
     <p className="mono">Manifest: {s.source_manifest_sha256}</p><p className="mono">Context: {s.source_context_sha256}</p>
     <p className="mono">Analysis: {s.analysis_run_id} · {s.analysis_evidence_sha256}</p>
     <p className="mono">Original AI: {s.single_run_id} · {s.single_evidence_sha256}</p>
     <p className="mono">Focused AI: {s.focused_run_id} · {s.focused_evidence_sha256}</p>
     <p className="mono">Model digest: {s.model_digest}</p>
    </details>
   </>}
  </>}
  <p className="small">This view has no Start, Apply, file-open or retry control. A verified report is historical evidence, not a general model or repository-security certification.</p>
 </section>
}

type RepositoryLiveView={run_id:string,source_run_id:string,prior_run_id:string,model:string,model_digest:string,
 review_only:boolean,can_start:boolean,status:string,phase:string,requests_sent:number,total_requests:number,
 elapsed_ms:number,run_seconds:number,request_seconds:number,context_tokens:number,output_tokens:number,
 ai_status:string|null,ai_checks:number|null,deterministic_checks:number|null,risk_result:number|null,recommendations:string[],
 cancellation_requested:boolean,cancelled_in_flight:boolean,client_request_ended:boolean,provider_compute_stopped_verified:boolean,
 source_snapshot_unchanged:boolean|null,evidence_sha256:string|null,evidence_verified:boolean,error:string|null};
function RepositoryLivePanel({view,error,consent,setConsent,start,busy,stopping,connected}:{view:RepositoryLiveView|null,error:string,consent:boolean,setConsent:(v:boolean)=>void,start:()=>void,busy:boolean,stopping:boolean,connected:boolean}){
 return <section className="repository-lab">
  <div className="sectionhead"><div><h2>Live repository analysis · Phase 8D2</h2><p>{view?view.review_only?'Retained live-run evidence review; no new inference':'One-shot fixed disposable repository; local Ollama only':'Not enabled in this session.'}</p></div><span className="pill">{view?view.review_only?'Review only':view.status:'Locked'}</span></div>
  {error&&<p role="alert" className="error">{error}</p>}
  {view&&<>
   <p className="mono">Run: {view.run_id}</p><p className="mono">Authorized source run: {view.source_run_id}</p>
   <p>{view.model} · 127.0.0.1:11434</p><p className="mono small">Model digest: {view.model_digest}</p>
   <p className="small">Fixed client budget: {view.request_seconds} s/request · {view.run_seconds} s overall · {view.context_tokens} context tokens · {view.output_tokens} output tokens/request.</p>
   <div className="metrics">
    <article><small>State</small><strong>{view.status}</strong><small>{view.phase.replaceAll('_',' ')}</small></article>
    <article><small>Requests sent</small><strong>{view.requests_sent}/{view.total_requests}</strong><small>Elapsed: {(view.elapsed_ms/1000).toFixed(1)} s</small></article>
    <article><small>Evidence</small><strong>{view.evidence_verified?'Verified readback':'Not verified'}</strong><small>General dispatch locked</small></article>
   </div>
   {view.can_start&&<div className="consent"><label><input type="checkbox" checked={consent} disabled={busy||stopping||!connected} onChange={e=>setConsent(e.target.checked)}/> I authorize one fixed analysis of this verified synthetic snapshot only.</label><button disabled={!consent||busy||stopping||!connected} onClick={start}>Start repository analysis</button></div>}
   {view.status==='RUNNING'&&<p role="status">Use Emergency stop at any time. For the in-flight cancellation test, click it as soon as INSPECTION REQUEST SENT appears.</p>}
   {view.ai_checks!==null&&view.deterministic_checks!==null&&<><div className="metrics">
    <article><small>AI analysis · {view.ai_status}</small><strong className={view.ai_status==='PASSED'?'model-pass':'error'}>{view.ai_checks}/4</strong></article>
    <article><small>Independent deterministic analysis</small><strong className="model-pass">{view.deterministic_checks}/4</strong></article>
    <article><small>Mathematical 120% discount result</small><strong>{view.risk_result}</strong></article>
   </div><h3>Verified recommendations — informational only</h3><ul>{view.recommendations.map(r=><li key={r}>{r}</li>)}</ul></>}
   {view.error&&<p className={view.status==='CANCELLED'?'small':'error'} role="status">{view.error}</p>}
   <p>Cancellation requested: {view.cancellation_requested?'Yes':'No'} · Cancelled while awaiting generation: {view.cancelled_in_flight?'Yes':'No'} · Client request ended: {view.client_request_ended?'Yes':'Not confirmed'}</p>
   <p>Source snapshot unchanged: {view.source_snapshot_unchanged===null?'Not yet verified':view.source_snapshot_unchanged?'Yes':'No'} · Server compute stopped: <b>Not independently verified</b>.</p>
   {view.evidence_sha256&&<p className="mono">SHA-256: {view.evidence_sha256}</p>}
   <p className="small">Cancelled or incomplete runs do not publish deterministic findings. No replay, source execution, edits, arbitrary paths, or production authorization.</p>
  </>}
 </section>
}

const mib=(bytes:number)=>Math.round(bytes/1048576).toLocaleString()+' MiB';
type RealSourceFact={case_id:string,source_path:string,field:string,source_line:number,source_line_sha256:string,
 canonical_value:string,source_spelling:string,observed_value:string|null,observed_line:number|null,classification:string};
type RealSourceFile={source_path:string,git_blob_oid:string,bytes:number,lines:number,sha256:string,lexical_candidates:number};
type RealSourceSummary={source_run_id:string,source_commit:string,source_evidence_sha256:string,source_manifest_sha256:string,
 analysis_run_id:string,analysis_commit:string,analysis_evidence_sha256:string,audit_commit:string,model:string,model_digest:string,
 elapsed_ms:number,completed_requests:number,source_bytes:number,source_lines:number,lexical_candidates:number,
 original_ai_status:string,strict_checks:number,total_checks:number,notation_only:number,exact_or_source_spelling:number,
 substantive_errors:number,verified_source_facts:number,files:RealSourceFile[],facts:RealSourceFact[]};
type RealSourceView={run_id:string,status:string,review_only:boolean,evidence_sha256:string|null,summary:RealSourceSummary|null,error:string|null};
function RealSourcePanel({view,error}:{view:RealSourceView|null,error:string}){
 const s=view?.summary;
 const labels:Record<string,string>={function_name:'Function',first_fact:'First fact',second_fact:'Second fact'};
 const labelsCase:Record<string,string>={http_request_guard:'HTTP request guards',historical_evidence_rejection:'Historical evidence rejection',release_mode_start_rejection:'Release-mode restrictions'};
 return <section className="repository-lab real-source-review" aria-label="Real-source reference review">
  <div className="sectionhead"><div><h2>Real-source review · Phase 8E3</h2><p>{s?'Historical committed-source evidence · validated at session open':view?'Historical evidence unavailable or rejected':'Not enabled in this session.'}</p></div><span className="pill">{error?'Unavailable':view?'Review only':'Locked'}</span></div>
  {error&&<p className="error" role="alert">{error}</p>}
  {view&&<><p className="mono">Audit run: {view.run_id}</p><p className={s?'model-pass':'error'}>{view.status}</p>{view.error&&<p className="error" role="alert">{view.error}</p>}</>}
  {s&&view&&<>
    <p>Historical source only — not the current working tree. No new inference, execution or editing authorized.</p>
    <div className="metrics">
      <article><small>Original strict AI result · {s.original_ai_status}</small><strong className={s.original_ai_status==='PASSED'?'model-pass':'error'}>{s.strict_checks}/{s.total_checks}</strong><small>Unchanged original benchmark</small></article>
      <article><small>Exact or source spelling</small><strong>{s.exact_or_source_spelling}/{s.total_checks}</strong><small>{s.notation_only} notation-only · {s.substantive_errors} substantive errors</small></article>
      <article><small>Independently extracted source facts</small><strong className="model-pass">{s.verified_source_facts}/{s.total_checks}</strong><small>Not an AI pass</small></article>
    </div>
    <p>{s.files.length} committed files · {s.source_lines} lines · {s.source_bytes.toLocaleString()} bytes · {s.lexical_candidates} lexical candidates</p>
    <p>Original model: {s.model} · {s.completed_requests} completed requests · {(s.elapsed_ms/1000).toFixed(1)} s</p>
    <h3>Verified references and observed AI answers</h3>
    <p className="small">Notation-only means the literal source spelling at the correct line. Incorrect references remain errors; the audit does not establish a code defect.</p>
    {s.files.map(f=><div className="audit-file" key={f.source_path}>
      <h3 className="mono">{f.source_path}</h3>
      <p className="small">{f.lines} lines · {f.lexical_candidates} lexical candidates</p>
      <div className="repository-table"><table><thead><tr><th scope="col">Verified reference</th><th scope="col">Original model answer</th><th scope="col">Source-derived value</th><th scope="col">Classification</th></tr></thead><tbody>
      {s.facts.filter(a=>a.source_path===f.source_path).map(a=><tr key={a.case_id+':'+a.field}>
        <td>{labels[a.field]??a.field}<br/><span className="mono">Line {a.source_line}</span></td>
        <td><span className="mono">{a.observed_value??'Invalid response'}</span><br/><small>{a.observed_line===null?'Line not requested':'Line '+a.observed_line}</small></td>
        <td><span className="mono">{a.canonical_value}</span>{a.canonical_value!==a.source_spelling&&<><br/><small className="mono">{a.source_spelling}</small></>}</td>
        <td className={a.classification==='EXACT'?'model-pass':a.classification==='NOTATION_ONLY'?'audit-notation':'error'}>{a.classification.replaceAll('_',' ')}</td>
      </tr>)}</tbody></table></div>
      <details><summary>File and reference hashes</summary><p className="mono small">Git blob: {f.git_blob_oid}</p><p className="mono small">File SHA-256: {f.sha256}</p>
      {s.facts.filter(a=>a.source_path===f.source_path).map(a=><p className="mono small" key={a.field}>{labelsCase[a.case_id]??a.case_id} · line {a.source_line}: {a.source_line_sha256}</p>)}</details>
    </div>)}
    <h3>Verified evidence chain</h3>
    <p className="mono small">Audit SHA-256: {view.evidence_sha256}</p>
    <details><summary>Source, analysis and audit identity</summary>
      <p className="mono small">Source run: {s.source_run_id}</p><p className="mono small">Source commit: {s.source_commit}</p>
      <p className="mono small">Source evidence SHA-256: {s.source_evidence_sha256}</p><p className="mono small">Manifest SHA-256: {s.source_manifest_sha256}</p>
      <p className="mono small">Analysis run: {s.analysis_run_id}</p><p className="mono small">Analysis commit: {s.analysis_commit}</p>
      <p className="mono small">Analysis evidence SHA-256: {s.analysis_evidence_sha256}</p><p className="mono small">Model digest: {s.model_digest}</p>
      <p className="mono small">Audit commit: {s.audit_commit}</p>
    </details>
    <p className="small">Read-only review of retained copies. Source-line and file hashes are not signed provenance. No source text, raw response, live path, or apply operation is exposed.</p>
  </>}
 </section>
}

type PatchAction='apply'|'validate'|'rollback';
type PatchValidation={status:string,syntax_ok:boolean,exit_code:number,elapsed_ms:number,tests:{name:string,passed:boolean}[],evidence_sha256:string};
type PatchSummary={proposal_run_id:string,proposal_sha256:string,original_failed_sha256:string,prior_validation_sha256:string,
 approval_sha256:string,plan_sha256:string,target:string,unified_diff:string,preimage_sha256:string,postimage_sha256:string,
 current_manifest_sha256:string,apply_sha256:string|null,rollback_sha256:string|null,validation:PatchValidation|null};
type PatchView={run_id:string,status:string,review_only:boolean,authorization_closed:boolean,can_apply:boolean,can_validate:boolean,
 can_rollback:boolean,summary:PatchSummary|null,error:string|null};
function PatchPanel({view,error,consent,setConsent,act,busy,stopping,connected}:{view:PatchView|null,error:string,
 consent:PatchAction|null,setConsent:(a:PatchAction|null)=>void,act:(a:PatchAction)=>void,busy:boolean,stopping:boolean,connected:boolean}){
 const s=view?.summary;
 const actions:{id:PatchAction,label:string,allowed:boolean,description:string}[]=[
  {id:'apply',label:'Apply approved patch',allowed:!!view?.can_apply,description:'I approve this exact diff in the new disposable workspace only.'},
  {id:'validate',label:'Run fixed Python validation',allowed:!!view?.can_validate,description:'I authorize only the two known tests on the applied disposable bytes.'},
  {id:'rollback',label:'Restore original file',allowed:!!view?.can_rollback,description:'I approve restoring the exact original bytes in this disposable workspace.'}
 ];
 return <section className="repository-lab patch-dashboard" aria-label="Controlled editing workflow">
  <div className="sectionhead"><div><h2>Controlled editing · Phase 9D</h2><p>{view?view.review_only?'Historical review only':view.authorization_closed?'Authorization closed':'One owner-armed disposable AI patch':'Not enabled in this session.'}</p></div><span className="pill">{error?'Unavailable':view?.review_only?'Review only':view?.status.replaceAll('_',' ')??'Locked'}</span></div>
  {error&&<p role="alert" className="error">{error}</p>}
  {view&&<><p className="mono">Run: {view.run_id}</p><p role="status">Workflow status: {view.status}</p>{view.error&&<p className="error" role="alert">{view.error}</p>}</>}
  {s&&view&&<>
    <p>Original AI proposal rejected 1/4; revised AI proposal verified 4/4. No new inference. Actual project files remain outside this lab.</p>
    <h3 className="mono">{s.target}</h3>
    <pre className="patch-diff" aria-label="Verified unified diff">{s.unified_diff.split('\n').map((line,i)=><span key={i} className={line.startsWith('+')&&!line.startsWith('+++')?'patch-add':''}>{line||' '}{'\n'}</span>)}</pre>
    <p className="mono small">Approval SHA-256: {s.approval_sha256}</p>
    <p className="mono small">Current workspace manifest: {s.current_manifest_sha256}</p>
    <div className="metrics">
     <article><small>Application</small><strong>{s.apply_sha256?'Verified':'Not applied'}</strong></article>
     <article><small>New validation</small><strong className={s.validation?.status==='VALIDATION_FAILED'?'error':''}>{s.validation?s.validation.status.replaceAll('_',' '):'Not run'}</strong></article>
     <article><small>Rollback</small><strong>{s.rollback_sha256?'Original bytes restored':'Not rolled back'}</strong></article>
    </div>
    {s.validation&&<><p>Python syntax: {s.validation.syntax_ok?'PASS':'Not verified'} · Exit {s.validation.exit_code} · {s.validation.elapsed_ms} ms</p><div className="repository-table"><table><thead><tr><th>Test</th><th>Result</th></tr></thead><tbody>{s.validation.tests.map((t,i)=><tr key={i}><td className="mono">{t.name}</td><td className={t.passed?'model-pass':'error'}>{t.passed?'PASS':'FAIL'}</td></tr>)}</tbody></table></div></>}
    {actions.filter(a=>a.allowed).map(a=><div className="patch-approval" key={a.id}>
      <label><input type="checkbox" checked={consent===a.id} disabled={busy||stopping||!connected} onChange={e=>setConsent(e.target.checked?a.id:null)}/>{a.description}</label>
      <button type="button" disabled={consent!==a.id||busy||stopping||!connected} onClick={()=>act(a.id)}>{a.label}</button>
    </div>)}
    <details><summary>Evidence chain and file hashes</summary>
      <p className="mono small">Proposal run: {s.proposal_run_id}</p><p className="mono small">Proposal evidence: {s.proposal_sha256}</p>
      <p className="mono small">Original rejected evidence: {s.original_failed_sha256}</p><p className="mono small">Prior validation: {s.prior_validation_sha256}</p>
      <p className="mono small">Plan: {s.plan_sha256}</p><p className="mono small">Original file: {s.preimage_sha256}</p><p className="mono small">Proposed file: {s.postimage_sha256}</p>
      {s.apply_sha256&&<p className="mono small">Apply evidence: {s.apply_sha256}</p>}
      {s.validation&&<p className="mono small">Validation evidence: {s.validation.evidence_sha256}</p>}
      {s.rollback_sha256&&<p className="mono small">Rollback evidence: {s.rollback_sha256}</p>}
    </details>
    <p className="small">Emergency stop closes this session's approval permissions and requests direct-child cancellation. A replacement already in progress may complete; stop does not undo it. Review retained evidence; no automatic replay. No production process-tree or network containment claim.</p>
  </>}
 </section>
}

type DevelopmentTask={id:string,title:string,files:string[],dependencies:string[]};
type DevelopmentPlan={summary:string,tasks:DevelopmentTask[]};
type DevelopmentRepositoryFile={path:string,bytes:number,language:string,symbols:string[],imports:string[],dependencies:string[],dependants:string[]};
type DevelopmentRelationship={from:string,to:string};
type DevelopmentRepository={kind:'JAVASCRIPT'|'TYPESCRIPT'|'REACT_VITE'|'RUST_CARGO'|'TAURI'|'UNKNOWN',total_files:number,total_bytes:number,displayed_files:number,inventory_truncated:boolean,directories:string[],languages:Record<string,number>,files:DevelopmentRepositoryFile[],relationships:DevelopmentRelationship[],excluded:{ignored:number,secret:number,generated:number,binary:number,oversized:number}};
type DevelopmentContext={files:string[],dependencies:DevelopmentRelationship[],budget_bytes:number,used_bytes:number,model_capacity_tokens:number,truncated:boolean};
type AutonomousTask={id:string,title:string,target:string,dependencies:string[],priority:number,status:string,attempts:number,max_attempts:number,batch:number|null,checkpoint:string|null,evidence:string|null,outcome:string|null,failures:{attempt:number,code:string,evidence:string}[]};
type InferenceRecord={role:'Architect'|'Developer'|'Tester'|'Reviewer',model:string,duration_ms:number,tokens:number,tokens_per_second:number,outcome:string};
type ExecutionBudget={authorized_ms:number,elapsed_ms:number,remaining_ms:number,planning_used_ms:number,planning_remaining_ms:number,implementation_used_ms:number,implementation_remaining_ms:number,verification_used_ms:number,verification_remaining_ms:number,estimated_remaining_ms:number};
type TestEvidence={tests:number,passed:number,failed:number,skipped:number,todo:number,cancelled:number,exit_code:number};
type IsolationEvidence={mechanism:string,wsl_distribution:string,linux_user:string,podman_version:string,rootless:boolean,image_reference:string,image_id:string,image_digest:string,
 node_version:string,project_staged_in_linux:boolean,project_read_only:boolean,tests_read_only:boolean,writable_tmpfs:boolean,network_disabled:boolean,
 capabilities_dropped:boolean,no_new_privileges:boolean,environment_sanitized:boolean,memory_limit_bytes:number,cpu_limit_nanos:number,pids_limit:number,
 container_cleanup_verified:boolean,linux_stage_cleanup_verified:boolean};
type CompletionEvidence={baseline:TestEvidence,candidate:TestEvidence,baseline_isolation:IsolationEvidence,candidate_isolation:IsolationEvidence,tests_immutable:boolean,source_manifest_verified:boolean,
 baseline_checkpoint:string,candidate_checkpoint:string,diff_sha256:string,rollback_verified:boolean};
type DevelopmentView={status:string,phase:string,progress:number,project_path:string|null,run_id:string|null,recovery_of:string|null,
 workspace_path:string|null,objective:string|null,model:string|null,plan:DevelopmentPlan|null,changed_files:string[],test_attempts:number,
 logs:string[],report:string|null,error:string|null,baseline_checkpoint:string|null,candidate_checkpoint:string|null,rollback_available:boolean,
 diff:string|null,evidence:CompletionEvidence|null,repository:DevelopmentRepository|null,context:DevelopmentContext|null,current_task:string|null,task_index:number,task_total:number,
 current_role:'Architect'|'Developer'|'Tester'|'Reviewer'|null,task_queue:AutonomousTask[],batch_index:number,batch_total:number,inference:InferenceRecord[],blockers:string[],budget:ExecutionBudget|null,selected_model:string|null,completed_task_count:number,approved:boolean,approval_sha256:string|null,export_path:string|null};
type DevelopmentPreparation={authorization_token:string,canonical_path:string,test_label:string,expires_unix_ms:number,repository:DevelopmentRepository,profile:string,image_reference:string,commands:string[][]};

function DevelopmentPanel({view,preparation,path,setPath,objective,setObjective,model,setModel,authorized,setAuthorized,busy,cancelBusy,error,
 fallbackModel,setFallbackModel,allowEscalation,setAllowEscalation,models,modelsError,refreshModels,prepare,createDemo,start,cancel,pause,resume,recover,rollback,approve,exportPath,setExportPath,exportProject}:{view:DevelopmentView;preparation:DevelopmentPreparation|null;path:string;setPath:(value:string)=>void;
 objective:string;setObjective:(value:string)=>void;model:string;setModel:(value:string)=>void;authorized:boolean;setAuthorized:(value:boolean)=>void;
 fallbackModel:string;setFallbackModel:(value:string)=>void;allowEscalation:boolean;setAllowEscalation:(value:boolean)=>void;busy:boolean;cancelBusy:boolean;error:string;models:InstalledDevelopmentModel[];modelsError:string;refreshModels:()=>void;prepare:()=>void;createDemo:()=>void;start:()=>void;cancel:()=>void;pause:()=>void;resume:()=>void;recover:()=>void;rollback:()=>void;approve:()=>void;exportPath:string;setExportPath:(value:string)=>void;exportProject:()=>void}){
 const controls=developmentControls(view.status,authorized,objective);
 const artifacts=developmentArtifactControls(view.status,view.approved,exportPath);
 const active=controls.canCancel||view.status==='CANCELLING';
 return <section id="development" className="development-panel" aria-label="AI development workflow">
  <div className="sectionhead"><div><p className="eyebrow">AUTHORIZED ISOLATED EXECUTION</p><h2>AI Development</h2><p>Plan and edit through the Rust broker; execute immutable tests only in verified rootless Podman containers inside WSL 2.</p></div><span className={`pill development-state development-${view.status.toLowerCase()}`}>{view.status}</span></div>
  <div className="development-grid">
   <label>Project workspace <input aria-label="Project workspace" value={path} disabled={active||busy} onChange={event=>{setPath(event.target.value);setAuthorized(false)}} placeholder="C:\path\to\project"/></label>
   <label>Installed local model <select aria-label="Installed local model" value={model} disabled={active||busy||models.length===0} onChange={event=>{setModel(event.target.value);setAuthorized(false);setAllowEscalation(false);if(fallbackModel===event.target.value)setFallbackModel('')}}>{models.length===0?<option value="">No installed models detected</option>:models.map(option=><option value={option.name} key={option.name}>{option.name} · {mib(option.size)}</option>)}</select></label>
   <label>Authorized fallback model <select aria-label="Authorized fallback model" value={fallbackModel} disabled={active||busy||models.length<2} onChange={event=>{const next=changeFallbackModel(event.target.value);setFallbackModel(next.fallbackModel);setAllowEscalation(next.allowEscalation);setAuthorized(false)}}><option value="">No fallback</option>{models.filter(option=>option.name!==model).map(option=><option value={option.name} key={option.name}>{option.name} · {mib(option.size)}</option>)}</select></label>
  </div>
  <div className="development-actions"><button className="secondary" disabled={active||busy||!path.trim()} onClick={prepare}>Inspect project</button><button className="secondary" disabled={active||busy} onClick={createDemo}>Create demo workspace</button><button className="secondary" disabled={active||busy} onClick={refreshModels}>Refresh installed models</button></div>
  {modelsError&&<p className="error" role="alert">{modelsError}</p>}
  {preparation&&<div className="authorization-card"><p><b>Prepared:</b> <span className="mono">{preparation.canonical_path}</span></p><p>Detected profile: <b>{preparation.profile.replaceAll('_',' ')}</b> · verifier: <b>{preparation.test_label}</b> - authorization expires {new Date(preparation.expires_unix_ms).toLocaleTimeString()}</p><p className="small mono">Image: {preparation.image_reference}<br/>Fixed offline commands: {preparation.commands.map(command=>command.join(' ')).join(' · ')}</p>
   <label><input type="checkbox" checked={authorized} disabled={active||busy||!objective.trim()||!model} onChange={event=>setAuthorized(event.target.checked)}/> I authorize this objective and model selection, a fresh local copy, local Ollama planning, and test execution only if rootless Podman containment in Ubuntu-24.04 on WSL 2 is independently verified.</label></div>}
  <label className="objective-label">Owner objective <textarea aria-label="Owner objective" value={objective} disabled={active||busy} onChange={event=>{setAuthorized(false);setObjective(event.target.value)}} rows={4} maxLength={2000} placeholder="Describe the coding outcome and expected behavior."/></label>
  <label><input type="checkbox" checked={allowEscalation} disabled={active||busy||!fallbackModel} onChange={event=>{setAuthorized(false);setAllowEscalation(event.target.checked)}}/> Allow escalation to the explicitly selected installed fallback after repeated invalid, ineffective, or timed-out attempts.</label>
  <p className="small" role="status">{fallbackAuthorizationMessage(fallbackModel,allowEscalation)}</p>
  <div className="development-actions">
   <button disabled={!controls.canStart||busy||!preparation||!model} onClick={start}>Start AI workflow</button>
   <button className="stop-button" disabled={!controls.canCancel||cancelBusy} onClick={cancel}>Cancel run</button>
   <button className="secondary" disabled={!controls.canPause||busy} onClick={pause}>Pause safely</button>
   <button disabled={!controls.canResume||busy} onClick={resume}>Resume</button>
   <button disabled={!controls.canRecover||busy||!preparation} onClick={recover}>Recover in fresh workspace</button>
   <button className="secondary" disabled={!view.rollback_available||busy||!view.run_id} onClick={rollback}>Rollback workspace</button>
  </div>
  {view.status==='COMPLETED'&&<div className="authorization-card"><h3>Approve and export verified changes</h3><p>Approval binds your decision to the candidate checkpoint and diff digest. Export creates a new project directory and never overwrites an existing path.</p><div className="development-actions"><button disabled={!artifacts.canApprove||busy} onClick={approve}>{view.approved?'Changes approved':'Approve verified changes'}</button></div><label>New export destination <input aria-label="New export destination" value={exportPath} disabled={busy||!view.approved} onChange={event=>setExportPath(event.target.value)} placeholder="C:\\path\\to\\new-project"/></label><div className="development-actions"><button disabled={!artifacts.canExport||busy} onClick={exportProject}>Export approved project</button></div>{view.approval_sha256&&<p className="mono small">Approval SHA-256: {view.approval_sha256}</p>}{view.export_path&&<p>Exported to <span className="mono">{view.export_path}</span></p>}</div>}
  {error&&<p className="error" role="alert">{error}</p>}
  <div className="development-progress"><div><b>{view.phase}</b><span>{view.progress}%</span></div><progress value={view.progress} max="100">{view.progress}%</progress></div>
  <div className="metrics development-metrics"><article><small>Selected model</small><strong>{view.selected_model??view.model??'Not started'}</strong><small>{view.current_role??'Awaiting role'}</small></article><article><small>Completed tasks</small><strong>{view.completed_task_count}/{view.task_total||'—'}</strong><small>{view.current_task??'Waiting for an accepted plan'}</small></article><article><small>Elapsed / remaining</small><strong>{view.budget?`${(view.budget.elapsed_ms/60000).toFixed(1)}m / ${(view.budget.remaining_ms/60000).toFixed(1)}m`:'—'}</strong><small>Phase budgets accounted separately</small></article><article><small>Batch / tests</small><strong>{view.batch_total?`${view.batch_index}/${view.batch_total}`:'—'} · {view.test_attempts}</strong><small>Finite 60-minute maximum authorization</small></article></div>
  {view.repository&&<div className="development-plan"><h3>Repository intelligence</h3><p>{view.repository.total_files.toLocaleString()} files · {view.repository.total_bytes.toLocaleString()} bytes · {Object.entries(view.repository.languages).map(([language,count])=>`${language} ${count}`).join(' · ')||'No source languages'}</p><p className="small">Excluded: {view.repository.excluded.ignored} ignored/dependency · {view.repository.excluded.secret} secret · {view.repository.excluded.generated} generated · {view.repository.excluded.binary} binary · {view.repository.excluded.oversized} oversized</p><details><summary>Repository structure ({view.repository.displayed_files}{view.repository.inventory_truncated?' shown':''})</summary><div className="repository-tree">{view.repository.files.map(file=><p key={file.path}><span className="mono">{file.path}</span> <small>{file.language}{file.symbols.length>0?' · '+file.symbols.join(', '):''}</small></p>)}</div></details></div>}
  {view.context&&<div className="development-plan"><h3>Selected AI context</h3><p>{view.context.files.length} files · {view.context.used_bytes.toLocaleString()} / {view.context.budget_bytes.toLocaleString()} bytes · model capacity {view.context.model_capacity_tokens.toLocaleString()} tokens{view.context.truncated?' · budget constrained':''}</p><p className="mono">{view.context.files.join(', ')||'No matching files selected'}</p>{view.context.dependencies.length>0&&<ul>{view.context.dependencies.map(edge=><li key={`${edge.from}->${edge.to}`}><span className="mono">{edge.from} → {edge.to}</span></li>)}</ul>}</div>}
  {view.plan&&<div className="development-plan"><h3>Dependency-aware implementation plan</h3><p>{view.plan.summary}</p><ol>{view.plan.tasks.map(task=><li key={task.id}><b>{task.title}</b>{task.files.length>0&&<span className="mono"> · {task.files.join(', ')}</span>}{task.dependencies.length>0&&<small> · after {task.dependencies.join(', ')}</small>}</li>)}</ol></div>}
  {view.task_queue.length>0&&<div className="development-plan"><h3>Persistent autonomous task queue</h3><div className="repository-table"><table><thead><tr><th>Batch</th><th>Task</th><th>Dependencies</th><th>Status</th><th>Attempts</th><th>Checkpoint</th></tr></thead><tbody>{view.task_queue.map(task=><tr key={task.id}><td>{task.batch??'—'}</td><td><b>{task.title}</b><br/><span className="mono small">{task.target}</span></td><td>{task.dependencies.join(', ')||'Ready root'}</td><td>{task.status}</td><td>{task.attempts}/{task.max_attempts}</td><td className="mono small">{task.checkpoint?.slice(0,8)??'—'}</td></tr>)}</tbody></table></div></div>}
  {view.inference.length>0&&<details><summary>Inference metrics ({view.inference.length})</summary>{view.inference.map((item,index)=><p key={`${item.role}-${index}`}><b>{item.role}</b> · {item.model} · {(item.duration_ms/1000).toFixed(2)} s · {item.tokens} tokens · {item.tokens_per_second.toFixed(1)} tok/s · {item.outcome}</p>)}</details>}
  {view.blockers.length>0&&<div className="error"><b>Unresolved blockers</b><ul>{view.blockers.map(blocker=><li key={blocker}>{blocker}</li>)}</ul></div>}
  {view.workspace_path&&<p className="small">Disposable workspace: <span className="mono">{view.workspace_path}</span></p>}
  {view.changed_files.length>0&&<p>Implemented files: <span className="mono">{view.changed_files.join(', ')}</span></p>}
  <div className="development-log"><h3>Live execution log</h3><pre aria-live="polite">{boundedDevelopmentLogs(view.logs).join('\n')||'No execution events yet.'}</pre></div>
  {view.report&&<div className="completion-report"><h3>Task completion report</h3><p>{view.report}</p></div>}
  {view.evidence&&<details><summary>Completion evidence</summary>
   <p>Immutable tests: baseline {view.evidence.baseline.failed} failed / {view.evidence.baseline.tests}; candidate {view.evidence.candidate.passed} passed / {view.evidence.candidate.tests}; skipped {view.evidence.candidate.skipped}.</p>
   <p>Isolation: {view.evidence.candidate_isolation.mechanism}; rootless runtime, pinned local image, read-only Linux-staged project, immutable tests, bounded tmpfs, disabled network, dropped capabilities, no-new-privileges, resource limits and cleanup verified for baseline and candidate.</p>
   <p className="mono small">Image: {view.evidence.candidate_isolation.image_digest}<br/>Node: {view.evidence.candidate_isolation.node_version} · Memory: {Math.round(view.evidence.candidate_isolation.memory_limit_bytes/1024/1024)} MiB · CPU: {view.evidence.candidate_isolation.cpu_limit_nanos/1_000_000_000} · PIDs: {view.evidence.candidate_isolation.pids_limit}</p>
   <p className="mono small">Baseline: {view.evidence.baseline_checkpoint}<br/>Candidate: {view.evidence.candidate_checkpoint}<br/>Diff SHA-256: {view.evidence.diff_sha256}</p>
   {view.diff&&<pre className="development-diff">{view.diff}</pre>}
  </details>}
  {view.error&&<p className="error" role="alert">{developmentRunFailureMessage(view.error,view.inference)}</p>}
  <p className="small">The selected source project and Windows drives are never mounted into a container. Execution fails closed unless the exact installed image and rootless WSL 2 runtime are verified before the fixed authorized Node, TypeScript/Vite, Cargo, or Tauri command sequence starts with read-only Linux source and test mounts, isolated writable build storage, no network, no capabilities, no inherited secrets, bounded resources and confirmed cleanup. Linux Tauri compilation does not verify Windows-specific code paths or Windows runtime behavior. Checkpoints are local to the run; no remote access or push is performed.</p>
 </section>
}

type DashboardSnapshot={supervisor:Supervisor,dashboard_available:boolean,dashboard:Dashboard|null,model:ModelView|null,repository:RepositoryView|null,live:RepositoryLiveView|null,real_source:RealSourceView|null,patch:PatchView|null};
type ControllerStartup={stop_state?:string,available:boolean,code:string|null,message:string};
function App(){
 const [tasks,setTasks]=useState<Task[]>([]),[error,setError]=useState(''),[busy,setBusy]=useState(false),[status,setStatus]=useState<Supervisor|null>(null);
 const [lab,setLab]=useState<LabResult[]>([]),[labError,setLabError]=useState('');
 const [dash,setDash]=useState<Dashboard|null>(null),[dashError,setDashError]=useState(''),[consentBinding,setConsentBinding]=useState<string|null>(null),[stopping,setStopping]=useState(false),[stopNotice,setStopNotice]=useState(''),[stopFailed,setStopFailed]=useState(false);
 const [model,setModel]=useState<ModelView|null>(null),[modelError,setModelError]=useState(''),[modelConsentBinding,setModelConsentBinding]=useState<string|null>(null);
 const [repository,setRepository]=useState<RepositoryView|null>(null),[repositoryError,setRepositoryError]=useState('');
 const [live,setLive]=useState<RepositoryLiveView|null>(null),[liveError,setLiveError]=useState(''),[liveConsentBinding,setLiveConsentBinding]=useState<string|null>(null);
 const [realSource,setRealSource]=useState<RealSourceView|null>(null),[realSourceError,setRealSourceError]=useState('');
 const [patch,setPatch]=useState<PatchView|null>(null),[patchError,setPatchError]=useState(''),[patchConsentBinding,setPatchConsentBinding]=useState<PatchConsentBinding|null>(null);
 const consent=retainLabConsent(consentBinding,'dashboard',dash,status)!==null;
 const modelConsent=retainLabConsent(modelConsentBinding,'model',model,status)!==null;
 const liveConsent=retainLabConsent(liveConsentBinding,'repository',live,status)!==null;
 function setConsent(value:boolean){setConsentBinding(value?labConsentScope('dashboard',dash,status):null)}
 function setModelConsent(value:boolean){setModelConsentBinding(value?labConsentScope('model',model,status):null)}
 function setLiveConsent(value:boolean){setLiveConsentBinding(value?labConsentScope('repository',live,status):null)}
 const patchConsent=currentPatchConsent(patchConsentBinding,patch,status);
 function setPatchConsent(action:PatchAction|null){
  const scope=action===null?null:patchConsentScope(patch,status,action);
  setPatchConsentBinding(action!==null&&scope!==null?{action,scope}:null);
 }
 const key=useRef(crypto.randomUUID()),pending=useRef(false),stopPending=useRef(false),refreshing=useRef(false),revision=useRef(0),reads=useRef<ControllerReads>({});
 const dashboardObservation=useRef<ControllerObservation<Supervisor>|null>(null);
 const [lastStatusAt,setLastStatusAt]=useState<number|null>(null),[statusError,setStatusError]=useState('');
 const [now,setNow]=useState(()=>observationNow()),[manualRefreshing,setManualRefreshing]=useState(false);
 const [controllerStartup,setControllerStartup]=useState<ControllerStartup|null>(null);
 const [development,setDevelopment]=useState<DevelopmentView>({status:'IDLE',phase:'Awaiting project authorization',progress:0,project_path:null,run_id:null,recovery_of:null,workspace_path:null,objective:null,model:null,plan:null,changed_files:[],test_attempts:0,logs:[],report:null,error:null,baseline_checkpoint:null,candidate_checkpoint:null,rollback_available:false,diff:null,evidence:null,repository:null,context:null,current_task:null,task_index:0,task_total:0,current_role:null,task_queue:[],batch_index:0,batch_total:0,inference:[],blockers:[],budget:null,selected_model:null,completed_task_count:0,approved:false,approval_sha256:null,export_path:null});
 const mounted=useRef(false),developmentPending=useRef(false),developmentRefreshing=useRef(false),developmentRevision=useRef(0);
 const devObservation=useRef<ControllerObservation<DevelopmentView>|null>(null),[devObservedAt,setDevObservedAt]=useState<number|null>(null);
 const devCurrent=developmentStatusObservationCurrent(devObservedAt,now);
 const [devPreparation,setDevPreparationState]=useState<DevelopmentPreparation|null>(null),[devPath,setDevPath]=useState(''),[devObjective,setDevObjective]=useState(''),[devModel,setDevModel]=useState(''),[devModels,setDevModels]=useState<InstalledDevelopmentModel[]>([]),[devModelsError,setDevModelsError]=useState(''),[devConsent,setDevConsent]=useState<string|null>(null),[devBusy,setDevBusy]=useState(false),[devError,setDevError]=useState('');
 const devPreparationRef=useRef<DevelopmentPreparation|null>(null);
 function setDevPreparation(value:DevelopmentPreparation|null){devPreparationRef.current=value;setDevPreparationState(value)}
 function editDevelopmentPath(value:string){
  if(developmentPending.current||stopPending.current)return;
  setDevPreparation(null);setDevAuthorized(false);setDevPath(value);
 }
 const [devFallbackModel,setDevFallbackModel]=useState(''),[devAllowEscalation,setDevAllowEscalation]=useState(false);
 const devConsentRef=useRef<string|null>(null);
 const devScope=developmentLaunchScope(devPreparation,development,devObjective,devModel,devFallbackModel,devAllowEscalation);
 const devAuthorized=devScope!==null&&devConsent===devScope;
 function setDevAuthorized(value:boolean){const next=value?devScope:null;devConsentRef.current=next;setDevConsent(next)}
 useLayoutEffect(()=>{if(devConsentRef.current!==null&&devConsentRef.current!==devScope)setDevAuthorized(false)},[devScope]);
 const [modelRefreshing,setModelRefreshing]=useState(false);
 const modelRefreshPending=useRef(false),modelInventory=useRef<InstalledDevelopmentModel[]|null>(null);
 const [devExportPath,setDevExportPath]=useState('');
 const health=connectionHealth({controllerAvailable:!!status,lastSuccessAt:lastStatusAt,controllerError:statusError.length>0,now});
 const stopUncertain=useRef(false),stopLatch=useRef(false);
 const nativeStopLatched=useSyncExternalStore(sessionStop.subscribe,sessionStop.getSnapshot)!==null;
 const connected=controllerMutationAllowed(status,development)&&health.current&&!stopFailed&&!nativeStopLatched&&devCurrent;
 function recordEmergencyLatch(error:string|null,requested=false){
  if(emergencyStopLatched(false,error,requested))sessionStop.request();
 }
 function syncEmergencyLatch(){
  if(stopLatch.current||sessionStop.getSnapshot()===null)return;
  stopLatch.current=true;++revision.current;++developmentRevision.current;
  invalidateDashboardObservation();recordDevelopmentObservation(null);
  setConsent(false);setModelConsent(false);setLiveConsent(false);setPatchConsent(null);
  setDevAuthorized(false);setDevAllowEscalation(false);setDevPreparation(null);
 }
 useLayoutEffect(()=>{
  mounted.current=true;
  const unsubscribe=sessionStop.subscribe(syncEmergencyLatch);syncEmergencyLatch();
  return()=>{mounted.current=false;++revision.current;++developmentRevision.current;unsubscribe()};
 },[]);
 function dashboardActionCurrent(){const observedNow=observationNow();return mounted.current&&sessionStop.getSnapshot()===null&&!stopUncertain.current&&controllerMutationAllowed(status,devObservation.current?.value??null)&&developmentStatusObservationCurrent(devObservation.current?.observedAt??null,observedNow)&&controllerActionCurrent(dashboardObservation.current,status,lastStatusAt,observedNow)}
 function invalidateDashboardObservation(){dashboardObservation.current=null;setLastStatusAt(null)}
 async function readDashboard(){
  if(!mounted.current)return;
  await runStatusPoll({pending,stopPending,refreshing,revision},()=>invoke<DashboardSnapshot>('dashboard_snapshot'),(v,observedAt)=>{
   if(v.supervisor&&controllerStopConfirmed(v.supervisor))sessionStop.confirm();
   requireSupervisorView(v.supervisor);
   requireDashboardAvailability(v.dashboard_available,v.dashboard);
   const dashboard=v.dashboard_available&&v.dashboard!==null?requireDashboardView(v.dashboard):null;
   const model=v.model===null?null:requireModelView(v.model);
    const live=v.live===null?null:requireRepositoryLiveView(v.live);
   const patch=v.patch===null?null:requirePatchView(v.patch);
   const repository=v.repository===null?null:requireRepositoryReview(v.repository);
   const realSource=v.real_source===null?null:requireRealSourceReview(v.real_source);
   dashboardObservation.current={value:v.supervisor,observedAt};
   setStatus(v.supervisor);setLastStatusAt(observedAt);setNow(observationNow());setStatusError('');
   setDash(dashboard);setDashError(v.dashboard_available?'':'Dashboard lab status unavailable; no confirmed worker state.');
   setModel(model);setModelError('');
   setRepository(repository);setRepositoryError('');
   setLive(live);setLiveError('');
   setRealSource(realSource);setRealSourceError('');
   setPatch(patch);setPatchError('');
   setConsentBinding(current=>retainLabConsent(current,'dashboard',dashboard,v.supervisor));
   setModelConsentBinding(current=>retainLabConsent(current,'model',model,v.supervisor));
   setLiveConsentBinding(current=>retainLabConsent(current,'repository',live,v.supervisor));
   setPatchConsentBinding(current=>currentPatchConsent(current,patch,v.supervisor)!==null?current:null);
  },()=>{
   invalidateDashboardObservation();
   setStatus(null);setStatusError('Controller status unavailable. Previous observations are not current; no task execution is permitted.');
   setDash(null);setModel(null);setRepository(null);setLive(null);setRealSource(null);setPatch(null);
   setConsent(false);setModelConsent(false);setLiveConsent(false);setPatchConsent(null);
   setDashError('');setModelError('');setRepositoryError('');setLiveError('');setRealSourceError('');setPatchError('');
  });
 }
 function refreshDashboard(){
  if(!mounted.current)return Promise.resolve();
  return coordinateReads(reads.current,{pending,stopPending,revision},false,[readDashboard]);
 }
 function refresh(){
  if(!mounted.current)return Promise.resolve();
  void refreshDevelopment();
  return coordinateReads(reads.current,{pending,stopPending,revision},true,[
   readDashboard,
   async current=>{
   try{const rows=await invoke<Task[]>('task_list');if(current()){setTasks(requireTaskRows(rows));setError('')}}
   catch{if(current()){setTasks([]);setError('Request registry unavailable or rejected.')}}
   },
   async current=>{
   try{const rows=await invoke<LabResult[]>('integration_history');if(current()){setLab(requireIntegrationRows(rows));setLabError('')}}
   catch{if(current()){setLab([]);setLabError('Integration history unavailable or rejected.')}}
   },
  ]);
 }
 function recordDevelopmentObservation(observation:ControllerObservation<DevelopmentView>|null){devObservation.current=observation;setDevObservedAt(observation?.observedAt??null);}
 function developmentActionCurrent(){return controllerActionCurrent(devObservation.current,development,devObservedAt,observationNow())}
 function validateDevelopmentResponse(view:DevelopmentView):DevelopmentView{
  // A recognizable emergency report must remain latched even if the rest is malformed.
  recordEmergencyLatch(view?.error??null);
  return requireDevelopmentRenderView(requireDevelopmentStatusObservation(view));
 }
 async function refreshDevelopment(){
  if(!mounted.current)return;
  await runStatusPoll({pending:developmentPending,stopPending,refreshing:developmentRefreshing,revision:developmentRevision},()=>invoke<DevelopmentView>('development_status'),(v,observedAt)=>{
   validateDevelopmentResponse(v);recordDevelopmentObservation({value:v,observedAt});setNow(observationNow());setDevelopment(v);setDevError(current=>developmentPollError(current,true))
  },()=>{recordDevelopmentObservation(null);setDevAuthorized(false);setDevPreparation(null);setDevError(current=>developmentPollError(current,false))});
 }
 async function refreshDevelopmentModels(){
  if(!mounted.current||modelRefreshPending.current||stopPending.current)return;
  modelRefreshPending.current=true;modelInventory.current=null;setModelRefreshing(true);
  setDevAuthorized(false);setDevAllowEscalation(false);
  try{
   const installed=requireDevelopmentModels(await invoke<InstalledDevelopmentModel[]>('development_models'));
   modelInventory.current=installed;setDevModels(installed);
   setDevModel(current=>selectDevelopmentModel(installed,current));setDevFallbackModel('');
   setDevModelsError(installed.length===0?'Ollama is available, but no installed models were reported. DAKZO will not download one automatically.':'');
  }catch(error){modelInventory.current=null;setDevModels([]);setDevModel('');setDevFallbackModel('');setDevModelsError(developmentErrorMessage(error))}
  finally{setDevAuthorized(false);setDevAllowEscalation(false);modelRefreshPending.current=false;setModelRefreshing(false)}
 }
 useEffect(()=>{
  void invoke<ControllerStartup>('controller_startup_status').then(requireControllerStartup).then(setControllerStartup).catch(()=>setControllerStartup({available:false,code:'status_unavailable',message:'Controller startup status could not be read.'}));
  void refresh();
  void refreshDevelopmentModels();
  const pollTimer=window.setInterval(()=>{void refreshDashboard();void refreshDevelopment()},350);
  const clockTimer=window.setInterval(()=>setNow(observationNow()),1_000);
  return()=>{window.clearInterval(pollTimer);window.clearInterval(clockTimer)};
 },[]);
 function beginDevelopmentAction(allowUnavailable=false){
  if(!mounted.current||(!allowUnavailable&&(!dashboardActionCurrent()||!developmentActionCurrent())))return null;
  const rev=beginStatusMutation({pending:developmentPending,stopPending,revision:developmentRevision});
  if(rev!==null){recordDevelopmentObservation(null);setDevBusy(true);setDevError('')}
  return rev;
 }
 function currentDevelopmentAction(rev:number,allowStop=false){
  return currentStatusMutation({pending:developmentPending,stopPending,revision:developmentRevision},rev,{mounted:mounted.current,stopLatched:sessionStop.getSnapshot()!==null,allowStop});
 }
 function finishDevelopmentAction(){
  developmentPending.current=false;if(!mounted.current)return;setDevBusy(false);void refreshDevelopment();
 }
 async function prepareDevelopment(selectedPath=devPath){
  if(devBusy||!selectedPath.trim())return;const rev=beginDevelopmentAction();if(rev===null)return;
  setDevAuthorized(false);setDevPreparation(null);
  try{const prepared=await invoke<DevelopmentPreparation>('development_prepare',{request:{api_version:1,project_path:selectedPath.trim()}});if(!currentDevelopmentAction(rev))return;requireDevelopmentPreparation(prepared);setDevPreparation(prepared);setDevPath(prepared.canonical_path)}
  catch{if(!currentDevelopmentAction(rev))return;setDevPreparation(null);setDevError('Project preparation was rejected. Phase 1 accepts a bounded Node project with at least one explicit .test/.spec file; unsupported isolation or empty test suites fail closed.')}
  finally{finishDevelopmentAction()}
 }
 async function createDevelopmentDemo(){
  if(devBusy)return;const rev=beginDevelopmentAction();if(rev===null)return;
  setDevAuthorized(false);setDevPreparation(null);
  try{const selected=await invoke<string>('development_create_demo');if(!currentDevelopmentAction(rev))return;requireDevelopmentDemoPath(selected);
   const prepared=await invoke<DevelopmentPreparation>('development_prepare',{request:{api_version:1,project_path:selected}});if(!currentDevelopmentAction(rev))return;requireDevelopmentPreparation(prepared);setDevPath(prepared.canonical_path);setDevObjective('Repair the failing calculator so answer() returns 42 and all tests pass.');setDevPreparation(prepared)}
  catch{if(!currentDevelopmentAction(rev))return;setDevError('The bundled isolated-development demo project could not be created.')}
  finally{finishDevelopmentAction()}
 }
 async function runDevelopment(recovery:boolean){
  if(devBusy||!devAuthorized||modelRefreshPending.current||modelInventory.current!==devModels)return;
  if(!developmentPreparationCurrent(devPreparation,devPreparationRef.current,devPath,Date.now())){
   setDevAuthorized(false);setDevPreparation(null);setDevError('Project preparation is no longer current. Inspect the project and authorize it again.');return;
  }
  const controls=developmentControls(development.status,true,devObjective);
  if(devScope===null||devConsentRef.current!==devScope||!(recovery?controls.canRecover:controls.canStart)){
   setDevAuthorized(false);setDevError('Development launch authorization changed. Review the current operation and authorize it again.');return;
  }
  const selection=developmentModelRequest(devModels,devModel,devFallbackModel,devAllowEscalation);
  if(!selection){setDevAuthorized(false);setDevAllowEscalation(false);setDevError('Model selection is no longer current. Refresh installed models and authorize a new selection.');return}
  const rev=beginDevelopmentAction();if(rev===null)return;
  const request={api_version:1,authorization_token:devPreparation.authorization_token,objective:devObjective,...selection,project_budget_seconds:3600,recovery_run_id:recovery&&development.status==='FAILED'?development.run_id:null};
  try{const view=await invoke<DevelopmentView>(recovery?'development_recover':'development_start',{request});if(!currentDevelopmentAction(rev))return;setDevelopment(validateDevelopmentResponse(view));setDevAuthorized(false);setDevPreparation(null)}
  catch(error){if(!currentDevelopmentAction(rev))return;setDevAuthorized(false);setDevPreparation(null);setDevError(developmentErrorMessage(error));void refreshDevelopmentModels()}
  finally{finishDevelopmentAction()}
 }
 async function cancelDevelopment(){
  if(devBusy)return;const rev=beginDevelopmentAction(true);if(rev===null)return;
  setDevAuthorized(false);setDevPreparation(null);
  try{const view=await requestDevelopmentCancellation(()=>invoke<DevelopmentView>('development_cancel'));if(!currentDevelopmentAction(rev,true))return;setDevelopment(validateDevelopmentResponse(view))}
  catch{if(!currentDevelopmentAction(rev,true))return;setDevError('Cancellation acknowledgement is unavailable. Use Emergency stop and do not assume the worker exited.')}
  finally{finishDevelopmentAction()}
 }
 async function pauseDevelopment(){
  if(devBusy||!development.run_id||!developmentControls(development.status,false,'').canPause)return;const rev=beginDevelopmentAction();if(rev===null)return;
  try{const view=await invoke<DevelopmentView>('development_pause');if(!currentDevelopmentAction(rev))return;setDevelopment(requireDevelopmentRunControlResponse(development,validateDevelopmentResponse(view),'pause'))}
  catch{if(!currentDevelopmentAction(rev))return;setDevError('Pause was not acknowledged. The current bounded operation may still be active.')}
  finally{finishDevelopmentAction()}
 }
 async function resumeDevelopment(){
  if(devBusy||!development.run_id||!developmentControls(development.status,false,'').canResume)return;const rev=beginDevelopmentAction();if(rev===null)return;
  try{const view=await invoke<DevelopmentView>('development_resume');if(!currentDevelopmentAction(rev))return;setDevelopment(requireDevelopmentRunControlResponse(development,validateDevelopmentResponse(view),'resume'))}
  catch{if(!currentDevelopmentAction(rev))return;setDevError('Resume was not verified. Revalidation or execution may already be in progress; refresh status before retrying.')}
  finally{finishDevelopmentAction()}
 }
 async function rollbackDevelopment(){
  if(devBusy||!development.run_id||development.status!=='COMPLETED'||!development.rollback_available)return;const rev=beginDevelopmentAction();if(rev===null)return;
  try{const view=await invoke<DevelopmentView>('development_rollback',{request:{api_version:1,run_id:development.run_id}});if(!currentDevelopmentAction(rev))return;setDevelopment(requireDevelopmentRollbackResponse(development,validateDevelopmentResponse(view)))}
  catch{if(!currentDevelopmentAction(rev))return;setDevError('Rollback was not verified. The workspace outcome is uncertain; refresh status and preserve evidence before retrying.')}
  finally{finishDevelopmentAction()}
 }
 async function approveDevelopment(){
  if(devBusy||!development.run_id||development.status!=='COMPLETED')return;const rev=beginDevelopmentAction();if(rev===null)return;
  try{const view=await invoke<DevelopmentView>('development_approve',{request:{api_version:1,run_id:development.run_id}});if(!currentDevelopmentAction(rev))return;setDevelopment(requireDevelopmentArtifactResponse(development,validateDevelopmentResponse(view)))}
  catch(error){if(!currentDevelopmentAction(rev))return;setDevError(developmentErrorMessage(error))}
  finally{finishDevelopmentAction()}
 }
 async function exportDevelopment(){
  const destination=devExportPath.trim();if(devBusy||!development.run_id||development.status!=='COMPLETED'||!development.approved||!destination)return;const rev=beginDevelopmentAction();if(rev===null)return;
  try{const view=await invoke<DevelopmentView>('development_export',{request:{api_version:1,run_id:development.run_id,destination}});if(!currentDevelopmentAction(rev))return;setDevelopment(requireDevelopmentArtifactResponse(development,validateDevelopmentResponse(view),destination))}
  catch(error){if(!currentDevelopmentAction(rev))return;setDevError(developmentErrorMessage(error))}
  finally{finishDevelopmentAction()}
 }
 async function refreshNow(){
  if(manualRefreshing||pending.current||stopPending.current)return;
  setManualRefreshing(true);
  try{await refresh()}finally{setManualRefreshing(false)}
 }
 async function submit(){
  if(pending.current||stopPending.current||!dashboardActionCurrent())return;
  invalidateDashboardObservation();pending.current=true;setBusy(true);const rev=++revision.current;
  try{requireTaskSubmissionId(await invoke<unknown>('task_submit',{request:{api_version:1,idempotency_key:key.current}}));key.current=crypto.randomUUID()}
  catch{setError('Request rejected or outcome uncertain. Retry uses the same request key.');return}
  finally{pending.current=false;setBusy(false)}
  if(rev===revision.current)await refresh();
 }
 async function start(){
  if(!dash?.can_start||!consent||!status||!dashboardActionCurrent()||pending.current||stopPending.current)return;
  invalidateDashboardObservation();pending.current=true;setBusy(true);setConsent(false);setStopNotice('');setStopFailed(false);const rev=++revision.current;
  try{const d=await invoke<Dashboard>('dashboard_start',{request:{api_version:1,run_id:dash.run_id,generation:dash.stop_generation}});if(rev===revision.current){setDash(requireDashboardView(d));setDashError('')}}
  catch{if(rev===revision.current){setDashError('Start rejected or uncertain. This authorization cannot be retried.');setDash(old=>old?{...old,can_start:false}:old)}}
  finally{pending.current=false;setBusy(false);void refreshDashboard()}
 }
 async function startModel(){
  if(!model?.can_start||!modelConsent||!status||!dashboardActionCurrent()||pending.current||stopPending.current)return;
  invalidateDashboardObservation();pending.current=true;setBusy(true);setModelConsent(false);setStopNotice('');setStopFailed(false);const rev=++revision.current;
  try{const v=await invoke<ModelView>('model_start',{request:{api_version:1,run_id:model.run_id,generation:status.stop_generation}});if(rev===revision.current){setModel(requireModelView(v));setModelError('')}}
  catch{if(rev===revision.current){setModelError('Inference start rejected or uncertain. Do not retry this run.');setModel(old=>old?{...old,can_start:false}:old)}}
  finally{pending.current=false;setBusy(false);void refreshDashboard()}
 }
 async function startRepository(){
  if(!live?.can_start||!liveConsent||!status||!dashboardActionCurrent()||pending.current||stopPending.current)return;
  invalidateDashboardObservation();pending.current=true;setBusy(true);setLiveConsent(false);setStopNotice('');setStopFailed(false);const rev=++revision.current;
  try{const v=await invoke<RepositoryLiveView>('repository_live_start',{request:{api_version:1,run_id:live.run_id,generation:status.stop_generation}});if(rev===revision.current){setLive(requireRepositoryLiveView(v));setLiveError('')}}
  catch{if(rev===revision.current){setLiveError('Repository start rejected or uncertain. Do not retry this authorization.');setLive(old=>old?{...old,can_start:false}:old)}}
  finally{pending.current=false;setBusy(false);void refreshDashboard()}
 }
 async function runPatch(action:PatchAction){
  if(!patch?.summary||!status||!dashboardActionCurrent()||patchConsent!==action||pending.current||stopPending.current||
     !(action==='apply'?patch.can_apply:action==='validate'?patch.can_validate:patch.can_rollback))return;
  invalidateDashboardObservation();pending.current=true;setBusy(true);setPatchConsent(null);setStopNotice('');setStopFailed(false);const rev=++revision.current;
  try{const v=await invoke<PatchView>('patch_action',{request:{api_version:1,run_id:patch.run_id,approval_sha256:patch.summary.approval_sha256,generation:status.stop_generation,action}});
    if(rev===revision.current){setPatch(requirePatchView(v));setPatchError('')}}
  catch{if(rev===revision.current){setPatchError('Patch action rejected or uncertain. Review retained state; do not retry an incomplete operation.');setPatch(old=>old?{...old,can_apply:false,can_validate:false,can_rollback:false}:old)}}
  finally{pending.current=false;setBusy(false);void refreshDashboard()}
 }
 async function stop(){
  if(stopPending.current)return;
  const actionPending=developmentPending.current;
  const developmentWasCurrent=developmentActionCurrent();
  recordEmergencyLatch(null,true);
  recordDevelopmentObservation(null);
  invalidateDashboardObservation();stopPending.current=true;++developmentRevision.current;setStopping(true);setConsent(false);setModelConsent(false);setLiveConsent(false);setPatchConsent(null);setStopFailed(false);setStopNotice('Stop request in progress…');++revision.current;
  setDash(old=>old?{...old,can_start:false}:old);setModel(old=>old?{...old,can_start:false}:old);setLive(old=>old?{...old,can_start:false}:old);setPatch(old=>old?{...old,can_apply:false,can_validate:false,can_rollback:false}:old);
  setDevAuthorized(false);setDevAllowEscalation(false);
  setDevPreparation(null);
  stopUncertain.current=true;
  try{
   const developmentActive=stopFailed||nativeStopLatched||emergencyStopEnabled(false,development.status,actionPending||devPreparation!==null,developmentWasCurrent);
   let storage:string="unconfirmed";
   const result=await requestEmergencyStops(
    async()=>{
     const receipt=interpretStopReceipt(await invoke<unknown>('supervisor_stop'));
     storage=receipt.storage==='unknown'?'unconfirmed':receipt.storage;
     if(!receipt.confirmed)throw Error('Stop state unconfirmed');
     sessionStop.confirm();
    },
    developmentActive?async()=>{await requestDevelopmentCancellation(()=>invoke<DevelopmentView>('development_cancel'))}:undefined,
   );
   if(result.controller==='unknown'){
    setStatus(null);setStatusError('Controller stop acknowledgement unavailable.');
   }
   const uncertain=actionPending||result.controller!=='acknowledged'||result.development==='unknown';
   stopUncertain.current=uncertain;setStopFailed(uncertain);
   const messages=[result.controller==='acknowledged'?'Controller acknowledged stop.':'Controller stop unconfirmed.'];
   if(storage==="none")messages.unshift("STOP NOT SAVED. Work is blocked in this window. Do not close DAKZO.");
   else if(storage==="unconfirmed")messages.unshift("Stop storage unconfirmed. Do not close DAKZO.");
   else messages.push("Stop saved: "+storage+".");
   if(actionPending)messages.push('A development action was pending. Its outcome is unconfirmed.');
   else if(developmentActive)messages.push(result.development==='acknowledged'?'Development cancellation acknowledged.':'Development cancellation unconfirmed.');
   if(uncertain)messages.push('Actions blocked. Retry Emergency stop.');
   messages.push('Check termination evidence before assuming workers exited.');
   setStopNotice(messages.join(' '));
  }finally{stopPending.current=false;setStopping(false);void refreshDashboard();void refreshDevelopment()}
 }
 const visiblePreparation=!nativeStopLatched&&developmentPreparationCurrent(devPreparation,devPreparation,devPath,Date.now())?devPreparation:null;
 return <div className="layout"><aside><div className="brand">DAKZO<span>AI COMMAND CENTER</span></div><a className="nav" href="#overview">Overview</a><a className="nav" href="#development">AI Development</a><a className="nav muted" href="#supervisor">Supervisor</a><a className="nav muted" href="#tasks">Synthetic tasks</a><footer>v0.2.0 · controlled development</footer></aside><main>
 <div className="safety-bar" aria-label="Emergency stop controls">
  <div className="safety-info"><div className="safety-heading">Safety controls <span className="safety-label" aria-live="polite">{['COPYING','RECOVERING','BASELINE_TEST','PLANNING','IMPLEMENTING','TESTING','DIAGNOSING','REPAIRING','VERIFYING','REVIEWING','PAUSING','PAUSED','INTERRUPTED','BLOCKED','CANCELLING'].includes(development.status)?'AI DEVELOPMENT · '+development.status.replaceAll('_',' '):dash?.stop_confirmed?'UI STOP CONFIRMED':dash?.worker_state==='LIVE_OBSERVED'?'LIVE OBSERVED':dash?.worker_state==='STARTING'?'STARTING':dash?.termination_confirmed?'EXIT CONFIRMED':live?.status==='CANCELLING'?'REPOSITORY CANCELLING':live?.status==='RUNNING'?live.phase.replaceAll('_',' '):live?.status==='CANCELLED'?'REPOSITORY CLIENT REQUEST ENDED':model?.status==='CANCELLING'?'INFERENCE CANCELLING':model?.status==='RUNNING'?(model.phase==='INFERENCE_REQUEST_SENT'?'INFERENCE REQUEST SENT':'INFERENCE RUNNING'):model?.status==='CANCELLED'?'CLIENT REQUEST ENDED':'Preview dispatch locked'}</span></div>
   <div className={stopFailed?'safety-message error':'safety-message'} role={stopFailed?'alert':'status'}>{stopNotice||(dash?.mode==='hold'&&!dash.review_only?'When LIVE OBSERVED appears, click Emergency stop here.':'Available while viewing any dashboard section.')}{nativeStopLatched&&' Actions remain blocked; restart requires protected authorization. Verify termination separately.'}</div>
  </div>
  <button type="button" className="stop-button" disabled={stopping} onClick={stop}>{stopping?'Stopping…':'Emergency stop'}</button>
 </div>
 <div className="main-scroll"><header id="overview"><div><p className="eyebrow">CONTROLLED LOCAL ENGINEERING</p><h1>Command Center</h1></div><div className="header-actions"><span className="pill">Preview locked · Development explicit</span><button type="button" className="secondary refresh-button" disabled={manualRefreshing||busy||stopping} onClick={()=>void refreshNow()}>{manualRefreshing?'Refreshing…':'Refresh data'}</button></div></header>
 <div className="notice">The locked preview and historical safety labs remain unchanged. AI Development is a separate owner-authorized Rust workflow: local Ollama proposes bounded targeted source edits, immutable original tests execute only in rootless Podman inside WSL 2, and completion requires source-manifest readback plus local Git evidence. It never invokes the nested Codex runner, mounts a Windows drive, or writes the selected source project.</div>
 <div className="metrics"><article className={`connection-card connection-${health.state}`}><small>Controller</small><strong aria-live="polite">{health.label}</strong><small>{status?'Last observed PID '+status.controller_pid:'Waiting for a current observation'}</small></article><article><small>AI development</small><strong>{devCurrent?development.status:'Unconfirmed'}</strong><small>{devCurrent?development.phase:'Awaiting current development status'}</small></article><article><small>Locked preview dispatch</small><strong>Locked</strong><small>Existing controls preserved</small></article></div>
 <DevelopmentPanel view={development} preparation={visiblePreparation} path={devPath} setPath={editDevelopmentPath} objective={devObjective} setObjective={setDevObjective} model={devModel} setModel={setDevModel} fallbackModel={devFallbackModel} setFallbackModel={setDevFallbackModel} allowEscalation={devAllowEscalation} setAllowEscalation={setDevAllowEscalation} models={devModels} modelsError={devModelsError} refreshModels={()=>void refreshDevelopmentModels()} authorized={devAuthorized&&visiblePreparation!==null} setAuthorized={setDevAuthorized} busy={devBusy||stopping||stopFailed||nativeStopLatched||modelRefreshing||!connected} cancelBusy={devBusy||stopping} error={devError||(!connected&&!devBusy&&!stopping&&!nativeStopLatched?'Controller or development safety status is not ready. Ordinary development actions are blocked.':'')} prepare={()=>void prepareDevelopment()} createDemo={()=>void createDevelopmentDemo()} start={()=>void runDevelopment(false)} cancel={()=>void cancelDevelopment()} pause={()=>void pauseDevelopment()} resume={()=>void resumeDevelopment()} recover={()=>void runDevelopment(true)} rollback={()=>void rollbackDevelopment()} approve={()=>void approveDevelopment()} exportPath={devExportPath} setExportPath={setDevExportPath} exportProject={()=>void exportDevelopment()}/>
 <section id="supervisor"><div className="sectionhead"><div><h2>Supervisor</h2>{controllerStartup?.available===false&&<p className="error" role="alert">Controller unavailable ({controllerStartup.code??'startup_failed'}): {controllerStartup.message} No execution is permitted.</p>}{statusError&&<p className="error" role="alert">{statusError}</p>}{health.state==='stale'&&<p className="error" role="alert">Controller status is stale. Start and mutation controls are disabled until a current observation succeeds.</p>}<p className="small">Last successful status observation: {lastStatusAt===null?'Not yet available':health.ageMs===null?'Unconfirmed':Math.floor(health.ageMs/1000)+'s ago'} · observation only, not a liveness guarantee.</p><p>Recovery state: {status?.stop_state??(controllerStartup?.available===false?"RECOVERY_BLOCKED":"Awaiting verification")}</p><p>Main stop latch: {status?(status.stop_latched?'SET':'UNEXPECTED — dispatch prohibited'):'Unconfirmed'} · Generation: {status?.stop_generation??'—'}</p><p>Active leases: {status?.active_leases??'—'} · Unresolved operations: {status?.unresolved_operations??'—'}</p></div></div><p>Use the persistent Emergency stop control at the top of the window. Stop attempts native lab termination, cancels local inference transport, latches the supervisor and quarantines unresolved work. A durable latch alone is not confirmation of worker exit. Resume is not available.</p></section>
 <section className="dashboard-lab"><div className="sectionhead"><div><h2>Dashboard execution lab · 6E</h2><p>{dash?dash.review_only?'Recovery / evidence review only':'One-shot owner-prepared synthetic execution':'Not enabled in this session. Normal execution remains locked.'}</p></div><span className="pill">{dash?.review_only?'Review only':dash?.can_start?'Awaiting consent':dash?'Authorization closed':'Locked'}</span></div>
 {dashError&&<p className="error" role="alert">{dashError}</p>}
 {dash&&<><p className="mono">Run: {dash.run_id}</p><p>Fixed action: {dash.mode==='count'?'Read-only synthetic file count (3 files)':'Bounded synthetic hold for emergency stop'}</p>
 <div className="metrics"><article><small>Worker observation</small><strong>{dash.worker_state.replaceAll('_',' ')}</strong><small>Host PID: {dash.host_pid??'—'} · Worker PID: {dash.worker_pid??'—'}</small></article><article><small>Task / operation</small><strong>{dash.task_state}</strong><small>{dash.operation_state??'No operation'}</small></article><article><small>Lab stop latch</small><strong>{dash.stop_latched?'SET':'CLEARED FOR ONE RUN'}</strong><small>Generation: {dash.stop_generation}</small></article></div>
 <p>Lab active leases: {dash.active_leases} · Unresolved operations: {dash.unresolved_operations}</p>
 <p>Termination: {dash.termination_confirmed?'Confirmed by native exit and empty job evidence':'Not confirmed'} {dash.termination_reason?' ('+dash.termination_reason+')':''} · UI stop: {dash.stop_confirmed?'Confirmed within target':'Not confirmed'} {dash.stop_latency_ms!==null?' · '+dash.stop_latency_ms+' ms':''}</p>
 <p>Verified file count: {dash.file_count??'—'} · Evidence: {dash.evidence_verified?'Verified readback':'Not verified'}</p>
 {dash.evidence_sha256&&<p className="mono">SHA-256: {dash.evidence_sha256}</p>}
 {dash.error&&<p role="alert" className="error">{dash.error}</p>}
 {dash.can_start&&<div className="consent"><label><input type="checkbox" checked={consent} disabled={busy||stopping||!connected} onChange={e=>setConsent(e.target.checked)}/> I authorize this one fixed synthetic action only.</label><button disabled={!consent||busy||stopping||!connected} onClick={start}>Start synthetic worker</button></div>}
 <p className="small">A live marker is a recent observation, not a guarantee of current liveness. The native host independently limits hold to 20 seconds and count to 5 seconds. Stopped or interrupted tasks remain RECOVERING / UNKNOWN; no automatic retry.</p></>}
 </section>
 <section className="model-lab"><div className="sectionhead"><div><h2>Local AI evaluation · Phase 7</h2><p>{model?model.review_only?'Evidence review only · no network calls authorized':'One-shot synthetic evaluation via local Ollama':'Not enabled in this session. No inference or remote model requests.'}</p></div><span className="pill">{model?.review_only?'Review only':model?.status??'Locked'}</span></div>
 {modelError&&<p role="alert" className="error">{modelError}</p>}
 {model&&<>
 <p className="mono">Run: {model.run_id} · {model.model}</p>
 <p className="mono">Pinned model digest: {model.model_digest}</p>
 <p>Endpoint: 127.0.0.1:11434 · {model.mode==='cancel'?'CPU-only cancellation probe':'Four fixed coding and instruction-boundary questions'}</p>
 <p className="small">Client deadline: {model.case_budget_seconds} s per question · {model.run_budget_seconds} s overall · 192 output tokens per request.</p>
 <div className="metrics"><article><small>State</small><strong>{model.status}</strong><small>{model.phase.replaceAll('_',' ')}</small></article><article><small>{model.evidence_verified?'Cases passed / total':'Provisional score / total'}</small><strong>{model.passed_cases}/{model.total_cases}</strong><small>Completed: {model.completed_cases} · Current: {model.current_case||'—'}</small></article><article><small>Elapsed</small><strong>{(model.elapsed_ms/1000).toFixed(1)} s</strong><small>Ollama version: {model.server_version??'—'}</small></article></div>
 {model.model_info&&<p>Installed model: {mib(model.model_info.size_bytes)} · {model.model_info.parameters} · {model.model_info.quantization}</p>}
 {model.can_start&&<div className="consent"><label><input type="checkbox" checked={modelConsent} disabled={busy||stopping||!connected} onChange={e=>setModelConsent(e.target.checked)}/> I authorize only this fixed local synthetic inference.</label><button disabled={!modelConsent||busy||stopping||!connected} onClick={startModel}>Start local AI evaluation</button></div>}
 {model.status==='RUNNING'&&model.mode==='cancel'&&<p>Click the persistent Emergency stop button when INFERENCE REQUEST SENT appears.</p>}
 {model.error&&<p role="alert" className="error">{model.error}</p>}
 {model.cases.length>0&&!model.evidence_verified&&<p className="small">Provisional model responses — not an accepted or persisted result.</p>}
 {model.cases.length>0&&<div className="model-case-list">{model.cases.map(c=><article key={c.id} className="model-case">
  <div className="model-case-title"><h3>{c.id.replaceAll('_',' ')}</h3><span className={c.passed?'model-pass':'error'}>{c.passed?'PASS':'FAIL'}</span></div>
  <div className="model-case-metrics">
   <div><small>Answer / expected</small><b>{c.answer??'Invalid'} / {c.expected}</b></div>
   <div><small>Elapsed</small><b>{(c.elapsed_ms/1000).toFixed(2)} s</b></div>
   <div><small>Generation</small><b>{(c.output_tokens*1e9/c.eval_ns).toFixed(1)} tok/s</b></div>
   <div><small>Provider memory sample</small><b>{c.resources?mib(c.resources.loaded_bytes)+' loaded · '+mib(c.resources.vram_bytes)+' VRAM':'Unavailable'}</b></div>
  </div>
  <p className="model-explanation">{c.explanation??'Response schema rejected'}</p>
 </article>)}</div>}
 <p>Client request ended: {model.client_request_ended?'Yes':'Not confirmed'} · Cancellation requested: {model.cancellation_requested?'Yes':'No'} · Cancelled while awaiting generation: {model.cancelled_while_waiting_for_generation?'Yes':'No'}</p>
 <p>Server compute stopped: <strong className="inline-label">Not independently verified</strong>. Ollama is an external local process; its resources are not governed by the worker Job Object.</p>
 <p>Evidence: {model.evidence_verified?'Verified readback':'Not verified'}</p>
 {model.evidence_sha256&&<p className="mono">SHA-256: {model.evidence_sha256}</p>}
 <p className="small">Model output is inert text only, never an execution request. No prompts or paths are accepted from the UI. Passing the four questions is a smoke test, not a coding-quality certification.</p>
 </>}
 </section>
 <RepositoryPanel view={repository} error={repositoryError}/>
 <RepositoryLivePanel view={live} error={liveError} consent={liveConsent} setConsent={setLiveConsent} start={startRepository} busy={busy} stopping={stopping} connected={connected}/>
 <RealSourcePanel view={realSource} error={realSourceError}/>
 <PatchPanel view={patch} error={patchError} consent={patchConsent} setConsent={setPatchConsent} act={runPatch} busy={busy} stopping={stopping} connected={connected}/>
 <section id="tasks"><div className="sectionhead"><div><h2>Synthetic file count request registry</h2><p>Register a fixed-fixture task request. These requests remain blocked. Showing up to 100 newest requests, ordered by creation time and ID.</p></div><button disabled={!connected||busy||stopping} onClick={submit}>{busy?'Working…':'Create request'}</button></div>{error&&<p role="alert" className="error">{error}</p>}<table><thead><tr><th>Task ID</th><th>State</th><th>Reason</th></tr></thead><tbody>{tasks.map(t=><tr key={t.id}><td>{t.id}</td><td>{t.state}</td><td>{t.blocker}</td></tr>)}</tbody></table>{tasks.length===0&&<p className="empty">No requests loaded.</p>}<button className="secondary" disabled={busy||stopping} onClick={()=>void refreshNow()}>Refresh</button></section>
 <section><h2>Synthetic integration history</h2><p>Read-only evidence from the separate owner-run test database. These are not normal queued requests.</p>{labError&&<p className="error" role="alert">{labError}</p>}<table><thead><tr><th>Test task ID</th><th>State</th><th>File count</th><th>Evidence</th></tr></thead><tbody>{lab.map(r=><tr key={r.id}><td>{r.id}</td><td>{r.state}</td><td>{r.file_count??'—'}</td><td>{r.evidence_verified?'Verified readback':'Not verified'}</td></tr>)}</tbody></table>{lab.length===0&&!labError&&<p className="empty">No integration results yet.</p>}</section></div></main></div>
}
export default App;
