import React,{useEffect,useState} from 'react';
import type {Project} from './api';
import {date,explain,t} from './i18n';
import {work} from './ProjectTools';
import {Button,Dialog,Failed,Field,Icon,useAct,useApp,useLoad} from './ui';

type Head={uid:number;name:string;from:string|null;answer_to:string|null;elsewhere:boolean;subject:string;at_ms:number|null;seen:boolean;answered:boolean;many:boolean};
type Whole=Head&{text:string;files:string[];cut:boolean};
type Sum={uid:number;about:string;wants:string;reply:boolean};
type Job={running?:number;what?:string;error?:string;result?:{valid?:number;model?:string;mails?:Sum[];draft?:string;elsewhere?:boolean}}|null;
type Page={valid:number;mails:Head[];more:number};

/** The owner's Gmail, for looking only. Mails stay in this window and are gone when it closes. */
export function Inbox({p,changed}:{p:Project;changed:()=>void}){
 const {go,status,version}=useApp(),act=useAct(),state=useLoad(()=>work<{on:boolean;user:string|null;job:Job;most:number}>({do:'inbox_state',project_id:p.id}),[p.id,version]),s=state.data,again=state.reload;
 const [page,setPage]=useState<Page|null>(null),[unread,setUnread]=useState(true),[busy,setBusy]=useState(false),[open,setOpen]=useState<Whole|null>(null),[wish,setWish]=useState(''),running=!!s?.job?.running,draft=s?.job?.result?.draft;
 useEffect(()=>{if(!running)return;const n=setInterval(again,1500);return()=>clearInterval(n)},[running]);// eslint-disable-line react-hooks/exhaustive-deps
 useEffect(()=>{if(draft)changed()},[draft]);// eslint-disable-line react-hooks/exhaustive-deps
 const run=async(f:()=>Promise<unknown>)=>{setBusy(true);const ok=await act(async()=>{await f();return true});setBusy(false);again();return ok};
 const fetch=(only:boolean)=>run(async()=>{setUnread(only);setPage(await work<Page>({do:'inbox',unread:only}))});
 const sums=page&&s?.job?.result?.valid===page.valid?s.job.result.mails??[]:[],sum=(uid:number)=>sums.find(x=>x.uid===uid),next=page?.mails.filter(m=>!sum(m.uid)).slice(0,s?.most??10)??[];
 return <section className="dz-inbox"><h3>{t('Received emails')}</h3>
  {state.error&&<Failed text={state.error} retry={again}/>}
  {s&&(!s.on?<p className="dz-muted">{t('Reading your emails is switched off.')} <button type="button" className="dz-link" onClick={()=>go({view:'security'})}>{t('Open the permissions')}</button></p>:!s.user?<p className="dz-muted">{t('Connect your Gmail account above to see your emails here.')}</p>:<>
   <p className="dz-muted">{t('Your mailbox is only looked at: nothing is deleted, moved or marked as read. Emails are not stored here. Only a model on this computer reads them, never a cloud AI.')}</p>
   <div className="dz-row"><Button icon="retry" disabled={busy||!!status.blocked} onClick={()=>void fetch(true)}>{busy?t('Reading the mailbox…'):t('Show unread emails')}</Button><Button disabled={busy||!!status.blocked} onClick={()=>void fetch(false)}>{t('Show the newest emails')}</Button>
    {!!page?.mails.length&&<Button icon="spark" disabled={busy||running||!next.length||!!status.blocked} title={next.length?undefined:t('All of them are summed up.')} onClick={()=>void run(()=>work({do:'inbox_sum',project_id:p.id,valid:page.valid,uids:next.map(m=>m.uid)}))}>{t('Sum up {n} emails',{n:next.length})}</Button>}{!!sums.length&&<Button disabled={running} onClick={()=>void run(()=>work({do:'inbox_forget',project_id:p.id}))}>{t('Delete the summaries')}</Button>}</div>
   {running&&<p role="status" className="dz-ok"><Icon name="retry"/><span>{s.job?.what==='reply'?t('A local model is writing the answer. This can take minutes on a slow computer.'):t('A local model is reading the emails. This can take minutes on a slow computer.')}</span></p>}
   {s.job?.error&&<p className="dz-warn"><Icon name="alert"/><span>{explain(s.job.error)}</span></p>}
   {draft&&<p className="dz-ok"><Icon name="check"/><span>{t('The answer is ready below as a draft. Read it, change it, and send it when it is right.')}{s.job?.result?.elsewhere&&` ${t('This email wants answers at another address than the one it came from. Check it.')}`}</span></p>}
   {page&&!page.mails.length&&<p className="dz-muted">{unread?t('No unread emails in the last 30 days.'):t('The mailbox is empty.')}</p>}
   {!!page?.mails.length&&<div className="dz-list">{page.mails.map(m=>{const x=sum(m.uid);return <button type="button" className="dz-list-row" key={m.uid} disabled={busy} onClick={()=>void run(async()=>{setWish('');setOpen(await work<Whole>({do:'inbox_mail',valid:page.valid,uid:m.uid}))})}><Icon name={x?.reply?'edit':'file'}/><span><strong dir="auto">{m.subject||t('No subject')}</strong><small><bdi>{m.name}</bdi>{m.at_ms&&` · ${date(m.at_ms)}`}{!m.seen&&` · ${t('unread')}`}{m.answered&&` · ${t('answered')}`}{m.many&&` · ${t('sent to many')}`}</small>{x&&<small dir="auto">{x.about||t('The model could not sum this up.')}{x.wants&&<> <strong>{x.wants}</strong></>}</small>}{x?.reply&&<small>{t('Someone may be waiting for an answer.')}</small>}</span></button>})}</div>}
   {!!page?.more&&<p className="dz-muted">{t('{n} older ones are not shown.',{n:page.more})}</p>}
   {!!sums.length&&<p className="dz-muted">{t('Written by a local model. It can be wrong: open an email before you act on it.')}</p>}</>)}
  {open&&page&&<Dialog wide title={open.subject||t('No subject')} onClose={()=>setOpen(null)}><dl className="dz-facts"><div><dt>{t('From')}</dt><dd><bdi>{open.name}</bdi>{open.from&&open.from!==open.name&&<> · <bdi dir="ltr">{open.from}</bdi></>}</dd></div>{open.elsewhere&&<div><dt>{t('Wants answers at')}</dt><dd dir="ltr">{open.answer_to}</dd></div>}{open.at_ms&&<div><dt>{t('Received')}</dt><dd>{date(open.at_ms)}</dd></div>}{!!open.files.length&&<div><dt>{t('Files')}</dt><dd><bdi dir="ltr">{open.files.join(', ')}</bdi></dd></div>}</dl>
   <pre className="dz-letter" dir="auto">{open.text||t('This email has no text.')}</pre>{open.cut&&<p className="dz-muted">{t('Only the beginning is shown.')}</p>}{!!open.files.length&&<p className="dz-muted">{t('Files are not opened here. Open them in Gmail if you trust the sender.')}</p>}
   {open.answer_to&&<form onSubmit={e=>{e.preventDefault();void run(()=>work({do:'inbox_reply',project_id:p.id,valid:page.valid,uid:open.uid,wish})).then(ok=>{if(ok)setOpen(null)})}}><Field label={t('What should the answer say?')} hint={t('A few words are enough. A local model writes a draft; nothing is sent.')}><textarea className="dz-input" name="inbox-wish" rows={3} dir="auto" maxLength={1500} value={wish} onChange={e=>setWish(e.target.value)}/></Field>
    <footer className="dz-actions"><Button onClick={()=>setOpen(null)}>{t('Close')}</Button><Button kind="primary" type="submit" disabled={busy||running||!wish.trim()||!!status.blocked}>{t('Write a draft')}</Button></footer></form>}</Dialog>}
 </section>;
}
