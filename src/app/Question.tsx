import React,{useState} from 'react';
import {call,type Approval,type Run} from './api';
import {label,t,title} from './i18n';
import {Button,Icon,useAct,useApp} from './ui';

/** One open point that changes the result: the owner picks or answers. */
export function Question({a}:{a:Approval}){
 const act=useAct(),{reload}=useApp(),options=Array.isArray(a.detail?.options)?a.detail.options as string[]:[],say=(k:string)=>typeof a.detail?.[k]==='string'?a.detail[k] as string:'',[pick,setPick]=useState(say('choice')),[own,setOwn]=useState(''),[busy,setBusy]=useState(false);
 const decide=async(approve:boolean)=>{setBusy(true);await act(()=>call('decide',{approval_id:a.id,approve,note:own.trim()||(approve?pick:''),allow_edits:false}));setBusy(false);void reload()};
 return <section className="dz-approval is-pending" aria-label={t('A question for you')}>
  <header><Icon name="alert"/><div><strong dir="auto">{say('question')}</strong><p>{title(a.risk)} {label(`matters_${say('why')}`)}</p></div></header>
  <fieldset className="dz-choice"><legend>{t('Your choice')}</legend>{options.map(o=><label key={o}><input type="radio" name={a.id} checked={!own.trim()&&pick===o} onChange={()=>{setPick(o);setOwn('')}}/><span dir="auto">{o}{o===say('choice')?` (${t('suggested')})`:''}</span></label>)}</fieldset>
  <footer><input className="dz-input" dir="auto" maxLength={400} value={own} onChange={e=>setOwn(e.target.value)} placeholder={t('Or in your own words')} aria-label={t('Or in your own words')}/><Button disabled={busy} onClick={()=>void decide(false)}>{t('Leave it open')}</Button><Button kind="primary" icon="check" disabled={busy} onClick={()=>void decide(true)}>{t('Go on with this')}</Button></footer>
 </section>;
}
/** What the task took for granted, with a way to put it right. */
export function Assumed({run}:{run:Run}){
 const all=run.activities.filter(a=>a.kind==='assumption');
 return all.length?<div className="dz-changes dz-assumed"><h4>{t('Taken for granted')}</h4>{all.map(a=>{const at=a.detail.indexOf('\n'),open=a.detail.slice(0,at),choice=a.detail.slice(at+1);return <div className="dz-list-row" key={a.id}><Icon name={a.title==='Assumed'?'spark':'check'}/><span><strong dir="auto">{choice||t('Left open')}</strong><small dir="auto">{open}</small><small>{title(a.title)}</small></span>{!!run.ended_ms&&<Button onClick={()=>window.dispatchEvent(new CustomEvent('dz-fill',{detail:`${t('Please change this: {what}',{what:open})}\n${choice} → `}))}>{t('Change this')}</Button>}</div>})}</div>:null;
}
