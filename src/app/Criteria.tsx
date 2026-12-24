import React,{useLayoutEffect,useState} from 'react';
import {criteriaWriter,validCriterionIds,validVerdictIds,criterionVerdictState} from './criteria-save';
import type {Verdict} from './api';
import {explain,label,t} from './i18n';
import {work} from './ProjectTools';
import {Button,Dialog,Field,Icon,useAct} from './ui';

export type Criterion={id:string;text:string;proof:string;path:string};
const PROOFS=['owner','tests','report','file','review'];
/** What must be shown before a task counts as done; the owner writes it. */
export function CriteriaDialog({now,save,close}:{now:Criterion[];save:(all:Criterion[])=>Promise<boolean>;close:()=>void}){
 const [all,setAll]=useState<Criterion[]>(now.length?now:[{id:'',text:'',proof:'owner',path:''}]),[busy,setBusy]=useState(false);
 const [writer]=useState(criteriaWriter),act=useAct();
 useLayoutEffect(()=>writer.mount(setBusy),[writer]);
 const ready=all.filter(c=>c.text.trim()),valid=validCriterionIds(ready,true);
 const dismiss=()=>{if(!writer.busy)close()};
 const set=(i:number,change:Partial<Criterion>)=>{if(!writer.busy)setAll(a=>a.map((c,n)=>n===i?{...c,...change}:c))};
 return <Dialog title={t('When is this task done?')} onClose={dismiss}><form onSubmit={e=>{e.preventDefault();if(!valid)return;void act(()=>writer.run(()=>save(ready),close))}}>
  <p className="dz-muted">{t('The task counts as done only when every point is shown. DAKZO reads this from tests, files and reviews, not from the answer.')}</p>
  {all.map((c,i)=><fieldset className="dz-criterion" key={i} disabled={busy}><legend>{t('Point {n}',{n:i+1})}</legend>
   <Field label={t('What must be true')}><input className="dz-input" name={`criterion${i}`} dir="auto" maxLength={300} value={c.text} onChange={e=>set(i,{text:e.target.value})}/></Field>
   <div className="dz-row"><Field label={t('Shown by')}><select className="dz-input" name={`proof${i}`} value={c.proof} onChange={e=>set(i,{proof:e.target.value,path:''})}>{PROOFS.map(p=><option key={p} value={p}>{label(`by_${p}`)}</option>)}</select></Field>
   {(c.proof==='report'||c.proof==='file')&&<Field label={t('File in the project')}><input className="dz-input" name={`file${i}`} dir="ltr" required value={c.path} onChange={e=>set(i,{path:e.target.value})}/></Field>}
   <Button kind="ghost" icon="trash" label={t('Remove point {n}',{n:i+1})} onClick={()=>{if(!writer.busy)setAll(a=>a.filter((_,n)=>n!==i))}}/></div></fieldset>)}
  <Button icon="plus" disabled={busy||all.length>=12} onClick={()=>{if(!writer.busy)setAll(a=>[...a,{id:'',text:'',proof:'owner',path:''}])}}>{t('Add a point')}</Button>
  {!valid&&<p role="alert" className="dz-warn">{t('These points have invalid or conflicting IDs. Remove the affected points and add them again.')}</p>}
  <footer className="dz-actions"><Button disabled={busy} onClick={dismiss}>{t('Cancel')}</Button><Button kind="primary" type="submit" disabled={busy||!valid}>{t('Save')}</Button></footer></form></Dialog>;
}
/** Under the last answer: every point with its evidence or what is missing. */
export function VerdictBox({chat,v,busy}:{chat:string;v:Verdict;busy:boolean}){
 const act=useAct(),[asking,setAsking]=useState<string|null>(null),[note,setNote]=useState('');
 const state=criterionVerdictState(v);
 if(!validVerdictIds(v))return <section className={`dz-verdict is-${state}`} aria-label={t('Is it done?')}><strong><Icon name="alert" size={16}/>{label(`verdict_${state}`)}</strong><p role="alert" className="dz-warn">{t('These points have invalid or conflicting IDs. Remove the affected points and add them again.')}</p></section>;
 const confirm=(id:string,why:string)=>{if(busy)return;void act(async()=>{await work({do:'confirm_criterion',conversation_id:chat,id,note:why});setAsking(null);setNote('')})};
 return <section className={`dz-verdict is-${state}`} aria-label={t('Is it done?')}><strong><Icon name={state==='done'?'check':'alert'} size={16}/>{label(`verdict_${state}`)}</strong>
  <ul>{v.criteria.map(c=><li key={c.id} className={`is-${c.state}`}><span dir="auto">{c.text||t('The changes are tested')}</span> <small>{c.state==='met'?<>{label(`shown_${c.by}`)}{c.note&&<>: <bdi>{c.note}</bdi></>}</>:explain(c.why)}{c.path&&<> · <bdi dir="ltr">{c.path}</bdi></>}</small>
   {c.state==='open'&&asking!==c.id&&<Button disabled={busy} onClick={()=>c.proof==='owner'?confirm(c.id,''):setAsking(c.id)}>{c.proof==='owner'?t('Confirm'):t('I checked it another way')}</Button>}
   {asking===c.id&&<form className="dz-row" onSubmit={e=>{e.preventDefault();confirm(c.id,note)}}><input className="dz-input" autoFocus required maxLength={500} dir="auto" value={note} aria-label={t('How did you check it?')} placeholder={t('How did you check it?')} onChange={e=>setNote(e.target.value)}/><Button kind="primary" type="submit">{t('Confirm')}</Button><Button onClick={()=>setAsking(null)}>{t('Cancel')}</Button></form>}</li>)}</ul>
  {v.own&&v.before===false&&<small className="dz-muted">{t('These points were set or changed after the work had begun.')}</small>}</section>;
}
