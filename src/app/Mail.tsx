import React,{useRef,useState} from 'react';
import type {Project} from './api';
import {date,label,t} from './i18n';
import {Gmail} from './Signins';
import {Inbox} from './Inbox';
import {ask} from './Services';
import {Button,Dialog,Failed,Field,Icon,useAct,useApp,useLoad} from './ui';

export type EmailDetail={to:string[];subject:string;body:string;looks_secret:boolean;email_id:string;from?:string;files?:MailFile[]};
type MailFile={id:string;name:string;size:number;level:string};
type Saved={id:string;name:string;size:number};
type Email={id:string;recipients:string[];subject:string;body:string;status:'draft'|'sent';updated_ms:number;sent_ms:number|null;conversation_id:string|null;files:MailFile[];sent:{real:boolean;state?:string}|null};
type Grant={id:string;kind:string;scope:{to:string[];subject_start:string};uses:number;used:number;until_ms:number};
const split=(text:string)=>text.split(/[\s,;]+/).filter(Boolean);

const size=(n:number)=>n<1024?t('{n} bytes',{n}):n<1048576?t('{n} KB',{n:Math.round(n/1024)}):t('{n} MB',{n:(n/1048576).toFixed(1)});
const read=(f:File)=>new Promise<string>((ok,no)=>{const r=new FileReader();r.onload=()=>ok(String(r.result).split(',')[1]??'');r.onerror=r.onabort=()=>no({code:'ATTACHMENT_REJECTED'});r.readAsDataURL(f)});
/** The files of an email; each can be read before it goes out. */
function Files({email,files}:{email:string;files:MailFile[]}){
 const act=useAct(),[seen,setSeen]=useState<{id:string;text?:string;data_url?:string}|null>(null);
 return <><p><strong>{t('Files that go with it')}</strong></p><div className="dz-list">{files.map(f=><div className="dz-list-row" key={f.id}><Icon name="file"/><span><strong><bdi dir="ltr">{f.name}</bdi></strong><small>{size(f.size)} · {label(`class_${f.level}`)}</small></span><Button onClick={()=>seen?.id===f.id?setSeen(null):void act(async()=>setSeen({id:f.id,...await ask<{text?:string;data_url?:string}>({do:'email_file',id:email,file:f.id})}))}>{seen?.id===f.id?t('Close'):t('Look inside')}</Button></div>)}</div>
  {seen&&(seen.data_url?<img className="dz-mail-image" src={seen.data_url} alt={files.find(f=>f.id===seen.id)?.name??''}/>:seen.text?<pre className="dz-letter" dir="auto">{seen.text}</pre>:<p className="dz-muted">{t('DAKZO cannot show what is in this file. Open the original before you approve.')}</p>)}</>;
}
/** Every word that would be sent; the approval covers exactly this. */
export function EmailApproval({d}:{d:EmailDetail}){
 return <>{d.looks_secret&&<p className="dz-grant" role="alert"><span>{t('This text looks as if it contains a password or key. Read it closely.')}</span></p>}
  {d.from?<p className="dz-warn"><Icon name="alert"/><span>{t('This is a real email. After your approval it is sent and cannot be called back.')}</span></p>:<p className="dz-muted">{t('Simulated: this reaches nobody.')}</p>}
  <dl className="dz-facts">{d.from&&<div><dt>{t('From')}</dt><dd dir="ltr">{d.from}</dd></div>}<div><dt>{t('To')}</dt><dd dir="ltr">{d.to.join(', ')}</dd></div><div><dt>{t('Subject')}</dt><dd dir="auto">{d.subject}</dd></div></dl><pre className="dz-letter" dir="auto">{d.body}</pre>{!!d.files?.length&&<Files email={d.email_id} files={d.files}/>}</>;
}
function Write({p,e,saved,close,done}:{p:Project;e:Email|null;saved:Saved[];close:()=>void;done:()=>void}){
 const act=useAct(),[to,setTo]=useState(e?.recipients.join(', ')??''),[subject,setSubject]=useState(e?.subject??''),[body,setBody]=useState(e?.body??'');
 // Files are copied when the draft is saved. If one is refused, the rest stays and the dialog too.
 const [id,setId]=useState(e?.id??null),[kept,setKept]=useState<MailFile[]>(e?.files??[]),[gone,setGone]=useState<string[]>([]),[added,setAdded]=useState<(Saved&{file?:File})[]>([]),picker=useRef<HTMLInputElement>(null);
 const add=(l:(Saved&{file?:File})[])=>setAdded(a=>[...a.filter(x=>!l.some(y=>y.name===x.name)),...l]);
 const save=()=>act(async()=>{
  const now=(await ask<{id:string}>({do:'save_email',project_id:p.id,id,to:split(to),subject,body})).id;setId(now);done();
  for(const f of gone){await ask({do:'detach_email',id:now,file:f});setGone(g=>g.filter(x=>x!==f))}
  for(const f of added){const r=await ask<{files:MailFile[]}>({do:'attach_email',id:now,name:f.name,...(f.file?{data:await read(f.file)}:{saved:f.id})});setKept(r.files);setAdded(a=>a.filter(x=>x!==f))}
  done();close();
 });
 return <Dialog wide title={e?t('Change the draft'):t('New draft')} onClose={close}>
  <Field label={t('To')} hint={t('Up to 10 plain addresses, separated by commas.')}><input className="dz-input" name="to" dir="ltr" value={to} onChange={x=>setTo(x.target.value)}/></Field>
  <Field label={t('Subject')}><input className="dz-input" name="subject" dir="auto" value={subject} onChange={x=>setSubject(x.target.value)}/></Field>
  <Field label={t('Text')}><textarea className="dz-input" name="body" dir="auto" rows={10} value={body} onChange={x=>setBody(x.target.value)}/></Field>
  <fieldset className="dz-repeat"><legend>{t('Files that go with it')}</legend>
   {(kept.length>0||added.length>0)&&<div className="dz-list">{[...kept.map(f=>({f,drop:()=>{setGone(g=>[...g,f.id]);setKept(k=>k.filter(x=>x!==f))}})),...added.map(f=>({f,drop:()=>setAdded(a=>a.filter(x=>x!==f))}))].map(({f,drop})=><div className="dz-list-row" key={f.id}><Icon name="file"/><span><strong><bdi dir="ltr">{f.name}</bdi></strong><small>{size(f.size)}</small></span><Button onClick={drop}>{t('Leave out')}</Button></div>)}</div>}
   <div className="dz-row"><input ref={picker} hidden type="file" multiple name="mail-files" onChange={x=>{add([...x.target.files??[]].map(f=>({id:`${f.name}-${f.size}-${f.lastModified}`,name:f.name,size:f.size,file:f})));x.target.value=''}}/><Button icon="plus" onClick={()=>picker.current?.click()}>{t('Add files')}</Button>
    {saved.length>0&&<select className="dz-input" name="mail-saved" aria-label={t('Add a file a chat saved')} value="" onChange={x=>{const f=saved.find(s=>s.id===x.target.value);if(f)add([f])}}><option value="">{t('Add a file a chat saved')}</option>{saved.map(s=><option key={s.id} value={s.id}>{s.name}</option>)}</select>}</div>
   <p className="dz-muted">{t('Up to 10 files, 5 MB each and 10 MB together. An email with a file always asks for your approval.')}</p></fieldset>
  <footer className="dz-actions"><Button onClick={close}>{t('Cancel')}</Button><Button kind="primary" disabled={!to.trim()||!subject.trim()||!body.trim()} onClick={()=>void save()}>{t('Save draft')}</Button></footer>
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
 const {toast,confirm,status,version}=useApp(),act=useAct(),[open,setOpen]=useState<'write'|'allow'|Email|null>(null);
 const list=useLoad(()=>ask<{emails:Email[];saved:Saved[];from:string|null;on:boolean}>({do:'emails',project_id:p.id}),[p.id,turn,version]),grants=useLoad(()=>ask<Grant[]>({do:'grants',project_id:p.id}),[p.id,turn]);
 const all=list.data?.emails??[],drafts=all.filter(e=>e.status==='draft'),out=all.filter(e=>e.status==='sent'),sent=out.filter(e=>!e.sent?.real),real=out.filter(e=>e.sent?.real),from=list.data?.from??null,rules=grants.data?.filter(g=>g.kind==='email'&&g.used<g.uses)??[];
 const send=(e:Email)=>void act(async()=>{const r=await ask<{action_id:string|null}>({do:'send_email',id:e.id});toast(r.action_id?t('Waiting for your approval'):t('Sent with your advance permission'),'success');changed()});
 return <section className="dz-mail"><h2>{t('Email')}</h2><p className="dz-muted">{from?t('The chat can write drafts. Sending needs your approval of the exact text. Approved emails are really sent through Gmail.'):t('The chat can write drafts. Sending needs your approval of the exact text. Sent emails stay in a simulated outbox and reach nobody.')}</p>
  {list.data&&<Gmail from={from} on={list.data.on} done={changed}/>}
  <Inbox p={p} changed={changed}/>
  {(list.error||grants.error)&&<Failed text={(list.error||grants.error)!} retry={()=>{list.reload();grants.reload()}}/>}
  {drafts.length>0&&<div className="dz-list">{drafts.map(e=><div className="dz-list-row" key={e.id}><Icon name="edit"/><span><strong><bdi>{e.subject}</bdi></strong><small><bdi dir="ltr">{e.recipients.join(', ')}</bdi> · {date(e.updated_ms)}{e.conversation_id&&` · ${t('written in a chat')}`}{e.files.length>0&&` · ${t('Files: {names}',{names:e.files.map(f=>f.name).join(', ')})}`}</small></span><Button onClick={()=>setOpen(e)}>{t('Edit')}</Button><Button disabled={!!status.blocked} onClick={()=>send(e)}>{t('Send')}</Button><Button onClick={()=>void confirm({title:t('Delete this draft?'),body:e.subject,action:t('Delete')}).then(ok=>{if(ok)void act(async()=>{await ask({do:'delete_email',id:e.id});changed()})})}>{t('Delete')}</Button></div>)}</div>}
  <div className="dz-row"><Button icon="plus" onClick={()=>setOpen('write')}>{t('New draft')}</Button><Button onClick={()=>setOpen('allow')}>{t('Allow certain emails in advance')}</Button></div>
  {rules.map(g=><p className="dz-grant" key={g.id}><span>{t('May be sent without asking: to {names}, subject beginning “{text}”, {n} more, until {time}.',{names:g.scope.to.join(', '),text:g.scope.subject_start,n:g.uses-g.used,time:date(g.until_ms)})}</span><Button onClick={()=>void act(async()=>{await ask({do:'revoke',id:g.id});changed()})}>{t('Withdraw')}</Button></p>)}
  {([['Really sent',real],['Simulated outbox',sent]] as const).map(([name,l])=>l.length>0&&<details className="dz-past" key={name}><summary>{name==='Really sent'?t('Really sent'):t('Simulated outbox')} ({l.length})</summary>{l.map(e=><details className="dz-change" key={e.id}><summary><strong><bdi>{e.subject}</bdi></strong> <small><bdi dir="ltr">{e.recipients.join(', ')}</bdi> · {date(e.sent_ms??e.updated_ms)}</small></summary>{e.sent?.real&&e.sent.state!=='sent'&&<p className="dz-warn"><Icon name="alert"/><span>{e.sent.state==='sending'?t('Being sent. If this stays, DAKZO was closed meanwhile: look in the Sent folder of Gmail.'):t('It is not certain that it was sent. Look in the Sent folder of Gmail before you write it again.')}</span></p>}<pre className="dz-letter" dir="auto">{e.body}</pre>{e.files.length>0&&<Files email={e.id} files={e.files}/>}</details>)}</details>)}
  {open==='allow'?<Allow p={p} close={()=>setOpen(null)} done={changed}/>:open&&<Write p={p} saved={list.data?.saved??[]} e={open==='write'?null:open} close={()=>setOpen(null)} done={changed}/>}
 </section>;
}
