import React,{useEffect,useState,useRef} from 'react';
import {createRoot} from 'react-dom/client';
import {invoke} from '@tauri-apps/api/core';
import './style.css';
type Task={id:string,state:string,blocker:string|null,version:number};
type Supervisor={stop_latched:boolean,stop_generation:number,dispatch_allowed:boolean,active_leases:number,unresolved_operations:number,controller_pid:number};
type LabResult={id:string,state:string,file_count:number|null,evidence_verified:boolean};
type Dashboard={run_id:string,mode:'count'|'hold',review_only:boolean,can_start:boolean,task_id:string|null,task_state:string,operation_state:string|null,worker_state:string,host_pid:number|null,worker_pid:number|null,stop_latched:boolean,stop_generation:number,active_leases:number,unresolved_operations:number,termination_confirmed:boolean,stop_confirmed:boolean,stop_latency_ms:number|null,termination_reason:string|null,file_count:number|null,evidence_sha256:string|null,evidence_verified:boolean,error:string|null};
function App(){
 const [tasks,setTasks]=useState<Task[]>([]),[error,setError]=useState(''),[busy,setBusy]=useState(false),[status,setStatus]=useState<Supervisor|null>(null);
 const [lab,setLab]=useState<LabResult[]>([]),[labError,setLabError]=useState('');
 const [dash,setDash]=useState<Dashboard|null>(null),[dashError,setDashError]=useState(''),[consent,setConsent]=useState(false),[stopping,setStopping]=useState(false),[stopNotice,setStopNotice]=useState(''),[stopFailed,setStopFailed]=useState(false);
 const key=useRef(crypto.randomUUID()),pending=useRef(false),stopPending=useRef(false),refreshing=useRef(false),revision=useRef(0);
 async function refreshDashboard(){
  if(refreshing.current||stopPending.current||pending.current)return;
  refreshing.current=true;const rev=revision.current;
  try{const d=await invoke<Dashboard|null>('dashboard_status');if(rev===revision.current){setDash(d);setDashError('')}}
  catch{if(rev===revision.current){setDash(null);setDashError('Dashboard lab status unavailable; no confirmed worker state.')}}
  finally{refreshing.current=false}
 }
 async function refresh(){
  try{const s=await invoke<Supervisor>('supervisor_status');const rows=await invoke<Task[]>('task_list');setStatus(s);setTasks(rows);setError('')}
  catch{setStatus(null);setError('Controller unavailable. No task execution is permitted.')}
  try{setLab(await invoke<LabResult[]>('integration_history'));setLabError('')}catch{setLab([]);setLabError('Integration history unavailable or rejected.')}
  await refreshDashboard();
 }
 useEffect(()=>{void refresh();const timer=window.setInterval(()=>void refreshDashboard(),350);return()=>window.clearInterval(timer)},[]);
 async function submit(){
  if(pending.current||stopPending.current)return;
  pending.current=true;setBusy(true);
  try{await invoke('task_submit',{request:{api_version:1,idempotency_key:key.current}});key.current=crypto.randomUUID();await refresh()}
  catch{setError('Request rejected or outcome uncertain. Retry uses the same request key.')}
  finally{pending.current=false;setBusy(false)}
 }
 async function start(){
  if(!dash?.can_start||!consent||pending.current||stopPending.current)return;
  pending.current=true;setBusy(true);setConsent(false);setStopNotice('');setStopFailed(false);const rev=++revision.current;
  try{const d=await invoke<Dashboard>('dashboard_start',{request:{api_version:1,run_id:dash.run_id,generation:dash.stop_generation}});if(rev===revision.current){setDash(d);setDashError('')}}
  catch{if(rev===revision.current){setDashError('Start rejected or uncertain. This authorization cannot be retried.');setDash(old=>old?{...old,can_start:false}:old)}}
  finally{pending.current=false;setBusy(false);void refreshDashboard()}
 }
 async function stop(){
  if(stopPending.current)return;
  stopPending.current=true;setStopping(true);setConsent(false);setStopFailed(false);setStopNotice('Stop request in progress…');++revision.current;
  setDash(old=>old?{...old,can_start:false}:old);
  try{setStatus(await invoke<Supervisor>('supervisor_stop'));setError('');setStopNotice('Controller acknowledged stop. Check the worker termination evidence below.')}
  catch{setStatus(null);setStopFailed(true);setStopNotice('Stop confirmation unavailable. Do not assume the worker exited. General dispatch remains prohibited.')}
  finally{stopPending.current=false;setStopping(false);void refreshDashboard()}
 }
 return <div className="layout"><aside><div className="brand">DAKZO<span>AI COMMAND CENTER</span></div><div className="nav">Overview</div><div className="nav muted">Synthetic tasks</div><footer>v0.1 · dispatch prerequisites</footer></aside><main>
 <div className="safety-bar" aria-label="Emergency stop controls">
  <div className="safety-info"><div className="safety-heading">Safety controls <span className="safety-label" aria-live="polite">{dash?.stop_confirmed?'UI STOP CONFIRMED':dash?.worker_state==='LIVE_OBSERVED'?'LIVE OBSERVED':dash?.worker_state==='STARTING'?'STARTING':dash?.termination_confirmed?'EXIT CONFIRMED':'General dispatch locked'}</span></div>
   <div className={stopFailed?'safety-message error':'safety-message'} role={stopFailed?'alert':'status'}>{stopNotice||(dash?.mode==='hold'&&!dash.review_only?'When LIVE OBSERVED appears, click Emergency stop here.':'Available while viewing any dashboard section.')}</div>
  </div>
  <button type="button" className="stop-button" disabled={stopping} onClick={stop}>{stopping?'Stopping…':'Emergency stop'}</button>
 </div>
 <header><div><p className="eyebrow">DISPATCH PREREQUISITES</p><h1>Command Center</h1></div><span className="pill">General execution locked</span></header>
 <div className="notice">Normal dispatch remains locked. Only an explicitly owner-prepared debug dashboard lab can launch one fixed synthetic worker. No AI calls, arbitrary commands, GitHub access or real files.</div>
 <div className="metrics"><article><small>Controller</small><strong>{status?'Connected':'Unavailable'}</strong><small>{status?'PID '+status.controller_pid:''}</small></article><article><small>Recent persisted requests</small><strong>{tasks.length}</strong></article><article><small>General dispatch</small><strong>Locked</strong></article></div>
 <section><div className="sectionhead"><div><h2>Supervisor</h2><p>Main stop latch: {status?(status.stop_latched?'SET':'UNEXPECTED — dispatch prohibited'):'Unconfirmed'} · Generation: {status?.stop_generation??'—'}</p><p>Active leases: {status?.active_leases??'—'} · Unresolved operations: {status?.unresolved_operations??'—'}</p></div></div><p>Use the persistent Emergency stop control at the top of the window. Stop attempts native lab termination, latches the supervisor and quarantines unresolved work. A durable latch alone is not confirmation of worker exit. Resume is not available.</p></section>
 <section className="dashboard-lab"><div className="sectionhead"><div><h2>Dashboard execution lab · 6E</h2><p>{dash?dash.review_only?'Recovery / evidence review only':'One-shot owner-prepared synthetic execution':'Not enabled in this session. Normal execution remains locked.'}</p></div><span className="pill">{dash?.review_only?'Review only':dash?.can_start?'Awaiting consent':dash?'Authorization closed':'Locked'}</span></div>
 {dashError&&<p className="error" role="alert">{dashError}</p>}
 {dash&&<><p className="mono">Run: {dash.run_id}</p><p>Fixed action: {dash.mode==='count'?'Read-only synthetic file count (3 files)':'Bounded synthetic hold for emergency stop'}</p>
 <div className="metrics"><article><small>Worker observation</small><strong>{dash.worker_state.replaceAll('_',' ')}</strong><small>Host PID: {dash.host_pid??'—'} · Worker PID: {dash.worker_pid??'—'}</small></article><article><small>Task / operation</small><strong>{dash.task_state}</strong><small>{dash.operation_state??'No operation'}</small></article><article><small>Lab stop latch</small><strong>{dash.stop_latched?'SET':'CLEARED FOR ONE RUN'}</strong><small>Generation: {dash.stop_generation}</small></article></div>
 <p>Lab active leases: {dash.active_leases} · Unresolved operations: {dash.unresolved_operations}</p>
 <p>Termination: {dash.termination_confirmed?'Confirmed by native exit and empty job evidence':'Not confirmed'} {dash.termination_reason?' ('+dash.termination_reason+')':''} · UI stop: {dash.stop_confirmed?'Confirmed within target':'Not confirmed'} {dash.stop_latency_ms!==null?' · '+dash.stop_latency_ms+' ms':''}</p>
 <p>Verified file count: {dash.file_count??'—'} · Evidence: {dash.evidence_verified?'Verified readback':'Not verified'}</p>
 {dash.evidence_sha256&&<p className="mono">SHA-256: {dash.evidence_sha256}</p>}
 {dash.error&&<p role="alert" className="error">{dash.error}</p>}
 {dash.can_start&&<div className="consent"><label><input type="checkbox" checked={consent} onChange={e=>setConsent(e.target.checked)}/> I authorize this one fixed synthetic action only.</label><button disabled={!consent||busy||stopping} onClick={start}>Start synthetic worker</button></div>}
 <p className="small">A live marker is a recent observation, not a guarantee of current liveness. The native host independently limits hold to 20 seconds and count to 5 seconds. Stopped or interrupted tasks remain RECOVERING / UNKNOWN; no automatic retry.</p></>}
 </section>
 <section><div className="sectionhead"><div><h2>Synthetic file count request registry</h2><p>Register a fixed-fixture task request. These requests remain blocked.</p></div><button disabled={!status||busy||stopping} onClick={submit}>{busy?'Working…':'Create request'}</button></div>{error&&<p role="alert" className="error">{error}</p>}<table><thead><tr><th>Task ID</th><th>State</th><th>Reason</th></tr></thead><tbody>{tasks.map(t=><tr key={t.id}><td>{t.id}</td><td>{t.state}</td><td>{t.blocker}</td></tr>)}</tbody></table>{tasks.length===0&&<p className="empty">No requests loaded.</p>}<button className="secondary" disabled={busy||stopping} onClick={refresh}>Refresh</button></section>
 <section><h2>Synthetic integration history</h2><p>Read-only evidence from the separate owner-run test database. These are not normal queued requests.</p>{labError&&<p className="error" role="alert">{labError}</p>}<table><thead><tr><th>Test task ID</th><th>State</th><th>File count</th><th>Evidence</th></tr></thead><tbody>{lab.map(r=><tr key={r.id}><td>{r.id}</td><td>{r.state}</td><td>{r.file_count??'—'}</td><td>{r.evidence_verified?'Verified readback':'Not verified'}</td></tr>)}</tbody></table>{lab.length===0&&!labError&&<p className="empty">No integration results yet.</p>}</section></main></div>
}
createRoot(document.getElementById('root')!).render(<App/>);
