import React,{useState} from 'react';
import {date,explain,label,t} from './i18n';
import {bytes} from './logic';
import {ceiling,DOLLAR,dollars} from './money';
import {useChat,work,type Tool} from './ProjectTools';
import {Markdown} from './Rich';
import {Button,Dialog,Failed,Field,Icon,useAct,useApp,useLoad} from './ui';

type Gone={line:number;what:string}[];
type Task={id:string;name:string;state:'waiting'|'sending'|'local'|'done'|'failed'|'cancelled';created_ms:number;data:{text:string;files:string[];error?:string|null;cost?:number;pair?:string|null;to?:string|null;tried:{provider:string;why:string}[];answer?:{by:string;text:string;simulated:boolean;cloud?:boolean;model?:string;cut?:boolean;part?:boolean}}};
type Look={running?:number;error?:string;result?:{digest:string;model:string;words:string[];part:boolean}}|null;
export type Service={id:string;name:string;connected:boolean;model:string;models:{id:string;name:string;read:number;write:number;sees?:boolean}[]};
export type Online={limit:number;spent:number;prices_from:string;services:Service[]};
type State={on:boolean;connected:boolean;online:Online;providers:{id:string;sign_in:string;room:number;state:string}[];private:string[];out:string[];keep:string[];look:Look;tasks:Task[]};
type Preview={text:string;costs:Record<string,number>;system:string;digest:string;report:{question:Gone;files:{path:string;size:number;removed:Gone}[];refused:{path:string;why:string}[]}};
const lines=(v:string)=>v.split('\n').map(l=>l.trim()).filter(Boolean);

const paid=(x:Service)=>x.models.some(m=>m.write>0);

/** One real cloud AI: its key, its model and what it costs. */
export function Account({x,on,busy,run,blocked}:{x:Service;on:boolean;busy:boolean;run:(f:()=>Promise<unknown>)=>Promise<boolean>;blocked:boolean}){
 const {toast}=useApp(),[key,setKey]=useState(''),model=x.models.find(m=>m.id===x.model)??x.models[0];
 const connect=async()=>{const k=key;setKey('');if(await run(()=>work({do:'cloud_connect',service:x.id,key:k})))toast(t('{name} is connected.',{name:x.name}),'success')};
 const why:Record<string,string[]>={
  groq:[t('Groq has a free plan. Create a key at console.groq.com and add no payment card there; then Groq cannot charge you. DAKZO cannot see which plan you have.'),t('In Groq’s Data Controls, switch on Zero Data Retention, so that your texts are not kept there.')],
  claude:[t('Create a key at platform.claude.com. It is paid by use. The plans Max, Ultra and Team include a monthly credit for this, which you claim in the billing settings of claude.ai; the plans Free and Pro do not.'),t('Leave automatic top-up switched off there. Then no more than your credit can be spent. Anthropic normally deletes the texts within 30 days.')],
  chatgpt:[t('Create a key at platform.openai.com. It is paid by use and separate from a ChatGPT subscription.'),t('Leave automatic top-up switched off there. Then no more than your credit can be spent. OpenAI normally keeps the texts for up to 30 days.')],
  grok:[t('Create a key at console.x.ai. It is paid by use. Grok is made by xAI and has nothing to do with Groq.'),t('Leave automatic top-up and monthly invoices switched off there. xAI normally deletes the texts after 30 days, does not train with them, and does not say in which country it works on them.')],
  deepseek:[t('Create a key at platform.deepseek.com. It is paid by use, from money you pay in first. DAKZO counts with the prices of the busy hours; at other times DeepSeek takes half.'),t('DeepSeek keeps the texts in China, names no time after which it deletes them, and may use them to train its models. Send nothing there that must stay private.')],
  gemini:[t('Create a key at aistudio.google.com. With billing switched on it is paid by use. A subscription to the Gemini app does not include it.'),t('Without billing it is free, but then Google uses the texts to improve its products and people may read them. Send nothing private there unless billing is on.')]};
 return <details className="dz-account" data-service={x.id} open={x.connected||undefined}><summary>{t('Real cloud AI: {name}',{name:x.name})}</summary>
  {x.connected?<p className="dz-muted">{t('Model: {model}. The key is kept on this computer only and is never shown.',{model:model.name})}</p>:why[x.id].map(w=><p className="dz-muted" key={w}>{w}</p>)}
  {x.models.length>1&&<Field label={t('Model for {name}',{name:x.name})}><select className="dz-input" name={`cloud-model-${x.id}`} disabled={busy} value={x.model} onChange={e=>void run(()=>work({do:'cloud_model',service:x.id,model:e.target.value}))}>{x.models.map(m=><option key={m.id} value={m.id}>{t('{model}: {read} to read and {write} to write a million tokens',{model:m.name,read:dollars(m.read*1e6),write:dollars(m.write*1e6)})}</option>)}</select></Field>}
  {x.model==='grok-4.7'&&<p className="dz-muted">{t('Grok 4.7 thinks before it answers, and that cannot be limited. So DAKZO holds back the most it could possibly cost until the answer is there; usually it is far less.')}</p>}
  {x.connected?<Button disabled={busy} onClick={()=>void run(async()=>{await work({do:'cloud_disconnect',service:x.id});toast(t('{name} is disconnected and the key was deleted here.',{name:x.name}),'info')})}>{t('Disconnect')}</Button>
   :<form onSubmit={e=>{e.preventDefault();void connect()}}><Field label={t('{name} key',{name:x.name})}><input className="dz-input" name={x.id==='groq'?'cloud-key':`cloud-key-${x.id}`} type="password" autoComplete="off" spellCheck={false} dir="ltr" required maxLength={300} value={key} onChange={e=>setKey(e.target.value)}/></Field><Button type="submit" disabled={busy||!on||blocked||!key.trim()} title={on?undefined:t('Questions for a cloud AI are switched off.')}>{busy?t('Checking the key…'):t('Connect')}</Button></form>}</details>;
}

