import React,{useEffect,useState} from 'react';
import type {Run} from './api';
import {date,explain,label,t} from './i18n';
import {ceiling,dollars} from './money';
import {work} from './ProjectTools';
import {Markdown} from './Rich';
import {Button,Dialog,Failed,Field,Icon,useAct,useApp,useLoad} from './ui';
import {errorCode} from './api';
import type {Online} from './Cloud';

export type Accounts={on:boolean;connected:boolean;online:Online;month:string;near:boolean;by_service:Cost[];by_project:{project_id:string;name?:string|null;cost:number;services:Cost[]}[];months:{month:string;cost:number}[]};
type Cost={id:string;name:string;cost:number};
type Shown={text:string;digest:string;system:string;to:string;name:string;model:string;most:number;spent:number;limit:number;report:{earlier?:number;left_out?:number;held:{what:string;level:string;count:number}[];removed:string[];files?:string[];refused?:{path:string;why:string}[]}};
export const CLOUD='cloud:',TRIAL='simulated';
export const useAccounts=()=>{const {version}=useApp();return useLoad(()=>work<Accounts>({do:'cloud_accounts'}),[version])};
export const cloudName=(a:Accounts|undefined,id:string)=>id===TRIAL?t('Simulated cloud AI'):a?.online.services.find(s=>s.id===id)?.name??id;

/** One text for one cloud AI: shown word for word, with its price, before it may go. */
export function CloudAsk({title,accounts,first,history,files,load,send,close}:{title:string;accounts:Accounts;first?:string;history:boolean;files?:number;load:(to:string,history:boolean)=>Promise<Shown>;send:(to:string,history:boolean,digest:string)=>Promise<unknown>;close:(sent:boolean)=>void}){
 const {go}=useApp(),act=useAct(),open=accounts.online.services.filter(s=>s.connected);
 const [to,setTo]=useState(accounts.connected?(open.some(s=>s.id===first)?first!:open.length===1?open[0].id:''):TRIAL),[with_,setWith]=useState(true),[seen,setSeen]=useState<Shown|null>(null),[error,setError]=useState(''),[busy,setBusy]=useState(false);
 useEffect(()=>{
  let here=true;setSeen(null);setError('');
  if(to)void load(to,with_).then(v=>{if(here)setSeen(v)},e=>{if(here)setError(explain(errorCode(e)))});
  return()=>{here=false};
 },[to,with_]);
 const approve=async()=>{if(!seen)return;setBusy(true);const ok=await act(async()=>{await send(to,with_,seen.digest);return true});setBusy(false);if(ok)close(true)};
 const over=!!seen&&seen.most>0&&seen.spent+seen.most>seen.limit;
 return <Dialog wide title={title} onClose={()=>close(false)}>
  {!accounts.on&&<p className="dz-warn"><Icon name="alert"/><span>{t('Questions for a cloud AI are switched off.')} <button type="button" className="dz-link" onClick={()=>{close(false);go({view:'security'})}}>{t('Open the permissions')}</button></span></p>}
  {!accounts.connected&&<p className="dz-warn"><Icon name="alert"/><span>{t('No cloud AI is connected. You can try how it works: the answer is simulated and nothing leaves this computer.')} <button type="button" className="dz-link" onClick={()=>{close(false);go({view:'connections'})}}>{t('Connect a cloud AI')}</button></span></p>}
  {accounts.connected&&<Field label={t('Who gets this text?')}><select className="dz-input" name="cloud-ask-to" value={to} onChange={e=>setTo(e.target.value)}><option value="" disabled>{t('Choose…')}</option>{open.map(s=><option key={s.id} value={s.id}>{s.name} · {s.models.find(m=>m.id===s.model)?.name}</option>)}</select></Field>}
  {history&&<label className="dz-check"><input type="checkbox" name="cloud-ask-history" checked={with_} onChange={e=>setWith(e.target.checked)}/> <span>{t('Send the earlier messages of this chat too, so that it understands the question')}</span></label>}
  {error&&<p className="dz-warn" role="alert"><Icon name="alert"/><span>{error}</span></p>}
  {to&&!seen&&!error&&<p className="dz-muted" role="status">{t('Loading…')}</p>}
  {seen&&<>
   {!!seen.report.removed.length&&<p className="dz-muted">{t('Taken out: {what}',{what:seen.report.removed.map(w=>label(`share_${w}`)).join(', ')})}</p>}
   {seen.report.held.map(h=><p className="dz-warn" key={h.what+h.level}><Icon name="shield"/><span>{t('{n} message(s) stay here because of their data level.',{n:h.count})}</span></p>)}
   {!!seen.report.left_out&&<p className="dz-muted">{t('The oldest {n} message(s) do not fit and stay here.',{n:seen.report.left_out})}</p>}
   {seen.report.refused?.map(f=><p className="dz-warn" key={f.path}><Icon name="shield"/><span><bdi dir="ltr">{f.path}</bdi>: {explain(f.why)}</span></p>)}
   {!!files&&<p className="dz-warn"><Icon name="alert"/><span>{t('Attached files stay on this computer. Only text goes to a cloud AI.')}</span></p>}
   <h3>{t('This and nothing else would leave')}</h3>
   <pre dir="auto" className="dz-letter" data-focus tabIndex={0} aria-label={t('The exact text')}>{seen.text}</pre>
   <p className="dz-muted">{t('Before it stands this instruction:')} <bdi>{seen.system}</bdi></p>
   {to!==TRIAL&&<p className={over?'dz-warn':'dz-muted'} data-cost><span>{seen.most?t('It costs at most {most}, usually far less. This month: {spent} of {limit}.',{most:ceiling(seen.most),spent:dollars(seen.spent),limit:dollars(seen.limit)}):t('This model is free of charge on the free plan of {name}.',{name:seen.name})}{over&&` ${explain('CLOUD_BUDGET')}`}</span></p>}
   {to==='deepseek'&&<p className="dz-warn"><Icon name="alert"/><span>{t('It is kept in China and may be used for training.')}</span></p>}
   {to==='gemini'&&<p className="dz-muted">{t('Without billing it is free, but then Google uses the texts to improve its products and people may read them. Send nothing private there unless billing is on.')}</p>}
   <p className="dz-muted">{t('The search for private data can miss something, so please read the text.')}</p></>}
  <div className="dz-actions"><Button onClick={()=>close(false)}>{t('Cancel')}</Button><Button kind="primary" icon="send" disabled={!seen||busy||over} onClick={()=>void approve()}>{to===TRIAL?t('Try it out'):seen?t('Approve and send to {name}',{name:seen.name}):t('Approve and send')}</Button></div>
 </Dialog>;
}

