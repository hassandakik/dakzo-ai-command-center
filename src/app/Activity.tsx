import React,{useEffect,useState} from 'react';
import {call,type Activity,type Approval,type Json,type Run} from './api';
import {FINISHED,bytes,diffStat,duration,isActive} from './logic';
import {clock,explain,label,t,title} from './i18n';
import {Diff} from './Rich';
import {Button,CopyButton,Icon,useAct,useApp,type IconName} from './ui';

export function useNow(active:boolean){
 const [now,setNow]=useState(Date.now());
 useEffect(()=>{if(!active)return;setNow(Date.now());const timer=setInterval(()=>setNow(Date.now()),500);return()=>clearInterval(timer)},[active]);
 return now;
}
const ICONS:Record<string,IconName>={browser:'globe',queue:'clock',pause:'pause',project:'folder',understand:'spark',git:'git',generate:'spark',route:'brain',memory:'brain',search:'search',read:'file',files:'folder',edit:'edit',artifact:'file',approval:'shield',instruction:'edit',isolate:'terminal',context:'archive',tool:'gear'};
function Step({a,now}:{a:Activity;now:number}){
 const [open,setOpen]=useState(false),act=useAct();
 const pull=a.kind==='git'&&a.status==='done'?/https:\/\/github\.com\/\S+\/pull\/new\/\S+/.exec(a.result)?.[0]:undefined;
 const more=!!(a.detail||a.result||a.error);
 const diff=/^(@@|diff --git)/m.test(a.result);
 return <li className={`dz-step is-${a.status}`}>
  <button type="button" disabled={!more} aria-expanded={more?open:undefined} onClick={()=>setOpen(!open)}>
   <Icon name={ICONS[a.kind]??'gear'} size={15}/>
   <span className="dz-step-title">{title(a.title)}</span>
   <span className="dz-step-state">{label(a.status)}</span>
   <time>{duration((a.ended_ms??now)-a.started_ms)}</time>
   {more&&<Icon name="chevron" size={14}/>}
  </button>
  {pull&&<div className="dz-row dz-step-link"><Button icon="branch" title={pull} onClick={()=>void act(()=>call('open_link',{url:pull}))}>{t('Open a pull request on GitHub')}</Button></div>}
  {a.error&&!open&&<p className="dz-step-error">{explain(a.error)}</p>}
  {open&&<div className="dz-step-more">
   <dl><dt>{t('Tool')}</dt><dd>{a.tool}</dd><dt>{t('Started')}</dt><dd>{clock(a.started_ms,true)}</dd>{a.ended_ms&&<><dt>{t('Finished')}</dt><dd>{clock(a.ended_ms,true)}</dd></>}</dl>
   {a.detail&&<><h4>{t('Input')}</h4><pre dir="auto">{a.detail}</pre></>}
   {a.result&&<><h4>{t('Result')} <CopyButton text={a.result}/></h4>{diff?<Diff text={a.result}/>:<pre dir="auto">{a.result}</pre>}</>}
   {a.error&&<><h4>{t('Error')}</h4><pre dir="auto">{explain(a.error)}{explain(a.error)===a.error?'':`\n${a.error}`}</pre></>}
  </div>}
 </li>;
}
const text=(d:Json|null,key:string)=>typeof d?.[key]==='string'?d[key] as string:'';
export function ApprovalCard({a,compact}:{a:Approval;compact?:boolean}){
 const act=useAct(),{reload}=useApp();
 const [note,setNote]=useState(''),[all,setAll]=useState(false),[busy,setBusy]=useState(false);
 const decide=async(approve:boolean)=>{setBusy(true);await act(()=>call('decide',{approval_id:a.id,approve,note,allow_edits:approve&&all}));setBusy(false);void reload()};
 const files=Array.isArray(a.detail?.files)?a.detail.files as string[]:[],commits=text(a.detail,'commits');
 const rows=[['Project','project'],['File','path'],['Address','address'],['Branch','branch'],['Remote','remote'],['Commit','head'],['Commit message','message'],['Goal','objective'],['Model','model']].filter(([,k])=>text(a.detail,k)&&!(a.kind==='isolated'&&k==='path'));
 return <section className={`dz-approval is-${a.status}`} aria-label={t('Approval needed')}>
  <header><Icon name="shield"/><div><strong>{title(a.title)}</strong><p>{title(a.risk)}</p></div>{a.status!=='pending'&&<span className="dz-tag">{label(a.status)}</span>}</header>
  {!compact&&<><dl>{rows.map(([name,key])=><React.Fragment key={key}><dt>{t(name)}</dt><dd dir="auto">{text(a.detail,key)}</dd></React.Fragment>)}</dl>
  {files.length>0&&<ul className={a.kind==='browser'?'dz-files is-steps':'dz-files'}>{files.map(f=><li key={f} dir="ltr">{f}</li>)}</ul>}
  {commits&&<pre dir="ltr">{commits}</pre>}
  {text(a.detail,'diff')&&<details open={a.status==='pending'}><summary>{t('Review the exact change')}</summary><Diff text={text(a.detail,'diff')}/></details>}
  {a.kind==='isolated'&&<details><summary>{t('Checks and environment')}</summary><pre dir="ltr">{JSON.stringify({checks:a.detail?.checks,image:a.detail?.image},null,2)}</pre></details>}</>}
  {a.status==='pending'&&<footer>
   {a.kind==='edit'&&<label className="dz-inline"><input type="checkbox" checked={all} onChange={e=>setAll(e.target.checked)}/>{t('Allow all file edits in this task')}</label>}
   <input className="dz-input" value={note} onChange={e=>setNote(e.target.value)} placeholder={t('Reason or guidance (optional)')} aria-label={t('Reason or guidance (optional)')}/>
   <Button disabled={busy} onClick={()=>void decide(false)}>{t('Reject')}</Button><Button kind="primary" icon="check" disabled={busy} onClick={()=>void decide(true)}>{t('Approve')}</Button>
  </footer>}
  {a.note&&a.status!=='pending'&&<p className="dz-muted">{title(a.note)}</p>}
 </section>;
}
export function RunControls({run}:{run:Run}){
 const act=useAct();
 const [asked,setAsked]=useState('');
 useEffect(()=>setAsked(''),[run.status]);
 const control=(action:string)=>{setAsked(action);void act(async()=>{await call('control',{run_id:run.id,action});return true}).then(ok=>{if(!ok)setAsked('')})};
 return <div className="dz-row">
  {run.status==='paused'||run.status==='pausing'?<Button icon="play" disabled={asked==='resume'} onClick={()=>control('resume')}>{t('Resume')}</Button>:<Button icon="pause" disabled={asked==='pause'||run.status!=='running'} title={run.status==='running'?t('Pauses after the current step'):t('Only running work can be paused')} onClick={()=>control('pause')}>{t('Pause')}</Button>}
  <Button icon="stop" disabled={asked==='cancel'} onClick={()=>control('cancel')}>{asked==='cancel'?t('Cancelling…'):t('Cancel')}</Button>
 </div>;
}
/** The signal rail: only recorded operations, with their real outcome and time. */
export function Timeline({run,openFile}:{run:Run;openFile?:()=>void}){
 const active=isActive(run.status),now=useNow(active);
 const [open,setOpen]=useState<boolean|null>(null);
 const act=useAct(),{toast}=useApp();
 const shown=open??active;
 const current=[...run.activities].reverse().find(a=>!a.ended_ms)??run.activities[run.activities.length-1];
 const failures=run.activities.filter(a=>a.status==='failed').length;
 const elapsed=run.started_ms?duration((run.ended_ms??now)-run.started_ms):'';
 const headline=active?current?title(current.title):label(run.status):label(run.status);
 const applied=run.edits.filter(e=>e.state==='applied'||e.state==='undone');
 return <section className={`dz-rail is-${run.status}`} aria-label={t('Activity')}>
  <button type="button" className="dz-rail-head" aria-expanded={shown} onClick={()=>setOpen(!shown)}>
   <i className="dz-pulse" aria-hidden="true"/><span className="dz-rail-title" aria-live={active?'polite':undefined}>{headline}</span>
   <span className="dz-muted">{t(run.activities.length===1?'{n} step':'{n} steps',{n:run.activities.length})}{failures>0&&<> · {t('{n} failed',{n:failures})}</>}{elapsed&&<> · {elapsed}</>}</span><Icon name="chevron" size={15}/>
  </button>
  {shown&&<>
   <ol>{run.activities.map(a=><Step key={a.id} a={a} now={now}/>)}</ol>
   <p className="dz-usage">{label(run.mode)}{run.model&&<> · <bdi>{run.model}</bdi></>} · {t('{a} in / {b} out tokens',{a:run.input_tokens.toLocaleString(),b:run.output_tokens.toLocaleString()})} · {t('No cost: runs on this computer')}</p>
  </>}
  {active&&<RunControls run={run}/>}
  {run.approvals.filter(a=>a.status==='pending').map(a=><ApprovalCard key={a.id} a={a}/>)}
  {applied.length>0&&<div className="dz-changes"><h4>{t('Changed files')}</h4>{applied.map(e=>{const s=diffStat(e.diff);return <details key={e.id}><summary><Icon name="file" size={15}/><bdi dir="ltr">{e.path}</bdi><span className="add">+{s.added}</span><span className="del">−{s.removed}</span>{e.state==='undone'&&<span className="dz-tag">{label('undone')}</span>}</summary><Diff text={e.diff}/>{e.state==='applied'&&FINISHED.has(run.status)&&<Button icon="retry" onClick={()=>void act(async()=>{await call('undo_edit',{edit_id:e.id});toast(t('Change undone'),'success');openFile?.()})}>{t('Undo this change')}</Button>}</details>})}</div>}
  {run.artifacts.length>0&&<div className="dz-changes"><h4>{t('Files created')}</h4>{run.artifacts.map(f=><ArtifactRow key={f.id} id={f.id} name={f.name} size={f.size} version={f.version}/>)}</div>}
 </section>;
}
export function ArtifactRow({id,name,size,version}:{id:string;name:string;size:number;version:number}){
 const act=useAct(),{toast,go}=useApp();
 return <div className="dz-artifact"><Icon name="file"/><button type="button" className="dz-link" onClick={()=>go({view:'files',id})}><bdi>{name}</bdi></button><span className="dz-muted">v{version} · {bytes(size)}</span><Button kind="ghost" icon="download" label={t('Save to Downloads')} onClick={()=>void act(async()=>{const r=await call<{path:string}>('export_artifact',{id});toast(t('Saved to {path}',{path:r.path}),'success')})}/></div>;
}
