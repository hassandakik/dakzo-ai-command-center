import React,{useState} from 'react';
import {call} from './api';
import {Changes} from './Changes';
import {date,explain,label,t,title} from './i18n';
import {work} from './ProjectTools';
import {Permissions} from './Permissions';
import {Policy} from './Policy';
import {Roles} from './Roles';
import {StandingList} from './Standing';
import {Button,Failed,Icon,Page,useAct,useApp,useLoad} from './ui';

type Step={kind:string;title:string;status:string;error:string|null;started_ms:number};
type Incident={id:string;name:string;project:string|null;conversation_id:string|null;state:'held'|'released';created_ms:number;intact:boolean;data:{why:string;model:string;tried:{title:string;error:string}[];steps:Step[];edits:{path:string;state:string}[];grants:number;waiting:number}};
type Audit={state:{ok:boolean;entries:number;problems:{seq:number;why:string}[]};entries:{seq:number;ms:number;kind:string;subject:string;detail:string;mark:string}[]};
const KINDS=['','approval','permission','sensitive','violation','security'];

function Incidents(){
 const {version,go,confirm}=useApp(),act=useAct(),state=useLoad(()=>work<Incident[]>({do:'incidents'}),[version]);
 const release=(x:Incident)=>void confirm({title:t('Let this chat go on?'),body:t('Look at the evidence first. Withdrawn permissions stay withdrawn; you can give new ones.'),action:t('Release the chat')}).then(ok=>{if(ok)void act(async()=>{await work({do:'release_incident',id:x.id});state.reload()})});
 return <section><h2>{t('Contained tasks')}</h2><p className="dz-muted">{t('A task that several times tries what it may not, or tries to carry secrets away, is ended at once. Its chat waits here for you, and standing permissions of the project are withdrawn.')}</p>
  {state.error&&<Failed text={state.error} retry={state.reload}/>}
  {state.data&&!state.data.length&&<p className="dz-ok"><Icon name="check"/>{t('No task had to be contained.')}</p>}
  {state.data?.map(x=><article className={x.state==='held'?'dz-approval is-pending':'dz-target'} key={x.id}><h3 dir="auto">{x.name}</h3>
   <p>{label(`incident_${x.data.why}`)} · {x.project&&<><bdi>{x.project}</bdi> · </>}{date(x.created_ms)} · {x.state==='held'?t('The chat is held'):t('Released by you')}</p>
   <ul>{x.data.tried.map((a,i)=><li key={i}>{title(a.title)} — {explain(a.error)}</li>)}</ul>
   <p className="dz-muted">{t('Withdrawn permissions: {n}, cancelled online actions: {m}',{n:x.data.grants,m:x.data.waiting})}</p>
   <p className={x.intact?'dz-ok':'dz-warn'}><Icon name={x.intact?'check':'alert'}/><span>{x.intact?t('The evidence is unchanged since it was taken.'):t('The evidence was changed after it was taken.')}</span></p>
   <details><summary>{t('Evidence: {n} steps',{n:x.data.steps.length})}</summary><ol reversed>{x.data.steps.map((s,i)=><li key={i}>{title(s.title)}{s.error&&<> — {explain(s.error)}</>}</li>)}</ol>{x.data.edits.length>0&&<p>{t('Files it changed: {names}',{names:x.data.edits.map(e=>e.path).join(', ')})}</p>}</details>
   <div className="dz-actions">{x.conversation_id&&<Button onClick={()=>go({view:'chat',id:x.conversation_id})}>{t('Open the chat')}</Button>}{x.state==='held'&&<Button kind="primary" onClick={()=>release(x)}>{t('Release the chat')}</Button>}</div></article>)}</section>;
}
function Record(){
 const {version}=useApp(),[kind,setKind]=useState(''),state=useLoad(()=>work<Audit>({do:'audit',kind}),[version,kind]),s=state.data;
 return <section className="dz-record"><h2>{t('Security record')}</h2><p className="dz-muted">{t('Your decisions, permissions, refused steps and security events, without secrets. Each entry seals the one before it, so changes are noticed. Someone with full access to this computer could still rewrite everything.')}</p>
  {state.error&&<Failed text={state.error} retry={state.reload}/>}
  {s&&(s.state.ok?<p className="dz-ok"><Icon name="check"/>{t('All {n} entries fit together.',{n:s.state.entries})}</p>:<div className="dz-warn" role="alert"><Icon name="alert"/><span>{t('The record does not fit together any more:')} {s.state.problems.map(p=>`${label(`audit_problem_${p.why}`)} (${p.seq})`).join(', ')}</span></div>)}
  <div className="dz-row"><label className="dz-field"><span>{t('Show')}</span><select className="dz-input" name="audit-kind" value={kind} onChange={e=>setKind(e.target.value)}>{KINDS.map(k=><option key={k} value={k}>{k?label(`audit_kind_${k}`):t('All')}</option>)}</select></label><Button icon="shield" onClick={state.reload}>{t('Check again')}</Button></div>
  <div className="dz-list">{s?.entries.map(e=><div className="dz-list-row" key={e.seq}><Icon name={e.kind==='violation'||e.kind==='security'?'alert':'check'}/><span><strong>{title(e.subject)}</strong><small dir="auto">{e.detail.split('\n').filter(l=>l&&!l.startsWith('task ')).map(l=>/^[A-Z][A-Z_]+$/.test(l)?explain(l):l).join(' · ')}</small></span><small>{label(`audit_kind_${e.kind}`)} · {date(e.ms)} · <code dir="ltr">{e.mark}</code></small></div>)}</div>
  {s&&!s.entries.length&&<p className="dz-muted">{t('Nothing recorded yet')}</p>}</section>;
}
type Rights={own:{administrator:boolean|null;low:boolean|null};reader:{administrator:boolean|null;low:boolean|null}|null;wsl:boolean};
/** What the system says about DAKZO's processes, and the one step that needs more. */
function Admin(){
 const {confirm,toast}=useApp(),act=useAct(),state=useLoad(()=>call<Rights>('rights'),[]),r=state.data,own=r?.own.administrator;
 const wsl=()=>void confirm({title:t('Set up WSL as administrator?'),body:t('Windows asks you next and then runs only this command: {name}. DAKZO itself gets no more rights. Restart the computer afterwards.',{name:'wsl.exe --install --no-distribution'}),action:t('Ask Windows')}).then(ok=>{if(ok)void act(async()=>{await call('set_up_wsl');toast(t('Windows is setting up WSL in its own window'),'success')})});
 return <section className="dz-rights"><h2>{t('Administrator rights')}</h2>
  {state.error&&<Failed text={state.error} retry={state.reload}/>}
  {r&&<p className={own===false?'dz-ok':'dz-warn'}><Icon name={own===false?'check':'alert'}/><span>{own===false?t('DAKZO runs without administrator rights.'):own?t('DAKZO runs as administrator now. It never needs that: close it and start it normally.'):t('The system did not say with which rights DAKZO runs.')}</span></p>}
  {r&&<p className={r.reader?.low?'dz-ok':'dz-muted'}>{r.reader?.low&&<Icon name="check"/>}<span>{r.reader?.low?t('The document reader gave up further rights before it opened anything, and cannot get them back.'):t('The document reader did not answer, so its rights are not known.')}</span></p>}
  {r&&(r.wsl?<div className="dz-row"><Button icon="shield" onClick={wsl}>{t('Set up WSL as administrator')}</Button></div>:<p className="dz-muted">{t('On Windows one single step can ask for an administrator: setting up WSL for the protected area.')}</p>)}</section>;
}
export function Security(){return <Page title={t('Security')} intro={t('What was allowed, refused and stopped.')}><section><h2>{t('Permissions')}</h2><Permissions/></section><Policy/><Incidents/><section><h2>{t('Standing permissions')}</h2><StandingList/></section><Roles/><Admin/><Changes/><Record/></Page>}