/** What a cloud AI did in the chat: who answered, what it was given and what it cost. */
export function CloudRun({run,active,cancel}:{run:Run;active:boolean;cancel:React.ReactNode}){
 const c=run.cloud!,name=c.simulated?t('Simulated cloud AI'):c.model?`${c.name}, ${c.model}`:c.name;
 return <section className="dz-cloud-run" data-cloud={c.to} aria-label={t('Cloud AI')}><p><Icon name="globe" size={15}/><span role={active?'status':undefined}>{active?t('{name} is answering…',{name}):name}</span>{!!c.cost&&<small>{t('about {cost}',{cost:dollars(c.cost)})}</small>}{c.simulated&&<span className="dz-tag">{t('Simulated')}</span>}</p>
  {active&&<p className="dz-muted">{t('A thorough answer can take some minutes. If you cancel after the text has left, it is still paid for.')}</p>}
  {c.text&&<details><summary>{t('The approved text')}</summary><pre dir="auto">{c.text}</pre></details>}
  {c.cut&&<p className="dz-muted">{t('Not complete: the text was too long.')}</p>}
  {c.late&&<details><summary>{t('The answer that came after you cancelled')}</summary><Markdown text={c.late}/></details>}
  {active&&cancel}</section>;
}

type Opinion={id:string;state:'sending'|'done'|'failed';name:string;model:string;created_ms:number;data:{to:string;answer?:string;error?:string;cost?:number;cut?:boolean;text:string}};
/** A cloud AI's opinion on a waiting change. Advice only: the owner decides. */
export function Opinions({id}:{id:string}){
 const {status}=useApp(),accounts=useAccounts(),{version}=useApp(),all=useLoad(()=>work<Opinion[]>({do:'cloud_reviews',approval_id:id}),[id,version]);
 const [asking,setAsking]=useState(false),a=accounts.data,list=all.data??[];
 if(!a||(!a.on&&!list.length))return all.error?<Failed text={all.error} retry={all.reload}/>:null;
 return <div className="dz-review dz-opinions"><h2>{t('Second opinion of a cloud AI')}</h2>
  {list.map(o=><section key={o.id} data-state={o.state}><p><strong>{o.data.to===TRIAL?t('Simulated cloud AI'):`${o.name}, ${o.model}`}</strong> <small>{date(o.created_ms)}{o.data.cost?` · ${t('about {cost}',{cost:dollars(o.data.cost)})}`:''}</small></p>
   {o.state==='sending'&&<p role="status">{t('It is reading the change…')}</p>}{o.data.error&&<p className="dz-warn"><Icon name="alert"/><span>{explain(o.data.error)}</span></p>}{o.data.answer&&<Markdown text={o.data.answer}/>}{o.data.cut&&<p className="dz-muted">{t('Not complete: the text was too long.')}</p>}</section>)}
  {!!list.length&&<p className="dz-muted">{t('This is advice and can be wrong. It replaces no review that DAKZO requires, and you decide.')}</p>}
  {a.on&&<Button icon="globe" disabled={!!status.blocked||list.some(o=>o.state==='sending')} onClick={()=>setAsking(true)}>{list.length?t('Ask again'):t('Ask a cloud AI to check this change')}</Button>}
  {asking&&<CloudAsk title={t('Second opinion of a cloud AI')} accounts={a} history={false} load={to=>work<Shown>({do:'cloud_review_preview',approval_id:id,to})} send={async(to,_,digest)=>{await work({do:'cloud_review_send',approval_id:id,to,digest});all.reload()}} close={()=>setAsking(false)}/>}
 </div>;
}
export type ChatAsk={text:string;attachments:string[];editOf:string|null;again:string|null;history:boolean;first?:string;done:(sent:boolean)=>void};
/** The same dialog for a message of a chat. */
export function ChatCloud({id,project,q,accounts,sent}:{id:string|null;project:string;q:ChatAsk;accounts:Accounts;sent:(conversation:string)=>Promise<void>}){
 const ask=(to:string,history:boolean)=>({conversation_id:id,project_id:id?null:project||null,text:q.text,edit_of:q.editOf,again:q.again,to,history});
 return <CloudAsk title={t('Ask a cloud AI')} accounts={accounts} first={q.first} history={q.history} files={q.attachments.length} load={(to,history)=>work<Shown>({do:'cloud_chat_preview',ask:ask(to,history)})} send={async(to,history,digest)=>{const r=await work<{conversation_id:string}>({do:'cloud_chat_send',ask:ask(to,history),digest,attachments:q.attachments});await sent(r.conversation_id)}} close={q.done}/>;
}
