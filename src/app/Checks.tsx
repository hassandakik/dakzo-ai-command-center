import React,{useLayoutEffect,useRef,useState} from 'react';
import {confirmPracticeFix} from './check-settings';
import {date,label,t} from './i18n';
import {useChat,work,type Tool} from './ProjectTools';
import {Button,Failed,Icon,Switch,useAct,useApp,useLoad} from './ui';

type Run={number:number;branch:string;commit:string;status:'passed'|'failed';jobs:{name:string;status:string;log:string[]}[];why:{kind:string;job:string;name?:string;path?:string;evidence:string[]}|null;ms:number};
type State={git:boolean;branch:string;head:string;protected:boolean;watch:boolean;runs:Run[];fix:{id:string;files:string[]}|null};
const FIXABLE=['bad_json','missing_file'];

export function Checks({p}:Tool){return <ScopedChecks key={p.id} p={p}/>;}
function ScopedChecks({p}:Tool){
 const {version,status,confirm,toast}=useApp(),act=useAct(),chat=useChat(p),state=useLoad(()=>work<State>({do:'ci',project_id:p.id}),[p.id,version]),s=state.data;
 const [busy,setBusy]=useState(false),scopeRef=useRef<{busy:boolean}|null>(null);
 useLayoutEffect(()=>{const scope={busy:false};scopeRef.current=scope;return()=>{scopeRef.current=null}},[p.id]);
 if(!s)return state.error?<Failed text={state.error} retry={state.reload}/>:<p className="dz-muted">{t('Loading…')}</p>;
 if(!s.git)return <p className="dz-muted">{t('This folder is not a Git repository')}</p>;
 const run=async(request:Record<string,unknown>,done?:string,approve?:(live:()=>boolean)=>Promise<boolean>)=>{
  const scope=scopeRef.current;if(!scope||scope.busy)return;
  const live=()=>scopeRef.current===scope;
  scope.busy=true;setBusy(true);
  try{
   const r=await act(async()=>{if(approve&&!await approve(live))return false;if(!live())return false;await work<unknown>({project_id:p.id,...request});return true});
   if(live()){state.reload();if(r&&done)toast(done,'success')}
  }finally{scope.busy=false;if(live())setBusy(false)}
 };
 const last=s.runs[0],current=last?.commit===s.head&&last?.branch===s.branch;
 return <><p className="dz-muted">{t('A practice service checks every commit: data files, packages and imports. It is simulated on this computer and does not run your own tests.')}</p>
  <Switch label={t('Check every new commit by itself')} on={s.watch} change={on=>void run({do:'watch_ci',on})}/>
  <div className="dz-row"><Button disabled={busy||!s.branch||!!status.blocked} onClick={()=>void run({do:'run_ci'})}>{busy?t('Working…'):t('Check {name} now',{name:s.branch||t('Detached')})}</Button></div>
  {s.fix&&<div className="dz-approval is-pending dz-ci-fix"><h3>{t('The fix is in the files')}</h3><p>{t('Commit it on {name} and run the checks again. Only these files are committed:',{name:s.branch})} <bdi dir="ltr">{s.fix.files.join(', ')}</bdi></p>
   {s.protected?<p className="dz-muted">{t('This branch is protected. Switch to a working branch first.')}</p>:<Button kind="primary" disabled={busy||state.loading||!!state.error||!!status.blocked} onClick={()=>void run({do:'rerun_ci',id:s.fix!.id,branch:s.branch},undefined,live=>confirmPracticeFix(s,()=>confirm({title:t('Commit the fix on {name}?',{name:s.branch}),body:<><p><bdi dir="ltr">{s.head}</bdi></p><p>{s.fix!.files.join(', ')}</p></>,action:t('Commit and check again')}),()=>work<State>({do:'ci',project_id:p.id}),live))}>{t('Commit and check again')}</Button>}</div>}
  <div className="dz-list">{s.runs.map((r,i)=><details className="dz-change" key={r.number} open={i===0}><summary><Icon name={r.status==='passed'?'check':'alert'}/> <strong>#{r.number} <bdi dir="ltr">{r.branch}</bdi></strong> <small>{label(`ci_${r.status}`)} · <bdi dir="ltr">{r.commit.slice(0,10)}</bdi> · {date(r.ms)}</small></summary>
    {r.why&&<p className="dz-warned"><strong>{label(`ci_why_${r.why.kind}`)}</strong> <bdi dir="ltr">{r.why.path||r.why.name}</bdi></p>}
    {r.jobs.map(j=><details key={j.name} open={j.status==='failed'}><summary>{j.name} · {label(`ci_${j.status}`)}</summary><pre className="dz-letter" dir="ltr">{j.log.join('\n')}</pre></details>)}
    {i===0&&r.why&&current&&!s.fix&&<div className="dz-row">{FIXABLE.includes(r.why.kind)&&!s.protected&&<Button disabled={busy} onClick={()=>void run({do:'fix_ci',number:r.number},t('The change waits for your approval above.'))}>{t('Prepare the fix')}</Button>}<Button disabled={busy} onClick={()=>chat(`${t('Find the cause of these failed checks and propose a fix:')}\n${r.why!.evidence.join('\n')}`)}>{t('Work on it in a chat')}</Button></div>}
    {i===0&&r.why&&s.protected&&<p className="dz-muted">{t('This branch is protected. Switch to a working branch first.')}</p>}
    {i===0&&!current&&<p className="dz-muted">{t('There are newer commits than this result.')}</p>}</details>)}</div>
  {!s.runs.length&&<p className="dz-muted">{t('No checks have run yet.')}</p>}
 </>;
}
