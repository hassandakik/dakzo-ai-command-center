import React,{useEffect,useState,useRef} from 'react';
import {createRoot} from 'react-dom/client';
import {invoke} from '@tauri-apps/api/core';
import './style.css';
import {runStatusPoll} from './status-poll';
type Task={id:string,state:string,blocker:string|null,version:number};
type Supervisor={stop_latched:boolean,stop_generation:number,dispatch_allowed:boolean,active_leases:number,unresolved_operations:number,controller_pid:number};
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
   {view.can_start&&<div className="consent"><label><input type="checkbox" checked={consent} onChange={e=>setConsent(e.target.checked)}/> I authorize one fixed analysis of this verified synthetic snapshot only.</label><button disabled={!consent||busy||stopping||!connected} onClick={start}>Start repository analysis</button></div>}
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

type DashboardSnapshot={supervisor:Supervisor,dashboard_available:boolean,dashboard:Dashboard|null,model:ModelView|null,repository:RepositoryView|null,live:RepositoryLiveView|null,real_source:RealSourceView|null,patch:PatchView|null};
function App(){
 const [tasks,setTasks]=useState<Task[]>([]),[error,setError]=useState(''),[busy,setBusy]=useState(false),[status,setStatus]=useState<Supervisor|null>(null);
 const [lab,setLab]=useState<LabResult[]>([]),[labError,setLabError]=useState('');
 const [dash,setDash]=useState<Dashboard|null>(null),[dashError,setDashError]=useState(''),[consent,setConsent]=useState(false),[stopping,setStopping]=useState(false),[stopNotice,setStopNotice]=useState(''),[stopFailed,setStopFailed]=useState(false);
 const [model,setModel]=useState<ModelView|null>(null),[modelError,setModelError]=useState(''),[modelConsent,setModelConsent]=useState(false);
 const [repository,setRepository]=useState<RepositoryView|null>(null),[repositoryError,setRepositoryError]=useState('');
 const [live,setLive]=useState<RepositoryLiveView|null>(null),[liveError,setLiveError]=useState(''),[liveConsent,setLiveConsent]=useState(false);
 const [realSource,setRealSource]=useState<RealSourceView|null>(null),[realSourceError,setRealSourceError]=useState('');
 const [patch,setPatch]=useState<PatchView|null>(null),[patchError,setPatchError]=useState(''),[patchConsent,setPatchConsent]=useState<PatchAction|null>(null);
 const key=useRef(crypto.randomUUID()),pending=useRef(false),stopPending=useRef(false),refreshing=useRef(false),revision=useRef(0),registryRefreshing=useRef(false);
 const [lastStatusAt,setLastStatusAt]=useState<number|null>(null),[statusError,setStatusError]=useState('');
 async function refreshDashboard(){
  await runStatusPoll({pending,stopPending,refreshing,revision},()=>invoke<DashboardSnapshot>('dashboard_snapshot'),v=>{
   setStatus(v.supervisor);setLastStatusAt(Date.now());setStatusError('');
   setDash(v.dashboard_available?v.dashboard:null);setDashError(v.dashboard_available?'':'Dashboard lab status unavailable; no confirmed worker state.');
   setModel(v.model);setModelError('');
   setRepository(v.repository);setRepositoryError('');
   setLive(v.live);setLiveError('');
   setRealSource(v.real_source);setRealSourceError('');
   setPatch(v.patch);setPatchError('');
   if(!v.dashboard_available||!v.dashboard?.can_start)setConsent(false);
   if(!v.model?.can_start)setModelConsent(false);
   if(!v.live?.can_start)setLiveConsent(false);
   if(!v.patch||(!v.patch.can_apply&&!v.patch.can_validate&&!v.patch.can_rollback))setPatchConsent(null);
  },()=>{
   setStatus(null);setStatusError('Controller status unavailable. Previous observations are not current; no task execution is permitted.');
   setDash(null);setModel(null);setRepository(null);setLive(null);setRealSource(null);setPatch(null);
   setConsent(false);setModelConsent(false);setLiveConsent(false);setPatchConsent(null);
   setDashError('');setModelError('');setRepositoryError('');setLiveError('');setRealSourceError('');setPatchError('');
  });
 }
 async function refresh(){
  if(registryRefreshing.current||stopPending.current)return;
  registryRefreshing.current=true;const rev=revision.current;
  const current=()=>rev===revision.current&&!stopPending.current;
  try{
   await refreshDashboard();
   if(!current())return;
   try{const rows=await invoke<Task[]>('task_list');if(current()){setTasks(rows);setError('')}}
   catch{if(current()){setTasks([]);setError('Request registry unavailable or rejected.')}}
   if(!current())return;
   try{const rows=await invoke<LabResult[]>('integration_history');if(current()){setLab(rows);setLabError('')}}
   catch{if(current()){setLab([]);setLabError('Integration history unavailable or rejected.')}}
  }finally{registryRefreshing.current=false}
 }
 useEffect(()=>{void refresh();const timer=window.setInterval(()=>void refreshDashboard(),350);return()=>window.clearInterval(timer)},[]);
 async function submit(){
  if(pending.current||stopPending.current)return;
  pending.current=true;setBusy(true);++revision.current;
  try{await invoke('task_submit',{request:{api_version:1,idempotency_key:key.current}});key.current=crypto.randomUUID();await refresh()}
  catch{setError('Request rejected or outcome uncertain. Retry uses the same request key.')}
  finally{pending.current=false;setBusy(false)}
 }
 async function start(){
  if(!dash?.can_start||!consent||!status||pending.current||stopPending.current)return;
  pending.current=true;setBusy(true);setConsent(false);setStopNotice('');setStopFailed(false);const rev=++revision.current;
  try{const d=await invoke<Dashboard>('dashboard_start',{request:{api_version:1,run_id:dash.run_id,generation:dash.stop_generation}});if(rev===revision.current){setDash(d);setDashError('')}}
  catch{if(rev===revision.current){setDashError('Start rejected or uncertain. This authorization cannot be retried.');setDash(old=>old?{...old,can_start:false}:old)}}
  finally{pending.current=false;setBusy(false);void refreshDashboard()}
 }
 async function startModel(){
  if(!model?.can_start||!modelConsent||!status||pending.current||stopPending.current)return;
  pending.current=true;setBusy(true);setModelConsent(false);setStopNotice('');setStopFailed(false);const rev=++revision.current;
  try{const v=await invoke<ModelView>('model_start',{request:{api_version:1,run_id:model.run_id,generation:status.stop_generation}});if(rev===revision.current){setModel(v);setModelError('')}}
  catch{if(rev===revision.current){setModelError('Inference start rejected or uncertain. Do not retry this run.');setModel(old=>old?{...old,can_start:false}:old)}}
  finally{pending.current=false;setBusy(false);void refreshDashboard()}
 }
 async function startRepository(){
  if(!live?.can_start||!liveConsent||!status||pending.current||stopPending.current)return;
  pending.current=true;setBusy(true);setLiveConsent(false);setStopNotice('');setStopFailed(false);const rev=++revision.current;
  try{const v=await invoke<RepositoryLiveView>('repository_live_start',{request:{api_version:1,run_id:live.run_id,generation:status.stop_generation}});if(rev===revision.current){setLive(v);setLiveError('')}}
  catch{if(rev===revision.current){setLiveError('Repository start rejected or uncertain. Do not retry this authorization.');setLive(old=>old?{...old,can_start:false}:old)}}
  finally{pending.current=false;setBusy(false);void refreshDashboard()}
 }
 async function runPatch(action:PatchAction){
  if(!patch?.summary||!status||patchConsent!==action||pending.current||stopPending.current||
     !(action==='apply'?patch.can_apply:action==='validate'?patch.can_validate:patch.can_rollback))return;
  pending.current=true;setBusy(true);setPatchConsent(null);setStopNotice('');setStopFailed(false);const rev=++revision.current;
  try{const v=await invoke<PatchView>('patch_action',{request:{api_version:1,run_id:patch.run_id,approval_sha256:patch.summary.approval_sha256,generation:status.stop_generation,action}});
    if(rev===revision.current){setPatch(v);setPatchError('')}}
  catch{if(rev===revision.current){setPatchError('Patch action rejected or uncertain. Review retained state; do not retry an incomplete operation.');setPatch(old=>old?{...old,can_apply:false,can_validate:false,can_rollback:false}:old)}}
  finally{pending.current=false;setBusy(false);void refreshDashboard()}
 }
 async function stop(){
  if(stopPending.current)return;
  stopPending.current=true;setStopping(true);setConsent(false);setModelConsent(false);setLiveConsent(false);setPatchConsent(null);setStopFailed(false);setStopNotice('Stop request in progress…');++revision.current;
  setDash(old=>old?{...old,can_start:false}:old);setModel(old=>old?{...old,can_start:false}:old);setLive(old=>old?{...old,can_start:false}:old);setPatch(old=>old?{...old,can_apply:false,can_validate:false,can_rollback:false}:old);
  try{setStatus(await invoke<Supervisor>('supervisor_stop'));setLastStatusAt(Date.now());setStatusError('');setError('');setStopNotice('Controller acknowledged stop. Check worker termination or local inference cancellation evidence below.')}
  catch{setStatus(null);setStatusError('Controller stop acknowledgement unavailable.');setStopFailed(true);setStopNotice('Stop confirmation unavailable. Do not assume the worker exited. General dispatch remains prohibited.')}
  finally{stopPending.current=false;setStopping(false);void refreshDashboard()}
 }
 return <div className="layout"><aside><div className="brand">DAKZO<span>AI COMMAND CENTER</span></div><div className="nav">Overview</div><div className="nav muted">Synthetic tasks</div><footer>v0.1 · dispatch prerequisites</footer></aside><main>
 <div className="safety-bar" aria-label="Emergency stop controls">
  <div className="safety-info"><div className="safety-heading">Safety controls <span className="safety-label" aria-live="polite">{dash?.stop_confirmed?'UI STOP CONFIRMED':dash?.worker_state==='LIVE_OBSERVED'?'LIVE OBSERVED':dash?.worker_state==='STARTING'?'STARTING':dash?.termination_confirmed?'EXIT CONFIRMED':live?.status==='CANCELLING'?'REPOSITORY CANCELLING':live?.status==='RUNNING'?live.phase.replaceAll('_',' '):live?.status==='CANCELLED'?'REPOSITORY CLIENT REQUEST ENDED':model?.status==='CANCELLING'?'INFERENCE CANCELLING':model?.status==='RUNNING'?(model.phase==='INFERENCE_REQUEST_SENT'?'INFERENCE REQUEST SENT':'INFERENCE RUNNING'):model?.status==='CANCELLED'?'CLIENT REQUEST ENDED':'General dispatch locked'}</span></div>
   <div className={stopFailed?'safety-message error':'safety-message'} role={stopFailed?'alert':'status'}>{stopNotice||(dash?.mode==='hold'&&!dash.review_only?'When LIVE OBSERVED appears, click Emergency stop here.':'Available while viewing any dashboard section.')}</div>
  </div>
  <button type="button" className="stop-button" disabled={stopping} onClick={stop}>{stopping?'Stopping…':'Emergency stop'}</button>
 </div>
 <div className="main-scroll"><header><div><p className="eyebrow">DISPATCH PREREQUISITES</p><h1>Command Center</h1></div><span className="pill">General execution locked</span></header>
 <div className="notice">Normal dispatch remains locked. Only an explicitly owner-prepared debug dashboard lab can launch one fixed synthetic worker. An independently owner-prepared Phase 7 session permits only fixed synthetic local inference. An independent Phase 8D2 session permits fixed verified repository analysis only. An independent Phase 8E3 session permits historical review of approved retained committed-source evidence. Phase 9D permits a separately owner-armed single approved disposable edit and fixed validation. No arbitrary commands, GitHub access, live project reads or live project editing.</div>
 <div className="metrics"><article><small>Controller</small><strong>{status?'Connected':'Unavailable'}</strong><small>{status?'PID '+status.controller_pid:''}</small></article><article><small>Recent persisted requests (up to 100)</small><strong>{tasks.length}</strong></article><article><small>General dispatch</small><strong>Locked</strong></article></div>
 <section><div className="sectionhead"><div><h2>Supervisor</h2>{statusError&&<p className="error" role="alert">{statusError}</p>}<p className="small">Last successful status observation: {lastStatusAt===null?'Not yet available':new Date(lastStatusAt).toLocaleTimeString()} · observation only, not a liveness guarantee.</p><p>Main stop latch: {status?(status.stop_latched?'SET':'UNEXPECTED — dispatch prohibited'):'Unconfirmed'} · Generation: {status?.stop_generation??'—'}</p><p>Active leases: {status?.active_leases??'—'} · Unresolved operations: {status?.unresolved_operations??'—'}</p></div></div><p>Use the persistent Emergency stop control at the top of the window. Stop attempts native lab termination, cancels local inference transport, latches the supervisor and quarantines unresolved work. A durable latch alone is not confirmation of worker exit. Resume is not available.</p></section>
 <section className="dashboard-lab"><div className="sectionhead"><div><h2>Dashboard execution lab · 6E</h2><p>{dash?dash.review_only?'Recovery / evidence review only':'One-shot owner-prepared synthetic execution':'Not enabled in this session. Normal execution remains locked.'}</p></div><span className="pill">{dash?.review_only?'Review only':dash?.can_start?'Awaiting consent':dash?'Authorization closed':'Locked'}</span></div>
 {dashError&&<p className="error" role="alert">{dashError}</p>}
 {dash&&<><p className="mono">Run: {dash.run_id}</p><p>Fixed action: {dash.mode==='count'?'Read-only synthetic file count (3 files)':'Bounded synthetic hold for emergency stop'}</p>
 <div className="metrics"><article><small>Worker observation</small><strong>{dash.worker_state.replaceAll('_',' ')}</strong><small>Host PID: {dash.host_pid??'—'} · Worker PID: {dash.worker_pid??'—'}</small></article><article><small>Task / operation</small><strong>{dash.task_state}</strong><small>{dash.operation_state??'No operation'}</small></article><article><small>Lab stop latch</small><strong>{dash.stop_latched?'SET':'CLEARED FOR ONE RUN'}</strong><small>Generation: {dash.stop_generation}</small></article></div>
 <p>Lab active leases: {dash.active_leases} · Unresolved operations: {dash.unresolved_operations}</p>
 <p>Termination: {dash.termination_confirmed?'Confirmed by native exit and empty job evidence':'Not confirmed'} {dash.termination_reason?' ('+dash.termination_reason+')':''} · UI stop: {dash.stop_confirmed?'Confirmed within target':'Not confirmed'} {dash.stop_latency_ms!==null?' · '+dash.stop_latency_ms+' ms':''}</p>
 <p>Verified file count: {dash.file_count??'—'} · Evidence: {dash.evidence_verified?'Verified readback':'Not verified'}</p>
 {dash.evidence_sha256&&<p className="mono">SHA-256: {dash.evidence_sha256}</p>}
 {dash.error&&<p role="alert" className="error">{dash.error}</p>}
 {dash.can_start&&<div className="consent"><label><input type="checkbox" checked={consent} onChange={e=>setConsent(e.target.checked)}/> I authorize this one fixed synthetic action only.</label><button disabled={!consent||busy||stopping||!status} onClick={start}>Start synthetic worker</button></div>}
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
 {model.can_start&&<div className="consent"><label><input type="checkbox" checked={modelConsent} onChange={e=>setModelConsent(e.target.checked)}/> I authorize only this fixed local synthetic inference.</label><button disabled={!modelConsent||busy||stopping||!status} onClick={startModel}>Start local AI evaluation</button></div>}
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
 <RepositoryLivePanel view={live} error={liveError} consent={liveConsent} setConsent={setLiveConsent} start={startRepository} busy={busy} stopping={stopping} connected={!!status}/>
 <RealSourcePanel view={realSource} error={realSourceError}/>
 <PatchPanel view={patch} error={patchError} consent={patchConsent} setConsent={setPatchConsent} act={runPatch} busy={busy} stopping={stopping} connected={!!status}/>
 <section><div className="sectionhead"><div><h2>Synthetic file count request registry</h2><p>Register a fixed-fixture task request. These requests remain blocked. Showing up to 100 newest requests, ordered by creation time and ID.</p></div><button disabled={!status||busy||stopping} onClick={submit}>{busy?'Working…':'Create request'}</button></div>{error&&<p role="alert" className="error">{error}</p>}<table><thead><tr><th>Task ID</th><th>State</th><th>Reason</th></tr></thead><tbody>{tasks.map(t=><tr key={t.id}><td>{t.id}</td><td>{t.state}</td><td>{t.blocker}</td></tr>)}</tbody></table>{tasks.length===0&&<p className="empty">No requests loaded.</p>}<button className="secondary" disabled={busy||stopping} onClick={refresh}>Refresh</button></section>
 <section><h2>Synthetic integration history</h2><p>Read-only evidence from the separate owner-run test database. These are not normal queued requests.</p>{labError&&<p className="error" role="alert">{labError}</p>}<table><thead><tr><th>Test task ID</th><th>State</th><th>File count</th><th>Evidence</th></tr></thead><tbody>{lab.map(r=><tr key={r.id}><td>{r.id}</td><td>{r.state}</td><td>{r.file_count??'—'}</td><td>{r.evidence_verified?'Verified readback':'Not verified'}</td></tr>)}</tbody></table>{lab.length===0&&!labError&&<p className="empty">No integration results yet.</p>}</section></div></main></div>
}
createRoot(document.getElementById('root')!).render(<App/>);
