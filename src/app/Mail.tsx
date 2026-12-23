import React,{useState} from 'react';
import type {Project} from './api';
import {date,t} from './i18n';
import {ask} from './Services';
import {Button,Dialog,Failed,Field,Icon,useAct,useApp,useLoad} from './ui';

export type EmailDetail={to:string[];subject:string;body:string;looks_secret:boolean};
type Email={id:string;recipients:string[];subject:string;body:string;status:'draft'|'sent';updated_ms:number;sent_ms:number|null;conversation_id:string|null};
type Grant={id:string;kind:string;scope:{to:string[];subject_start:string};uses:number;used:number;until_ms:number};
const split=(text:string)=>text.split(/[\s,;]+/).filter(Boolean);

/** Every word that would be sent; the approval covers exactly this. */
export function EmailApproval({d}:{d:EmailDetail}){
 return <>{d.looks_secret&&<p className="dz-grant" role="alert"><span>{t('This text looks as if it contains a password or key. Read it closely.')}</span></p>}
  <dl className="dz-facts"><div><dt>{t('To')}</dt><dd dir="ltr">{d.to.join(', ')}</dd></div><div><dt>{t('Subject')}</dt><dd dir="auto">{d.subject}</dd></div></dl><pre className="dz-letter" dir="auto">{d.body}</pre></>;
}
function Write({p,e,close,done}:{p:Project;e:Email|null;close:()=>void;done:()=>void}){
 const act=useAct(),[to,setTo]=useState(e?.recipients.join(', ')??''),[subject,setSubject]=useState(e?.subject??''),[body,setBody]=useState(e?.body??'');
 return <Dialog wide title={e?t('Change the draft'):t('New draft')} onClose={close}>
  <Field label={t('To')} hint={t('Up to 10 plain addresses, separated by commas.')}><input className="dz-input" name="to" dir="ltr" value={to} onChange={x=>setTo(x.target.value)}/></Field>
  <Field label={t('Subject')}><input className="dz-input" name="subject" dir="auto" value={subject} onChange={x=>setSubject(x.target.value)}/></Field>
  <Field label={t('Text')}><textarea className="dz-input" name="body" dir="auto" rows={10} value={body} onChange={x=>setBody(x.target.value)}/></Field>
  <footer className="dz-actions"><Button onClick={close}>{t('Cancel')}</Button><Button kind="primary" disabled={!to.trim()||!subject.trim()||!body.trim()} onClick={()=>void act(async()=>{await ask({do:'save_email',project_id:p.id,id:e?.id??null,to:split(to),subject,body});done();close()})}>{t('Save draft')}</Button></footer>
 </Dialog>;
}
function Allow({p,close,done}:{p:Project;close:()=>void;done:()=>void}){
 const act=useAct(),[to,setTo]=useState(''),[start,setStart]=useState(''),[uses,setUses]=useState(4),[days,setDays]=useState(7);
 return <Dialog title={t('Allow certain emails in advance')} onClose={close}><p>{t('DAKZO may then send matching emails of this project without asking. Texts that look like a password or key still ask.')}</p>
  <Field label={t('Only to')} hint={t('Up to 10 plain addresses, separated by commas.')}><input className="dz-input" name="to" dir="ltr" value={to} onChange={x=>setTo(x.target.value)}/></Field>
  <Field label={t('Only if the subject begins with')} hint={t('At least 5 characters, for example “Weekly report”.')}><input className="dz-input" name="start" dir="auto" value={start} onChange={x=>setStart(x.target.value)}/></Field>
  <Field label={t('How often')}><select className="dz-input" value={uses} onChange={x=>setUses(Number(x.target.value))}>{[1,4,10,20].map(n=><option key={n}>{n}</option>)}</select></Field><Field label={t('For how many days')}><select className="dz-input" value={days} onChange={x=>setDays(Number(x.target.value))}>{[1,7,30].map(n=><option key={n}>{n}</option>)}</select></Field>
  <footer className="dz-actions"><Button onClick={close}>{t('Cancel')}</Button><Button kind="primary" disabled={!to.trim()||!start.trim()} onClick={()=>void act(async()=>{await ask({do:'grant_email',project_id:p.id,to:split(to),subject_start:start,uses,days});done();close()})}>{t('Allow')}</Button></footer></Dialog>;
}
export function Mail({p,turn,changed}:{p:Project;turn:number;changed:()=>void}){
 const {toast,confirm,status}=useApp(),act=useAct(),[open,setOpen]=useState<'write'|'allow'|Email|null>(null);
 const list=useLoad(()=>ask<{emails:Email[]}>({do:'emails',project_id:p.id}),[p.id,turn]),grants=useLoad(()=>ask<Grant[]>({do:'grants',project_id:p.id}),[p.id,turn]);
 const all=list.data?.emails??[],drafts=all.filter(e=>e.status==='draft'),sent=all.filter(e=>e.status==='sent'),rules=grants.data?.filter(g=>g.kind==='email'&&g.used<g.uses)??[];
 const send=(e:Email)=>void act(async()=>{const r=await ask<{action_id:string|null}>({do:'send_email',id:e.id});toast(r.action_id?t('Waiting for your approval'):t('Sent with your advance permission'),'success');changed()});
 return <section className="dz-mail"><h2>{t('Email')}</h2><p className="dz-muted">{t('The chat can write drafts. Sending needs your approval of the exact text. Sent emails stay in a simulated outbox and reach nobody.')}</p>
  {(list.error||grants.error)&&<Failed text={(list.error||grants.error)!} retry={()=>{list.reload();grants.reload()}}/>}
  {drafts.length>0&&<div className="dz-list">{drafts.map(e=><div className="dz-list-row" key={e.id}><Icon name="edit"/><span><strong><bdi>{e.subject}</bdi></strong><small><bdi dir="ltr">{e.recipients.join(', ')}</bdi> · {date(e.updated_ms)}{e.conversation_id&&` · ${t('written in a chat')}`}</small></span><Button onClick={()=>setOpen(e)}>{t('Edit')}</Button><Button disabled={!!status.blocked} onClick={()=>send(e)}>{t('Send')}</Button><Button onClick={()=>void confirm({title:t('Delete this draft?'),body:e.subject,action:t('Delete')}).then(ok=>{if(ok)void act(async()=>{await ask({do:'delete_email',id:e.id});changed()})})}>{t('Delete')}</Button></div>)}</div>}
  <div className="dz-row"><Button icon="plus" onClick={()=>setOpen('write')}>{t('New draft')}</Button><Button onClick={()=>setOpen('allow')}>{t('Allow certain emails in advance')}</Button></div>
  {rules.map(g=><p className="dz-grant" key={g.id}><span>{t('May be sent without asking: to {names}, subject beginning “{text}”, {n} more, until {time}.',{names:g.scope.to.join(', '),text:g.scope.subject_start,n:g.uses-g.used,time:date(g.until_ms)})}</span><Button onClick={()=>void act(async()=>{await ask({do:'revoke',id:g.id});changed()})}>{t('Withdraw')}</Button></p>)}
  {sent.length>0&&<details className="dz-past"><summary>{t('Simulated outbox')} ({sent.length})</summary>{sent.map(e=><details className="dz-change" key={e.id}><summary><strong><bdi>{e.subject}</bdi></strong> <small><bdi dir="ltr">{e.recipients.join(', ')}</bdi> · {date(e.sent_ms??e.updated_ms)}</small></summary><pre className="dz-letter" dir="auto">{e.body}</pre></details>)}</details>}
  {open==='allow'?<Allow p={p} close={()=>setOpen(null)} done={changed}/>:open&&<Write p={p} e={open==='write'?null:open} close={()=>setOpen(null)} done={changed}/>}
 </section>;
}
