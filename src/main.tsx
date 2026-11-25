import React,{useEffect,useState,useRef} from 'react';
import {createRoot} from 'react-dom/client';
import {invoke} from '@tauri-apps/api/core';
import './style.css';
type Task={id:string,state:string,blocker:string|null,version:number};
type Supervisor={stop_latched:boolean,stop_generation:number,dispatch_allowed:boolean,active_leases:number,unresolved_operations:number,controller_pid:number};
type LabResult={id:string,state:string,file_count:number|null,evidence_verified:boolean};
function App(){
 const [tasks,setTasks]=useState<Task[]>([]),[error,setError]=useState(''),[busy,setBusy]=useState(false),[status,setStatus]=useState<Supervisor|null>(null);
 const [lab,setLab]=useState<LabResult[]>([]),[labError,setLabError]=useState('');
 const key=useRef(crypto.randomUUID()), pending=useRef(false);
 async function refresh(){try{const s=await invoke<Supervisor>('supervisor_status');const rows=await invoke<Task[]>('task_list');setStatus(s);setTasks(rows);setError('')}catch{setStatus(null);setError('Controller unavailable. No task execution is permitted.')} try{setLab(await invoke<LabResult[]>('integration_history'));setLabError('')}catch{setLab([]);setLabError('Integration history unavailable or rejected.')}}
 useEffect(()=>{void refresh()},[]);
 async function submit(){if(pending.current)return;pending.current=true;setBusy(true);try{await invoke('task_submit',{request:{api_version:1,idempotency_key:key.current}});key.current=crypto.randomUUID();await refresh()}catch{setError('Request rejected or outcome uncertain. Retry uses the same request key.')}finally{pending.current=false;setBusy(false)}}
 async function stop(){if(pending.current)return;pending.current=true;setBusy(true);try{setStatus(await invoke<Supervisor>('supervisor_stop'));setError('')}catch{setStatus(null);setError('Stop confirmation unavailable. Dispatch remains prohibited in this preview.')}finally{pending.current=false;setBusy(false)}}
 return <div className="layout"><aside><div className="brand">DAKZO<span>AI COMMAND CENTER</span></div><div className="nav">Overview</div><div className="nav muted">Synthetic tasks</div><footer>v0.1 · dispatch prerequisites</footer></aside><main>
 <header><div><p className="eyebrow">DISPATCH PREREQUISITES</p><h1>Command Center</h1></div><span className="pill">Execution disabled</span></header>
 <div className="notice">Review and containment gates remain open. Normal dispatch locked. Explicit synthetic integration tests run separately; no AI calls, GitHub access or real files.</div>
 <div className="metrics"><article><small>Controller</small><strong>{status?'Connected':'Unavailable'}</strong><small>{status?'PID '+status.controller_pid:''}</small></article><article><small>Recent persisted requests</small><strong>{tasks.length}</strong></article><article><small>Dispatch</small><strong>Locked</strong></article></div>
 <section><div className="sectionhead"><div><h2>Supervisor</h2><p>Stop latch: {status?(status.stop_latched?'SET':'UNEXPECTED — dispatch prohibited'):'Unconfirmed'} · Generation: {status?.stop_generation??'—'}</p><p>Active leases: {status?.active_leases??'—'} · Unresolved operations: {status?.unresolved_operations??'—'}</p></div><button disabled={!status||busy} onClick={stop}>Emergency stop</button></div><p>Stop records a durable safety event, invalidates leases and quarantines interrupted database work. This does not confirm process termination. Resume is not available.</p></section>
 <section><div className="sectionhead"><div><h2>Synthetic file count</h2><p>Register a fixed-fixture task request. Execution is not enabled.</p></div><button disabled={!status||busy} onClick={submit}>{busy?'Working…':'Create request'}</button></div>{error&&<p role="alert" className="error">{error}</p>}<table><thead><tr><th>Task ID</th><th>State</th><th>Reason</th></tr></thead><tbody>{tasks.map(t=><tr key={t.id}><td>{t.id}</td><td>{t.state}</td><td>{t.blocker}</td></tr>)}</tbody></table>{tasks.length===0&&<p className="empty">No requests loaded.</p>}<button className="secondary" disabled={busy} onClick={refresh}>Refresh</button></section>
 <section><h2>Synthetic integration history</h2><p>Read-only evidence from the separate owner-run test database. These are not normal queued requests.</p>{labError&&<p className="error" role="alert">{labError}</p>}<table><thead><tr><th>Test task ID</th><th>State</th><th>File count</th><th>Evidence</th></tr></thead><tbody>{lab.map(r=><tr key={r.id}><td>{r.id}</td><td>{r.state}</td><td>{r.file_count??'—'}</td><td>{r.evidence_verified?'Verified readback':'Not verified'}</td></tr>)}</tbody></table>{lab.length===0&&!labError&&<p className="empty">No integration results yet.</p>}</section></main></div>
}
createRoot(document.getElementById('root')!).render(<App/>);
