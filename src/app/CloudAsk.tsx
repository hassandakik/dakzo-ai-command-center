import React,{useEffect,useState} from 'react';
import type {Run} from './api';
import {date,explain,label,t} from './i18n';
import {ceiling,dollars} from './money';
import {work} from './ProjectTools';
import {Markdown} from './Rich';
import {Button,Dialog,Failed,Field,Icon,useAct,useApp,useLoad} from './ui';
import {errorCode} from './api';
import type {Online} from './Cloud';
import {smaller,type Small} from './picture';
import {call} from './api';
import type {Advice} from './cloud-offer';

export type Accounts={on:boolean;connected:boolean;online:Online;month:string;near:boolean;wide?:number;on_way?:number;advice?:boolean;by_service:Cost[];by_project:{project_id:string;name?:string|null;cost:number;services:Cost[]}[];months:{month:string;cost:number}[]};
type Cost={id:string;name:string;cost:number};
export type Shown={text:string;digest:string;system:string;to:string;name:string;model:string;most:number;spent:number;limit:number;report:{earlier?:number;left_out?:number;held:{what:string;level:string;count:number}[];removed:string[];files?:string[];facts?:string[];refused?:{path:string;why:string}[]}};
export const CLOUD='cloud:',TRIAL='simulated';
export const useAccounts=()=>{const {version}=useApp();return useLoad(()=>work<Accounts>({do:'cloud_accounts'}),[version])};
export const cloudName=(a:Accounts|undefined,id:string)=>id===TRIAL?t('Simulated cloud AI'):a?.online.services.find(s=>s.id===id)?.name??id;

