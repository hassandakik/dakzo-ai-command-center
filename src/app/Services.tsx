import React,{useEffect,useRef,useState} from 'react';
import {call,type Json,type Project} from './api';
import {date,explain,label,t,title} from './i18n';
import {Hosting} from './Hosting';
import {RealApproval,RealHosting,type RealDetail} from './RealHosting';
import {AppleApproval,type Face} from './Apple';
import {ReplyApproval,type ReplyDetail} from './Remarks';
import {EmailApproval,Mail,type EmailDetail} from './Mail';
import {RollbackDetail,type RollbackPlan} from './Rollback';
import {MigrationDetail,Staging} from './Staging';
import {Tracker} from './Tracker';
import './services.css';
import {Button,Empty,Failed,Icon,Page,useAct,useApp,useLoad} from './ui';

export type Action={id:string;kind:string;title:string;detail:Json;status:string;error:string|null;created_ms:number;ended_ms:number|null;allowed_by:string;class?:string};
export const ask=<T=null,>(request:Json)=>call<T>('services',{request});
type Change={what:'create'|'update';key:string;kind:string;id?:string;changed?:string[];fields:Record<string,string>};

/** The exact content the approval is bound to. */
function Detail({a}:{a:Action}){
 if(a.kind==='sync')return <div className="dz-list">{(a.detail.changes as Change[]).map(c=><details key={c.key} className="dz-change"><summary><strong>{c.what==='create'?t('Create'):t('Update')}</strong> {label(c.kind)}{c.id&&` #${c.id}`} · <bdi>{c.fields.title}</bdi>{c.changed&&<small> {t('Changed: {names}',{names:c.changed.map(n=>label(`field_${n}`)).join(', ')})}</small>}</summary><pre dir="auto">{Object.entries(c.fields).filter(([k,v])=>v&&(!c.changed||c.changed.includes(k))).map(([k,v])=>`${label(`field_${k}`)}: ${v}`).join('\n')}</pre></details>)}</div>;
 if(a.kind==='deploy'){const d=a.detail as {name:string;environment:string;resource:string;revision:string;settings:Record<string,string>};return <dl className="dz-facts"><div><dt>{t('Used for')}</dt><dd>{label(`env_${d.environment}`)}</dd></div><div><dt>{t('Address at the provider')}</dt><dd dir="ltr">{d.resource}</dd></div><div><dt>{t('Commit')}</dt><dd dir="ltr">{d.revision}</dd></div><div><dt>{t('Settings to change')}</dt><dd dir="ltr">{Object.entries(d.settings).map(([k,v])=>`${k}=${v}`).join(', ')||'—'}</dd></div></dl>}
 if(a.kind==='rollback'||a.kind==='rehearsal')return <RollbackDetail d={a.detail as RollbackPlan}/>;
 if(a.kind==='migrate'||a.kind==='migrate_back')return <MigrationDetail d={a.detail}/>;
 if(a.kind==='email')return <EmailApproval d={a.detail as EmailDetail}/>;
 if(a.kind==='real')return <RealApproval d={a.detail as RealDetail}/>;
 if(a.kind==='pull_reply')return <ReplyApproval d={a.detail as ReplyDetail}/>;
 if(a.kind==='apple_event')return <AppleApproval d={a.detail as {calendar:string;before:Face|null;after:Face}}/>;
 if(a.kind==='change'){const d=a.detail as {environment:string;resource:string};return <dl className="dz-facts"><div><dt>{t('Used for')}</dt><dd>{label(`env_${d.environment}`)}</dd></div><div><dt>{t('Address at the provider')}</dt><dd dir="ltr">{d.resource}</dd></div></dl>}
 return <pre dir="ltr">{JSON.stringify(a.detail,null,1)}</pre>;
}
function Actions({p,turn,done}:{p:Project;turn:number;done:()=>void}){
 const {status}=useApp(),act=useAct(),[busy,setBusy]=useState('');
 const list=useLoad(()=>ask<Action[]>({do:'actions',project_id:p.id}),[p.id,turn]);
 const decide=async(a:Action,approve:boolean)=>{setBusy(a.id);await act(()=>ask({do:'decide',id:a.id,approve}));setBusy('');list.reload();done()};
 const all=list.data??[],open=all.filter(a=>a.status==='pending'),past=all.filter(a=>a.status!=='pending');
 // Whatever was pressed further down, the new question comes into view.
 const box=useRef<HTMLElement>(null),newest=open[0]?.id,seen=useRef<string|undefined>(undefined),loaded=!!list.data;
 useEffect(()=>{if(!loaded)return;if(newest&&seen.current!==undefined&&newest!==seen.current)box.current?.scrollIntoView({block:'start'});seen.current=newest??''},[newest,loaded]);
 return <>{list.error&&<Failed text={list.error} retry={list.reload}/>}
  {open.length>0&&<section ref={box}><h2>{t('Waiting for your approval')}</h2><p className="dz-muted">{t('Your approval covers exactly what is shown here, once, within 24 hours.')}</p>
   {open.map(a=><article className="dz-approval is-pending" key={a.id}><h3>{title(a.title)}</h3>{a.class==='confidential'&&<p className="dz-grant" role="alert"><span>{t('This contains confidential content. Check who receives it.')}</span></p>}<Detail a={a}/><div className="dz-actions"><Button disabled={!!busy} onClick={()=>void decide(a,false)}>{t('Reject')}</Button><Button kind="primary" disabled={!!busy||!!status.blocked} onClick={()=>void decide(a,true)}>{t('Approve')}</Button></div></article>)}</section>}
  {past.length>0&&<details className="dz-past"><summary>{t('Earlier changes')}</summary><div className="dz-list">{past.map(a=><div className="dz-list-row" key={a.id}><Icon name={a.status==='done'?'check':a.status==='failed'||a.status==='unknown'?'alert':'x'}/><span><strong>{title(a.title)}</strong><small>{date(a.created_ms)}{a.allowed_by==='automatic'&&` · ${t('without asking, as you chose')}`}{a.allowed_by.startsWith('grant:')&&` · ${t('with your advance permission')}`}{a.error&&` · ${explain(a.error)}`}</small></span><small>{label(a.status)}</small></div>)}</div></details>}
 </>;
}
export function Services(){
 const {projects,go}=useApp(),[id,setId]=useState(''),[turn,setTurn]=useState(0);
 const p=projects.find(x=>x.id===id)??projects[0],again=()=>setTurn(n=>n+1);
 return <Page title={t('Online services')} intro={t('Practice services are simulated inside DAKZO: with them nothing is sent to the internet, deployed or paid for. Your own accounts are marked as real.')} actions={projects.length>1&&<select className="dz-input" aria-label={t('Project')} value={p.id} onChange={e=>setId(e.target.value)}>{projects.map(x=><option key={x.id} value={x.id}>{x.name}</option>)}</select>}>
  {p?<React.Fragment key={p.id}><Actions p={p} turn={turn} done={again}/><RealHosting p={p} changed={again}/><Hosting p={p} turn={turn} changed={again}/><Staging p={p} turn={turn} changed={again}/><Tracker p={p} turn={turn} changed={again}/><Mail p={p} turn={turn} changed={again}/></React.Fragment>
   :<Empty icon="folder" title={t('Add a project first')}><Button kind="primary" onClick={()=>go({view:'projects',id:'new'})}>{t('Add a project')}</Button></Empty>}
 </Page>;
}
