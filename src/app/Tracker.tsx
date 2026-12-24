import React,{useState} from 'react';
import type {Project} from './api';
import {date,label,t} from './i18n';
import {ask} from './Services';
import {Button,Failed,Icon,Menu,Switch,useAct,useLoad} from './ui';

type Item={id:string;key:string;kind:string;fields:Record<string,string>};
type Left={key:string;kind:string;title:string;fields?:string[]};
type Plan={action_id:string|null;changes:number;conflicts:Left[];removed:Left[];news:number};
export function Tracker({p,turn,changed}:{p:Project;turn:number;changed:()=>void}){
 const act=useAct(),[roadmaps,setRoadmaps]=useState(true),[findings,setFindings]=useState(true),[plan,setPlan]=useState<Plan|null>(null),[busy,setBusy]=useState(false);
 const state=useLoad(()=>ask<{records:Item[];synced_ms:number|null}>({do:'tracker',project_id:p.id}),[p.id,turn]),s=state.data;
 const compare=async(overwrite:string[]=[])=>{setBusy(true);const r=await act(()=>ask<Plan>({do:'sync_plan',project_id:p.id,roadmaps,findings,overwrite}));setBusy(false);if(r){setPlan(r);changed()}};
 const practice=(id:string,to:string)=>void act(async()=>{await ask({do:'practice_issue',project_id:p.id,id,state:to});setPlan(null);state.reload()});
 const left=[...(plan?.conflicts??[]).map(c=>({...c,why:t('Changed on both sides'),fix:t('Use the text from DAKZO')})),...(plan?.removed??[]).map(c=>({...c,why:t('Deleted in the tracker'),fix:t('Create it again')}))];
 return <section className="dz-tracker"><h2>{t('Issue tracker')}</h2><p className="dz-muted">{t('Shows started roadmaps as milestones, their steps as issues, and important project findings. Pushed branches become pull requests.')}</p>
  <Switch label={t('Include roadmaps and steps')} on={roadmaps} change={setRoadmaps}/><Switch label={t('Include project findings')} on={findings} change={setFindings}/>
  <div className="dz-row"><Button icon="retry" disabled={busy||!roadmaps&&!findings} onClick={()=>void compare()}>{t('Compare now')}</Button>{s?.synced_ms&&<span className="dz-muted">{t('Last compared {time}',{time:date(s.synced_ms)})}</span>}</div>
  {plan&&<p role="status">{plan.changes?t('Changes to approve: {n}',{n:plan.changes}):!left.length&&t('Both sides match.')} {plan.news>0&&t('News taken over from the tracker: {n}',{n:plan.news})}</p>}
  {left.length>0&&<div className="dz-list">{left.map(c=><div className="dz-list-row" key={c.key}><Icon name="alert"/><span><strong>{c.title}</strong><small>{c.why}{c.fields&&`: ${c.fields.map(n=>label(`field_${n}`)).join(', ')}`}</small></span><Button disabled={busy} onClick={()=>void compare([c.key])}>{c.fix}</Button></div>)}</div>}
  {state.error&&<Failed text={state.error} retry={state.reload}/>}
  {s&&!s.records.length&&<p className="dz-muted">{t('Nothing in the tracker yet')}</p>}
  <div className="dz-list dz-records">{s?.records.map(r=><div className="dz-list-row" key={r.id}><Icon name={r.kind==='milestone'?'map':r.kind==='issue'?'file':'plug'}/><span><strong><bdi>{r.fields.title}</bdi></strong><small>{label(r.kind)} #{r.id}{r.fields.priority&&r.fields.priority!=='normal'&&` · ${label(`level_${r.fields.priority}`)}`}</small></span><small>{label(r.fields.state)}</small><Menu label={t('Options')} items={[r.fields.state==='open'?{label:t('Close in the tracker'),run:()=>practice(r.id,'closed')}:{label:t('Reopen in the tracker'),run:()=>practice(r.id,'open')},...(r.kind==='pull_request'&&r.fields.state==='open'?[{label:t('Mark as merged'),run:()=>practice(r.id,'merged')}]:[])]}/></div>)}</div>
 </section>;
}