/** One text for one cloud AI: shown word for word, with its price, before it may go. */
export function CloudAsk({title,accounts,first,history,files,load,send,close,again='',lead,extra,blind,here,ready=true,label:act_}:{title:string;accounts:Accounts;first?:string;history:boolean;files?:number;load:(to:string,history:boolean)=>Promise<Shown>;send:(to:string,history:boolean,digest:string)=>Promise<unknown>;close:(sent:boolean)=>void;/** Changes when something else in the question changed, so that it is shown anew. */again?:string;lead?:React.ReactNode;extra?:React.ReactNode;/** A picture goes along, so only an AI that sees can take it. */blind?:boolean;here?:()=>void;ready?:boolean;label?:string}){
 const {go}=useApp(),act=useAct(),open=accounts.online.services.filter(s=>s.connected);
 const [to,setTo]=useState(accounts.connected?(open.some(s=>s.id===first)?first!:open.length===1?open[0].id:''):TRIAL),[with_,setWith]=useState(true),[seen,setSeen]=useState<Shown|null>(null),[error,setError]=useState(''),[busy,setBusy]=useState(false);
 useEffect(()=>{
  let here=true;setSeen(null);setError('');
  if(to&&ready)void load(to,with_).then(v=>{if(here)setSeen(v)},e=>{if(here)setError(explain(errorCode(e)))});
  return()=>{here=false};
 },[to,with_,again,ready]);
 const approve=async()=>{if(!seen)return;setBusy(true);const ok=await act(async()=>{await send(to,with_,seen.digest);return true});setBusy(false);if(ok)close(true)};
 const over=!!seen&&seen.most>0&&seen.spent+seen.most>seen.limit;
 return <Dialog wide title={title} onClose={()=>close(false)}>
  {!accounts.on&&<p className="dz-warn"><Icon name="alert"/><span>{t('Questions for a cloud AI are switched off.')} <button type="button" className="dz-link" onClick={()=>{close(false);go({view:'security'})}}>{t('Open the permissions')}</button></span></p>}
  {!accounts.connected&&<p className="dz-warn"><Icon name="alert"/><span>{t('No cloud AI is connected. You can try how it works: the answer is simulated and nothing leaves this computer.')} <button type="button" className="dz-link" onClick={()=>{close(false);go({view:'connections'})}}>{t('Connect a cloud AI')}</button></span></p>}
  {lead}
  {accounts.connected&&<Field label={t('Who gets this text?')}><select className="dz-input" name="cloud-ask-to" value={to} onChange={e=>setTo(e.target.value)}><option value="" disabled>{t('Choose…')}</option>{open.map(s=>{const m=s.models.find(m=>m.id===s.model),no=!!blind&&!m?.sees;return <option key={s.id} value={s.id} disabled={no}>{s.name} · {m?.name}{no?` · ${t('cannot see pictures')}`:''}</option>})}</select></Field>}
  {history&&<label className="dz-check"><input type="checkbox" name="cloud-ask-history" checked={with_} onChange={e=>setWith(e.target.checked)}/> <span>{t('Send the earlier messages of this chat too, so that it understands the question')}</span></label>}
  {extra}
  {error&&<p className="dz-warn" role="alert"><Icon name="alert"/><span>{error}</span></p>}
  {to&&!seen&&!error&&<p className="dz-muted" role="status">{t('Loading…')}</p>}
  {seen&&<>
   {!!seen.report.removed.length&&<p className="dz-muted">{t('Taken out: {what}',{what:seen.report.removed.map(w=>label(`share_${w}`)).join(', ')})}</p>}
   {seen.report.held.map(h=><p className="dz-warn" key={h.what+h.level}><Icon name="shield"/><span>{t('{n} message(s) stay here because of their data level.',{n:h.count})}</span></p>)}
   {!!seen.report.left_out&&<p className="dz-muted">{t('The oldest {n} message(s) do not fit and stay here.',{n:seen.report.left_out})}</p>}
   {seen.report.refused?.map(f=><p className="dz-warn" key={f.path}><Icon name="shield"/><span><bdi dir="ltr">{f.path}</bdi>: {explain(f.why)}</span></p>)}
   {!!seen.report.facts?.length&&<p className="dz-warn" data-facts><Icon name="alert"/><span>{t('Your message tells something private: {what}. It goes along, because you wrote it for this question.',{what:seen.report.facts.map(f=>`“${f}”`).join(', ')})}</span></p>}
   {!!files&&<p className="dz-warn"><Icon name="alert"/><span>{t('{n} attached file(s) stay on this computer. Only text and the pictures shown here go to a cloud AI.',{n:files})}</span></p>}
   <h3>{t('This and nothing else would leave')}</h3>
   <pre dir="auto" className="dz-letter" data-focus tabIndex={0} aria-label={t('The exact text')}>{seen.text}</pre>
   <p className="dz-muted">{t('Before it stands this instruction:')} <bdi>{seen.system}</bdi></p>
   {to!==TRIAL&&<p className={over?'dz-warn':'dz-muted'} data-cost><span>{seen.most?t('It costs at most {most}, usually far less. This month: {spent} of {limit}.',{most:ceiling(seen.most),spent:dollars(seen.spent),limit:dollars(seen.limit)}):t('This model is free of charge on the free plan of {name}.',{name:seen.name})}{over&&` ${explain('CLOUD_BUDGET')}`}</span></p>}
   {to==='deepseek'&&<p className="dz-warn"><Icon name="alert"/><span>{t('It is kept in China and may be used for training.')}</span></p>}
   {to==='gemini'&&<p className="dz-muted">{t('Without billing it is free, but then Google uses the texts to improve its products and people may read them. Send nothing private there unless billing is on.')}</p>}
   <p className="dz-muted">{t('The search for private data can miss something, so please read the text.')}</p></>}
  <div className="dz-actions"><Button onClick={()=>close(false)}>{t('Cancel')}</Button>{here&&<Button onClick={here}>{t('Answer on this computer')}</Button>}<Button kind="primary" icon="send" disabled={!seen||busy||over} onClick={()=>void approve()}>{to===TRIAL?t('Try it out'):act_&&seen?act_:seen?t('Approve and send to {name}',{name:seen.name}):t('Approve and send')}</Button></div>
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
export type ChatAsk={text:string;attachments:string[];editOf:string|null;again:string|null;history:boolean;first?:string;/** Its work changes files, so the cloud AI may suggest changes. */change?:boolean;pictures?:string[];advice?:Advice;done:(sent:boolean|'here')=>void};
/** The same dialog for a message of a chat. */
export function ChatCloud({id,project,q,accounts,sent}:{id:string|null;project:string;q:ChatAsk;accounts:Accounts;sent:(conversation:string)=>Promise<void>}){
 const act=useAct(),canChange=!!project&&!q.again;
 const [change,setChange]=useState(canChange&&!!(q.advice?.change??q.change)),[files,setFiles]=useState<string|null>(null),[asked,setAsked]=useState(''),[pictures,setPictures]=useState<Small[]>([]),[ready,setReady]=useState(!q.pictures?.length),[lost,setLost]=useState(0);
 const [model,setModel]=useState(q.advice?{to:q.advice.to,id:q.advice.model}:null);
 const list=(files??'').split('\n').map(f=>f.trim()).filter(Boolean);
 useEffect(()=>{if(!q.pictures?.length)return;let here=true;void Promise.all(q.pictures.slice(0,3).map(p=>call<{data_url?:string;name:string}>('attachment',{id:p}).then(f=>f.data_url?smaller(f.data_url,f.name):null).catch(()=>null))).then(all=>{if(!here)return;const ok=all.filter((x):x is Small=>!!x);setPictures(ok);setLost(q.pictures!.length-ok.length);setReady(true)});return()=>{here=false}},[]);
 useEffect(()=>{if(!change||files!==null)return;let here=true;void act(()=>work<{files:string[]}>({do:'cloud_change_files',project_id:project,text:q.text})).then(r=>{if(!here)return;const f=(r?.files??[]).join('\n');setFiles(f);setAsked(f)});return()=>{here=false}},[change]);
 const ask=(to:string,history:boolean)=>({conversation_id:id,project_id:id?null:project||null,text:q.text,edit_of:q.editOf,again:q.again,to,history,model:model&&model.to===to?model.id:null,pictures:pictures.map(p=>p.data),change:change?asked.split('\n').map(f=>f.trim()).filter(Boolean):null});
 const why=q.advice&&{hard:t('This looks like hard work. The AI on this computer is small and may not manage it well.'),none:t('There is no AI model on this computer yet that could answer.'),poor:t('The AI on this computer did poorly with this kind of work lately.'),picture:t('No AI model on this computer can see pictures.')}[q.advice.why];
 const lead=q.advice&&<div className="dz-advice" data-advice={q.advice.why}><p><Icon name="spark"/><span>{why} {t('Suggested: {name}. It is the cheapest connected cloud AI that should manage this. You decide.',{name:`${q.advice.name}, ${q.advice.model_name}`})}</span></p>{model&&<p className="dz-muted">{t('Only this question goes to {model}. Your usual choice for {name} stays.',{model:q.advice.model_name,name:q.advice.name})} <button type="button" className="dz-link" onClick={()=>setModel(null)}>{t('Use my usual model instead')}</button></p>}</div>;
 const extra=<>
  {canChange&&<label className="dz-check"><input type="checkbox" name="cloud-ask-change" checked={change} onChange={e=>setChange(e.target.checked)}/> <span>{t('It may suggest changes to files of this project. You see and approve each one before it is made.')}</span></label>}
  {change&&<div className="dz-cloud-files"><Field label={t('Files it may see, one per line')} hint={t('It sees nothing else of the project, except the names of other files.')}><textarea className="dz-input" name="cloud-ask-files" rows={3} dir="ltr" value={files??''} onChange={e=>setFiles(e.target.value)}/></Field><Button disabled={files===null||files===asked} onClick={()=>setAsked(files??'')}>{t('Show the new text')}</Button></div>}
  {!!pictures.length&&<div className="dz-cloud-pictures"><p className="dz-warn"><Icon name="alert"/><span>{t('These pictures go along exactly as you see them, made smaller and without place, time or camera. DAKZO cannot find private things in a picture: look at each one.')}</span></p><ul>{pictures.map((p,n)=><li key={n}><img src={`data:image/jpeg;base64,${p.data}`} alt={t('Picture that would leave: {name}',{name:p.name})}/><Button icon="x" onClick={()=>setPictures(pictures.filter((_,i)=>i!==n))}>{t('Leave {name} here',{name:p.name})}</Button></li>)}</ul></div>}
  {lost>0&&<p className="dz-muted">{t('{n} picture(s) stay here: they could not be read, or there are more than three.',{n:lost})}</p>}</>;
 return <CloudAsk title={change?t('Let a cloud AI suggest changes'):t('Ask a cloud AI')} accounts={accounts} first={q.advice?.to??q.first} history={q.history} files={q.attachments.length-pictures.length} blind={pictures.length>0} lead={lead} extra={extra} ready={ready&&(!change||files!==null)&&(!change||files===asked)} again={JSON.stringify([change,change?asked:'',pictures.map(p=>p.data.length),model?.id])} here={q.advice?()=>q.done('here'):undefined} load={(to,history)=>work<Shown>({do:'cloud_chat_preview',ask:ask(to,history)})} send={async(to,history,digest)=>{const r=await work<{conversation_id:string}>({do:'cloud_chat_send',ask:ask(to,history),digest,attachments:q.attachments});await sent(r.conversation_id)}} close={ok=>q.done(ok)}/>;
}
