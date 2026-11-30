import React,{useEffect,useRef,useState} from 'react';
import {createRoot} from 'react-dom/client';
import {invoke} from '@tauri-apps/api/core';
import {runStatusPoll} from './status-poll';
import './style.css';
type Supervisor={stop_latched:boolean,stop_generation:number,dispatch_allowed:boolean,active_leases:number,unresolved_operations:number,controller_pid:number};
type Snapshot={supervisor:Supervisor,dashboard_available:boolean,dashboard:null,model:null,repository:null,live:null,real_source:null,patch:null};
type Task={id:string,state:string,blocker:string|null,version:number};
function App(){
 const [status,setStatus]=useState<Supervisor|null>(null),[tasks,setTasks]=useState<Task[]>([]),[message,setMessage]=useState('Connecting to the local preview controller…'),[error,setError]=useState(''),[busy,setBusy]=useState(false),[stopping,setStopping]=useState(false),[last,setLast]=useState<number|null>(null);
 const pending=useRef(false),stopPending=useRef(false),refreshing=useRef(false),revision=useRef(0),key=useRef<string|null>(null);
 function safe(s:Supervisor){return s.stop_latched&&!s.dispatch_allowed&&s.active_leases===0&&s.unresolved_operations===0;}
 async function refresh(){
  await runStatusPoll({pending,stopPending,refreshing,revision},async()=>{
   const v=await invoke<Snapshot>('dashboard_snapshot');
   if(!v.dashboard_available||[v.dashboard,v.model,v.repository,v.live,v.real_source,v.patch].some(x=>x!==null)||!safe(v.supervisor))throw Error('Unexpected preview state');
   const rows=await invoke<Task[]>('task_list');if(rows.some(x=>x.state!=='BLOCKED'||x.version!==2))throw Error('Unexpected registry state');
   return {status:v.supervisor,rows};
  },v=>{setStatus(v.status);setTasks(v.rows);setLast(Date.now());setError('');},()=>{setStatus(null);setTasks([]);setError('Controller status unavailable or rejected. No request is authorized.');});
 }
 useEffect(()=>{void refresh();const timer=window.setInterval(()=>void refresh(),1000);return()=>{window.clearInterval(timer);++revision.current}},[]);
 async function submit(){
  if(!status||!safe(status)||pending.current||stopPending.current)return;
  pending.current=true;setBusy(true);const rev=++revision.current;
  try{key.current??=crypto.randomUUID();const id=await invoke<string>('task_submit',{request:{api_version:1,idempotency_key:key.current}});key.current=null;if(rev===revision.current)setMessage('Blocked sample request recorded: '+id);}
  catch{if(rev===revision.current){setStatus(null);setError('Request rejected or outcome uncertain. Next explicit request uses the same key.');}}
  finally{pending.current=false;setBusy(false);void refresh();}
 }
 async function stop(){
  if(stopPending.current)return;
  stopPending.current=true;setStopping(true);++revision.current;setStatus(null);setMessage('Requesting persisted stop latch…');
  try{const s=await invoke<Supervisor>('supervisor_stop');if(!safe(s))throw Error('Unexpected stop state');setStatus(s);setLast(Date.now());setError('');setMessage('Controller acknowledged the stop latch. No execution is enabled.');}
  catch{setError('Stop acknowledgement unavailable. Do not assume an outcome.');setMessage('Stop not confirmed.');}
  finally{stopPending.current=false;setStopping(false);void refresh();}
 }
 return <div className="layout"><aside><div className="brand">DAKZO<span>LOCKED RELEASE PREVIEW</span></div><div className="nav">Overview</div><footer>0.1.0 · Owner preview</footer></aside><main><div className="safety-bar" aria-label="Stop controls"><div className="safety-info"><b>Safety latch</b><p role="status">{status?'SET · Generation '+status.stop_generation:'Unconfirmed'}</p></div><button type="button" className="stop-button" onClick={stop} disabled={stopping}>{stopping?'Stopping…':'Emergency stop'}</button></div><div className="main-scroll"><header><div><p className="eyebrow">LOCAL OWNER PREVIEW</p><h1>Command Center</h1></div><span className="pill">Execution locked</span></header><p className="notice">This is a limited packaging preview, not an autonomous coding assistant. Model inference, shell commands, repository edits, Git remotes, and experimental labs are disabled. No project access or general execution is authorized.</p><div className="metrics"><article><small>Controller</small><strong>{status?'Connected':'Unavailable'}</strong><small>Last status: {last===null?'Not observed':new Date(last).toLocaleTimeString()}</small></article><article><small>Active leases</small><strong>{status?.active_leases??'—'}</strong></article><article><small>Unresolved operations</small><strong>{status?.unresolved_operations??'—'}</strong></article></div><p role="status">{message}</p>{error&&<p role="alert" className="error">{error}</p>}<section><div className="sectionhead"><div><h2>Blocked request registry</h2><p>Up to 100 newest synthetic requests. No worker is started.</p></div><button onClick={submit} disabled={!status||busy||stopping}>{busy?'Recording…':'Create blocked sample request'}</button></div><div className="repository-table"><table><thead><tr><th scope="col">Task ID</th><th scope="col">State</th><th scope="col">Reason</th></tr></thead><tbody>{tasks.map(t=><tr key={t.id}><td className="mono">{t.id}</td><td>{t.state}</td><td>{t.blocker}</td></tr>)}</tbody></table></div>{tasks.length===0&&<p>No recent sample requests loaded.</p>}<button className="secondary" onClick={refresh} disabled={busy||stopping}>Refresh</button></section><section><h2>Qualification scope</h2><p>Only fixed status, blocked request registration and the durable stop latch are available. Historical lab evidence stays in the separate development data directory. The preview is unsigned; current dependency advisory, same-user authentication and production containment remain unqualified.</p><p>Stop acknowledgement is not a process-tree termination guarantee. No active execution is supported here.</p></section></div></main></div>;
}
createRoot(document.getElementById('root')!).render(<App/>);