/** The monthly limit for all of them together. */
export function Spend({online,busy,run}:{online:Online;busy:boolean;run:(f:()=>Promise<unknown>)=>Promise<boolean>}){
 const {toast}=useApp(),[most,setMost]=useState<string|null>(null);
 return <form className="dz-spend" onSubmit={e=>{e.preventDefault();void run(async()=>{await work({do:'cloud_limit',dollars:Number(most??online.limit/DOLLAR)});setMost(null);toast(t('The monthly limit is saved.'),'success')})}}><h3>{t('What cloud AI may cost')}</h3>
   <p role="status">{t('This month: {spent} of {limit}',{spent:dollars(online.spent),limit:dollars(online.limit)})}</p><p className="dz-muted">{t('Before each question DAKZO counts the most it can cost, and sends nothing that could go over your limit. It knows only its own questions, with the prices of {date}; the bill of the provider counts.',{date:online.prices_from})}</p>
   <Field label={t('Monthly limit in US dollars, for all together')}><input className="dz-input" name="cloud-limit" type="number" min={0} max={1000} step={1} required dir="ltr" value={most??online.limit/DOLLAR} onChange={e=>setMost(e.target.value)}/></Field><Button type="submit" disabled={busy||most===null}>{t('Save the limit')}</Button></form>;
}

