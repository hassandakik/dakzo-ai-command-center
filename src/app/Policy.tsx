import React,{useState} from 'react';
import {date,label,t} from './i18n';
import {work} from './ProjectTools';
import {Button,Failed,Field,Icon,Switch,useAct,useApp,useLoad} from './ui';

type Values=Record<string,boolean|number>;
type State={version:number;policy:Values;first:Values;limits:[string,number][];history:{name:string;created_ms:number;data:{policy:Values;why:string;looser:string[];stricter:string[]}}[]};
const name=(k:string)=>label(`policy_${k}`);
/** How far permissions may reach at most, with every version. */
export function Policy(){
 const {version}=useApp(),state=useLoad(()=>work<State>({do:'policy'}),[version]);
 return <section className="dz-policy"><h2>{t('Policy')}</h2><p className="dz-muted">{t('The widest that permissions can ever be. Stricter counts at once and ends what was given. Looser needs your agreement to each point. Nothing here switches a permission on, and no task can change it.')}</p>
  {state.error&&<Failed text={state.error} retry={state.reload}/>}{state.data&&<Form key={state.data.version} s={state.data} reload={state.reload}/>}</section>;
}
function Form({s,reload}:{s:State;reload:()=>void}){
 const {confirm,toast}=useApp(),act=useAct(),[p,setP]=useState(s.policy),[why,setWhy]=useState(''),[busy,setBusy]=useState(false),[open,setOpen]=useState(false);
 const changed=Object.keys(p).some(k=>p[k]!==s.policy[k]);
 const save=async(next:Values,reason:string)=>{setBusy(true);await act(async()=>{
  const ask=(agreed:string[])=>work<{saved:boolean;looser?:string[]}>({do:'save_policy',version:s.version,policy:next,why:reason,agreed});
  let r=await ask([]);
  if(!r.saved){const loose=r.looser??[];if(!await confirm({title:t('Allow more than before?'),body:<ul>{loose.map(k=><li key={k}>{name(k)}</li>)}</ul>,action:t('Allow these points'),danger:true}))return;r=await ask(loose)}
  if(r.saved){toast(t('Saved'),'success');reload()}});setBusy(false)};
 const back=(h:State['history'][number])=>void save(h.data.policy,t('Back to version {n}',{n:h.name}));
 return <><p><strong>{s.version?t('Version {n}',{n:s.version}):t('Built-in version')}</strong></p>
  <Button aria-expanded={open} onClick={()=>setOpen(!open)}>{open?t('Close the policy'):t('Show and change the policy')}</Button>
  {open&&<form onSubmit={e=>{e.preventDefault();void save(p,why)}}><div className="dz-perms">{Object.entries(s.first).filter(([,v])=>typeof v==='boolean').map(([k])=><div className="dz-perm" key={k}><Switch label={name(k)} on={p[k]===true} change={on=>setP({...p,[k]:on})}/></div>)}</div>
   <div className="dz-columns">{s.limits.map(([k,most])=><Field key={k} label={name(k)}><input className="dz-input" type="number" name={k} min={1} max={most} required value={String(p[k])} onChange={e=>setP({...p,[k]:Number(e.target.value)})}/></Field>)}</div>
   <p className="dz-ok"><Icon name="shield"/><span>{t('Always in force, whatever the version: approval of every change, the emergency stop, no changes to protected branches, no secrets in requests.')}</span></p>
   <Field label={t('Why are you changing it?')}><input className="dz-input" name="policy-why" dir="auto" required maxLength={500} value={why} onChange={e=>setWhy(e.target.value)}/></Field>
   <div className="dz-actions"><Button kind="primary" type="submit" disabled={busy||!changed} title={changed?undefined:t('Nothing has been changed yet.')}>{t('Save as a new version')}</Button></div></form>}
  {open&&s.history.length>0&&<><h3>{t('Earlier versions')}</h3><div className="dz-list">{s.history.map((h,i)=><div className="dz-list-row" key={h.name}><Icon name={h.data.looser.length?'alert':'shield'}/><span><strong>{t('Version {n}',{n:h.name})}</strong><small>{date(h.created_ms)} · <bdi>{h.data.why}</bdi></small>{h.data.looser.length>0&&<small>{t('Looser: {names}',{names:h.data.looser.map(name).join(', ')})}</small>}{h.data.stricter.length>0&&<small>{t('Stricter: {names}',{names:h.data.stricter.map(name).join(', ')})}</small>}</span>{i>0&&<Button disabled={busy} onClick={()=>back(h)}>{t('Use this version again')}</Button>}</div>)}</div></>}</>;
}
