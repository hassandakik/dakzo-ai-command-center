import React,{useState} from 'react';
import {date,t} from './i18n';
import {work,type Tool} from './ProjectTools';
import {Button,Failed,Field,Icon,useAct,useApp,useLoad} from './ui';

type Remote={name:string;place:string;site:string|null;fixed:string|null;allowed:boolean;moved:boolean;user:string|null;checked?:{ok:boolean;ms:number}|null};
type State={git:boolean;chosen:boolean;remotes:Remote[];known:Record<string,string[]>;author?:{name:string;email:string}|null;from_git:{name:string|null;email:string|null}};
/** Which repositories this project may use, and as whom. Git keeps the sign-ins. */
export function Accounts({p}:Tool){
 const {version}=useApp(),act=useAct(),state=useLoad(()=>work<State>({do:'accounts',project_id:p.id}),[p.id,version]),[busy,setBusy]=useState(false),[name,setName]=useState(''),[url,setUrl]=useState(''),s=state.data;
 if(!s)return state.error?<Failed text={state.error} retry={state.reload}/>:<p className="dz-muted">{t('Loading…')}</p>;
 if(!s.git)return <p className="dz-muted">{t('This folder is not a Git repository yet.')}</p>;
 const run=async(f:()=>Promise<unknown>)=>{setBusy(true);const ok=await act(async()=>{await f();return true});setBusy(false);state.reload();return !!ok};
 return <><p className="dz-muted">{t('DAKZO keeps no password and no key. It tells Git which of its saved sign-ins to use. To add an account, sign in once with Git itself.')}</p>
  {!s.chosen&&s.remotes.length>0&&<p className="dz-warn"><Icon name="alert"/><span>{t('Nothing is chosen yet: only “origin” can be used, with your approval each time. Once you allow one repository, every other one is refused.')}</span></p>}
  {!s.remotes.length&&<p className="dz-muted">{t('This project has no online repository yet.')}</p>}
  {s.remotes.map(r=><One key={r.name+(r.user??'')} r={r} known={r.site?s.known[r.site]??[]:[]} busy={busy} run={run} project={p.id}/>)}
  <details><summary>{t('Add another repository')}</summary><form className="dz-repository-new" onSubmit={e=>{e.preventDefault();void run(async()=>{await work({do:'add_remote',project_id:p.id,name,url});setName('');setUrl('')})}}><div className="dz-columns">
   <Field label={t('Short name')}><input className="dz-input" name="remote-name" dir="ltr" required maxLength={40} value={name} onChange={e=>setName(e.target.value)}/></Field>
   <Field label={t('Address')} hint={t('https or SSH, without a password in it.')}><input className="dz-input" name="remote-url" dir="ltr" required value={url} onChange={e=>setUrl(e.target.value)}/></Field></div>
   <div className="dz-actions"><Button type="submit" disabled={busy}>{t('Add')}</Button></div></form></details>
  <Author key={(s.author?.name??'')+(s.author?.email??'')} s={s} busy={busy} save={(name,email)=>void run(()=>work({do:'save_author',project_id:p.id,name,email}))}/></>;
}
function One({r,known,busy,run,project}:{r:Remote;known:string[];busy:boolean;run:(f:()=>Promise<unknown>)=>Promise<boolean>;project:string}){
 const [user,setUser]=useState(r.user??''),allow=(on:boolean)=>void run(()=>work({do:'allow_repository',project_id:project,remote:r.name,user:user.trim()||null,allow:on}));
 return <article className="dz-target dz-repository" data-remote={r.name}><h3><bdi dir="ltr">{r.name}</bdi></h3><p dir="ltr">{r.place}</p>
  <p className={r.moved?'dz-warn':'dz-muted'}>{r.moved?t('Its address changed since you allowed it. It is refused until you allow the new one.'):r.allowed?t('Allowed. Every upload still asks you.'):t('Not allowed')}{r.checked&&!r.moved&&<> · {r.checked.ok?t('Reached with this sign-in {time}',{time:date(r.checked.ms)}):t('Not reached with this sign-in {time}',{time:date(r.checked.ms)})}</>}</p>
  {r.site?r.fixed?<p className="dz-muted">{t('The address itself names the account {name}.',{name:r.fixed})}</p>:<Field label={t('Git account')} hint={known.length?t('Saved in Git: {names}',{names:known.join(', ')}):t('Empty means the one Git chooses itself.')}><input className="dz-input" name={`account-${r.name}`} dir="ltr" maxLength={100} list={`known-${r.name}`} value={user} onChange={e=>setUser(e.target.value)}/><datalist id={`known-${r.name}`}>{known.map(k=><option key={k} value={k}/>)}</datalist></Field>:<p className="dz-muted">{t('With SSH or a folder, the address decides the account.')}</p>}
  <div className="dz-actions">{r.allowed&&<Button disabled={busy} onClick={()=>void run(()=>work({do:'check_repository',project_id:project,remote:r.name}))}>{t('Try the sign-in')}</Button>}{(!r.allowed||(r.user??'')!==user.trim())&&<Button kind="primary" disabled={busy} onClick={()=>allow(true)}>{r.allowed?t('Use this account'):t('Allow')}</Button>}{(r.allowed||r.moved)&&<Button kind="ghost" disabled={busy} onClick={()=>allow(false)}>{t('Take back')}</Button>}</div></article>;
}
function Author({s,busy,save}:{s:State;busy:boolean;save:(name:string,email:string)=>void}){
 const [name,setName]=useState(s.author?.name??''),[email,setEmail]=useState(s.author?.email??'');
 return <form onSubmit={e=>{e.preventDefault();save(name,email)}}><h3>{t('Name on commits')}</h3><p className="dz-muted">{s.from_git.name?t('Empty means what Git uses here: {name}',{name:`${s.from_git.name} <${s.from_git.email??''}>`}):t('Git has no name here yet. Then commits carry the name DAKZO.')}</p><div className="dz-columns">
  <Field label={t('Name')}><input className="dz-input" name="author-name" dir="auto" maxLength={100} value={name} onChange={e=>setName(e.target.value)}/></Field><Field label={t('Email')}><input className="dz-input" name="author-email" dir="ltr" maxLength={200} value={email} onChange={e=>setEmail(e.target.value)}/></Field></div>
  <div className="dz-actions"><Button type="submit" disabled={busy}>{t('Save')}</Button></div></form>;
}