/** Questions for a cloud AI: what would leave is shown word for word before it may go. */
export function Cloud({p}:Tool){
 const {version,status,go,toast}=useApp(),act=useAct(),chat=useChat(p),state=useLoad(()=>work<State>({do:'cloud',project_id:p.id}),[p.id,version]),s=state.data;
 const [question,setQuestion]=useState(''),[files,setFiles]=useState(''),[mine,setMine]=useState<string|null>(null),[out,setOut]=useState<string|null>(null),[keep,setKeep]=useState<string|null>(null),[pick,setPick]=useState<string[]>([]),[seen,setSeen]=useState<Preview|null>(null),[busy,setBusy]=useState(false),[to,setTo]=useState<string[]>([]);
 if(!s)return state.error?<Failed text={state.error} retry={state.reload}/>:<p className="dz-muted">{t('Loading…')}</p>;
 const run=async(f:()=>Promise<unknown>)=>{setBusy(true);const ok=await act(async()=>{await f();return true});setBusy(false);state.reload();return !!ok};
 const open=s.online.services.filter(x=>x.connected),name=(id?:string|null)=>s.online.services.find(x=>x.id===id)?.name??label(`cloud_p_${id}`);
 const show=()=>void run(async()=>{setTo(open.length===1?[open[0].id]:[]);setSeen(await work<Preview>({do:'cloud_preview',project_id:p.id,question,files:lines(files)}))});
 const words=(o:string[],k:string[])=>work({do:'cloud_words',project_id:p.id,out:o,keep:k});
 // What the local model found belongs to exactly the text that is shown.
 const looked=seen&&s.look?.result?.digest===seen.digest?s.look.result:null;
 const look=()=>void run(async()=>{setPick([]);await work({do:'cloud_look',project_id:p.id,question,files:lines(files)})});
 const take=()=>void run(async()=>{await words([...s.out,...pick],s.keep);setPick([]);setSeen(await work<Preview>({do:'cloud_preview',project_id:p.id,question,files:lines(files)}))});
 const approve=()=>void run(async()=>{await work({do:'cloud_queue',project_id:p.id,question,files:lines(files),digest:seen!.digest,to});setSeen(null);setQuestion('');setFiles('');toast(t('Approved. It is sent as soon as a provider can take it.'),'success')});
 const gone=(g:Gone,where:string)=>g.map((x,i)=><li key={where+i}>{t('{where}, line {n}: {what} taken out',{where,n:x.line,what:label(`share_${x.what}`)})}</li>);
 const one=(x:Task)=><section className="dz-target dz-cloud" key={x.id} data-state={x.state} data-to={x.data.to??undefined}><strong dir="auto">{x.name}</strong><p><span className="dz-tag">{label(`cloud_${x.state}`)}</span> {x.data.to&&<span className="dz-tag">{name(x.data.to)}</span>} <small>{date(x.created_ms)}{x.data.cost?` · ${t('about {cost}',{cost:dollars(x.data.cost)})}`:''}</small></p>
   {x.data.error&&<p className="dz-warn"><Icon name="alert"/><span>{explain(x.data.error)}</span></p>}
   {x.state==='waiting'&&<><p className="dz-muted">{!s.on?t('It waits because questions for a cloud AI are switched off.'):t('It waits for a provider and is tried again every five minutes.')}</p>{!!x.data.tried.length&&<ul>{x.data.tried.map(y=><li key={y.provider}>{name(y.provider)}: {explain(y.why)}</li>)}</ul>}</>}
   {x.data.answer&&<details open={x.data.answer.simulated===false}><summary>{x.data.answer.cloud?t('Answer of {name} (cloud)',{name:`${name(x.data.answer.by)}${x.data.answer.model?`, ${x.data.answer.model}`:''}`}):x.data.answer.simulated?t('Simulated answer of {name}',{name:label(`cloud_p_${x.data.answer.by}`)}):t('Answer of the local model {name}',{name:x.data.answer.by})}</summary><Markdown text={x.data.answer.text}/>{(x.data.answer.cut||x.data.answer.part)&&<p className="dz-muted">{t('Not complete: the text was too long.')}</p>}</details>}
   <details><summary>{t('The approved text')} · {bytes(new TextEncoder().encode(x.data.text).length)}</summary><pre dir="auto">{x.data.text}</pre></details>
   <div className="dz-actions">{x.data.answer&&<Button onClick={()=>chat(x.data.answer!.text)}>{t('Continue in a chat')}</Button>}{x.state==='waiting'&&<Button onClick={()=>void run(()=>work({do:'cloud_cancel',id:x.id}))}>{t('Do not send')}</Button>}
    {['waiting','failed','cancelled'].includes(x.state)&&<Button disabled={busy||!!status.blocked} onClick={()=>void run(()=>work({do:'cloud_here',id:x.id}))}>{t('Answer with a local model')}</Button>}{['done','failed','cancelled'].includes(x.state)&&<Button kind="ghost" icon="trash" label={t('Delete')} onClick={()=>void run(()=>work({do:'cloud_forget',id:x.id}))}/>}</div></section>;
 return <>{s.connected?<p className="dz-warn"><Icon name="globe"/><span>{t('Connected: {names}. Texts you approve here really leave this computer and go to the companies you choose.',{names:open.map(x=>x.name).join(', ')})}</span></p>
  :<p className="dz-warn"><Icon name="alert"/><span>{t('Everything here is simulated. No cloud AI is connected, nothing leaves this computer, and the answers are placeholders.')}</span></p>}
  {s.online.services.map(x=><Account key={x.id} x={x} on={s.on} busy={busy} run={run} blocked={!!status.blocked}/>)}
  <Spend online={s.online} busy={busy} run={run}/>
  {!s.on&&<p className="dz-muted">{t('Questions for a cloud AI are switched off.')} <button type="button" className="dz-link" onClick={()=>go({view:'security'})}>{t('Open the permissions')}</button></p>}
  <h3>{t('Ask a question')}</h3><p className="dz-muted">{t('Only the question and the files you name would go. Chats, memory and other files are never taken along. Local work goes on while a question waits.')}</p>
  <form onSubmit={e=>{e.preventDefault();show()}}><Field label={t('Question')}><textarea className="dz-input" name="cloud-question" required rows={3} maxLength={20000} dir="auto" value={question} onChange={e=>setQuestion(e.target.value)}/></Field>
   <Field label={t('Code files, one per line')}><textarea className="dz-input" name="cloud-files" rows={3} dir="ltr" placeholder="src/cart.js" value={files} onChange={e=>setFiles(e.target.value)}/></Field>
   <div className="dz-actions"><Button kind="primary" type="submit" disabled={busy||!question.trim()}>{t('Show what would leave')}</Button></div></form>
  <details><summary>{t('What always stays here')}</summary><p className="dz-muted">{t('Files with credentials, tables, office files, PDFs, mail, databases and folders such as customers, invoices or contracts never go. Add your own files and folders, one per line.')}</p>
   <Field label={t('Private files and folders')}><textarea className="dz-input" name="cloud-private" rows={3} dir="ltr" value={mine??s.private.join('\n')} onChange={e=>setMine(e.target.value)}/></Field><Button disabled={busy||mine===null} onClick={()=>void run(async()=>{await work({do:'cloud_private',project_id:p.id,paths:lines(mine??'')});setMine(null)})}>{t('Save')}</Button>
   <p className="dz-muted">{t('Names, companies, addresses, telephone numbers, birth dates and identity numbers are replaced by a mark where DAKZO recognises them. It misses some and sometimes takes a harmless word. Correct it here, one entry per line.')}</p>
   <Field label={t('Always take out')}><textarea className="dz-input" name="cloud-out" rows={3} dir="auto" value={out??s.out.join('\n')} onChange={e=>setOut(e.target.value)}/></Field>
   <Field label={t('May stay')}><textarea className="dz-input" name="cloud-keep" rows={3} dir="auto" value={keep??s.keep.join('\n')} onChange={e=>setKeep(e.target.value)}/></Field>
   <Button disabled={busy||(out===null&&keep===null)} onClick={()=>void run(async()=>{await words(lines(out??s.out.join('\n')),lines(keep??s.keep.join('\n')));setOut(null);setKeep(null)})}>{t('Save the words')}</Button></details>
  <h3>{t('Questions')}</h3>{!s.tasks.length&&<p className="dz-muted">{t('No question yet.')}</p>}
  {s.tasks.map((x,i)=>{const pair=x.data.pair,both=pair?s.tasks.filter(y=>y.data.pair===pair):[x];
   if(pair&&s.tasks.findIndex(y=>y.data.pair===pair)!==i)return null;
   return both.length>1?<div className="dz-pair" key={pair} role="group" aria-label={t('The same question to several')}>{[...both].reverse().map(one)}</div>:one(x)})}

  {!s.connected&&<><h3>{t('Simulated providers')}</h3><p className="dz-muted">{t('Each speaks the format of a real kind of service, so that one can be exchanged for another. Try out how waiting works.')}</p>
  <div className="dz-list">{s.providers.map(x=><div className="dz-list-row" key={x.id}><Icon name="plug"/><span><strong>{label(`cloud_p_${x.id}`)}</strong><small>{t('Would sign in with a key you create there ({header}). No key is stored.',{header:x.sign_in})}</small></span><select className="dz-input" name={`cloud-${x.id}`} aria-label={t('How {name} behaves',{name:label(`cloud_p_${x.id}`)})} value={x.state} onChange={e=>void run(()=>work({do:'cloud_simulate',provider:x.id,state:e.target.value}))}>{['ready','limit','down','key'].map(k=><option key={k} value={k}>{label(`cloud_s_${k}`)}</option>)}</select></div>)}</div></>}
  {seen&&<Dialog title={t('This and nothing else would leave')} onClose={()=>setSeen(null)} wide>
   {!!seen.report.refused.length&&<><p className="dz-warn"><Icon name="alert"/><span>{t('These files stay here:')}</span></p><ul>{seen.report.refused.map(r=><li key={r.path}><bdi dir="ltr">{r.path}</bdi>: {explain(r.why)}</li>)}</ul></>}
   <ul>{gone(seen.report.question,t('Question'))}{seen.report.files.flatMap(f=>gone(f.removed,f.path))}</ul>
   <p className="dz-muted">{t('Files: {n}. Size: {size}. The search for private data can miss something, so please read the text.',{n:seen.report.files.length,size:bytes(new TextEncoder().encode(seen.text).length)})}</p>
   <div className="dz-look"><Button disabled={busy||!!status.blocked||!!s.look?.running} onClick={look}>{s.look?.running?t('A local model is reading the text…'):t('Let a local model look for more')}</Button>
    {s.look?.error&&<p className="dz-warn"><Icon name="alert"/><span>{explain(s.look.error)}</span></p>}
    {looked&&<div role="status">{looked.words.length?<><p>{t('{model} also found these. Choose what goes out; it can be wrong.',{model:looked.model})}</p>
     {looked.words.map(w=><label className="dz-check" key={w}><input type="checkbox" checked={pick.includes(w)} onChange={e=>setPick(e.target.checked?[...pick,w]:pick.filter(x=>x!==w))}/> <bdi>{w}</bdi></label>)}
     <Button disabled={busy||!pick.length} onClick={take}>{t('Take these out')}</Button></>:<p>{t('{model} found nothing more. That is no proof.',{model:looked.model})}</p>}{looked.part&&<p className="dz-muted">{t('It read only the first part, because the text is long.')}</p>}</div>}</div>
   <pre dir="auto" className="dz-letter" data-focus tabIndex={0} aria-label={t('The exact text')}>{seen.text}</pre><p className="dz-muted">{t('Before it stands this instruction:')} <bdi>{seen.system}</bdi></p>{open.length?<fieldset className="dz-to"><legend>{t('Who gets this text?')}</legend>{open.map(x=><label className="dz-check" key={x.id}><input type="checkbox" name={`cloud-to-${x.id}`} checked={to.includes(x.id)} onChange={e=>setTo(e.target.checked?[...to,x.id]:to.filter(y=>y!==x.id))}/> <span>{x.name} · {x.models.find(m=>m.id===x.model)?.name}{paid(x)&&<> · {t('at most {cost}',{cost:ceiling(seen.costs[x.id]??0)})}</>}{x.id==='deepseek'&&<strong> · {t('It is kept in China and may be used for training.')}</strong>}</span></label>)}</fieldset>:<p><strong>{t('It goes to: nobody. The answer is simulated.')}</strong></p>}
   <footer className="dz-actions"><Button onClick={()=>setSeen(null)}>{t('Cancel')}</Button><Button kind="primary" disabled={busy||!s.on||!!status.blocked||(!!open.length&&!to.length)} title={!s.on?t('Questions for a cloud AI are switched off.'):open.length&&!to.length?t('Choose who gets the text.'):undefined} onClick={approve}>{t('Approve exactly this text')}</Button></footer></Dialog>}
 </>;
}
