import React,{useState} from 'react';
import {date,label,t} from './i18n';
import {work} from './ProjectTools';
import {Button,Dialog,Failed,Field,Icon,useAct,useApp,useLoad} from './ui';

type Revision={ms:number;by:string;why:string;goal:string;paths:string[]};
type State={goal:string;paths:string[];revisions:Revision[];roadmap:boolean;shared:boolean};
/** What a task may change, and every version of that. */
export function ScopeDialog({chat,close}:{chat:string;close:()=>void}){
 const {version}=useApp(),state=useLoad(()=>work<State>({do:'scope',conversation_id:chat}),[chat,version]);
 return <Dialog title={t('What may this task change?')} onClose={close}>{state.error&&<Failed text={state.error} retry={state.reload}/>}{state.data&&<Form key={state.data.revisions.length} s={state.data} chat={chat} close={close}/>}</Dialog>;
}
function Form({s,chat,close}:{s:State;chat:string;close:()=>void}){
 const act=useAct(),{toast}=useApp(),[goal,setGoal]=useState(s.goal),[paths,setPaths]=useState(s.paths.join('\n')),[why,setWhy]=useState(''),[shared,setShared]=useState(s.shared),[busy,setBusy]=useState(false);
 const save=async()=>{setBusy(true);const ok=await act(async()=>{await work({do:'save_scope',conversation_id:chat,goal,paths:paths.split('\n').filter(p=>p.trim()),why,shared:shared&&s.roadmap});return true});setBusy(false);if(ok){toast(t('Saved'),'success');close()}};
 return <form onSubmit={e=>{e.preventDefault();void save()}}><p className="dz-muted">{t('Inside this scope the task adapts by itself. For anything more it has to give you a reason and wait. Without files, there is no limit beyond your approvals.')}</p>
  <Field label={t('Goal')}><input className="dz-input" name="scope-goal" dir="auto" maxLength={500} value={goal} onChange={e=>setGoal(e.target.value)}/></Field>
  <Field label={t('Files and folders, one per line')} hint={t('A folder includes everything in it. * stands for any name.')}><textarea className="dz-input" name="scope-paths" dir="ltr" rows={4} maxLength={8000} value={paths} onChange={e=>setPaths(e.target.value)}/></Field>
  <Field label={t('Reason for this version (optional)')}><input className="dz-input" name="scope-why" dir="auto" maxLength={500} value={why} onChange={e=>setWhy(e.target.value)}/></Field>
  {s.roadmap&&<label className="dz-check"><input type="checkbox" checked={shared} onChange={e=>setShared(e.target.checked)}/>{t('For every step of the roadmap')}</label>}
  {s.revisions.length>0&&<details><summary>{t('Versions: {n}',{n:s.revisions.length})}</summary><ol className="dz-revisions">{[...s.revisions].reverse().map((r,i)=><li key={r.ms+'-'+i}><strong>{label(`scope_by_${r.by}`)}</strong> · {date(r.ms)}{r.why&&<> · <bdi>{r.why}</bdi></>}<br/><small dir="auto">{r.goal}</small> <small dir="ltr">{r.paths.join(', ')||'—'}</small></li>)}</ol></details>}
  <footer className="dz-actions"><Button onClick={close}>{t('Cancel')}</Button><Button kind="primary" type="submit" disabled={busy}><Icon name="check"/>{t('Save')}</Button></footer></form>;
}
