import React,{useState} from 'react';
import type {Project} from './api';
import {explain,t} from './i18n';
import {work} from './ProjectTools';
import {Button,Dialog,Failed,Field} from './ui';

type Plan={folder:string;files:{path:string;text:string}[];seal:string};
/** Several pages and a sign-in; pictures always work, as a field of an action. */
export function Extras({pages,setPages,signIn,setSignIn}:{pages:string;setPages:(s:string)=>void;signIn:boolean;setSignIn:(b:boolean)=>void}){
 return <><Field label={t('Pages, one per line')} hint={t('Leave this empty for one page. Every page gets its own forms and lists.')}><textarea className="dz-input" name="pages" rows={3} dir="auto" value={pages} onChange={e=>setPages(e.target.value)}/></Field>
  <label className="dz-check"><input type="checkbox" name="sign_in" checked={signIn} onChange={e=>setSignIn(e.target.checked)}/><span>{t('People have to sign in with a name and a password')}</span></label>
  <p className="dz-muted">{t('Actions can also take pictures and show them again.')}</p></>;
}
/** Two steps: describe the application, then approve exactly the files shown. */
export function NewApp({close,done}:{close:()=>void;done:(p:Project)=>void}){
 const [kind,setKind]=useState('node'),[name,setName]=useState(''),[into,setInto]=useState(''),[text,setText]=useState(''),[pages,setPages]=useState(''),[signIn,setSignIn]=useState(false),[plan,setPlan]=useState<Plan|null>(null),[busy,setBusy]=useState(false),[error,setError]=useState('');
 const lines=(s:string)=>s.split('\n').map(l=>l.trim()).filter(Boolean),input={kind,name,into,requirements:lines(text),extras:{pages:lines(pages),sign_in:signIn}};
 const go=async(f:()=>Promise<void>)=>{setBusy(true);setError('');try{await f()}catch(e){setError(explain((e as {code?:string}).code??''))}setBusy(false)};
 return <Dialog title={t('Create a new application')} onClose={()=>{if(!busy)close()}}><form onSubmit={e=>{e.preventDefault();void go(async()=>{if(plan)done(await work<Project>({do:'create_app',...input,approved:plan.seal}));else setPlan(await work<Plan>({do:'plan_app',...input}))})}}>
  {!plan?<><p>{t('Creates a small program that really starts, with Git, one test per requirement, a test pipeline and deployment files. The tests of requirements fail until they are built.')}</p>
   <Field label={t('Name')}><input className="dz-input" name="name" required maxLength={60} value={name} onChange={e=>setName(e.target.value)}/></Field>
   <Field label={t('Technology')}><select className="dz-input" name="kind" value={kind} onChange={e=>setKind(e.target.value)}><option value="node">Node.js</option><option value="python">Python</option></select></Field>
   <Field label={t('Create the new folder in')}><input className="dz-input" name="into" dir="ltr" required value={into} onChange={e=>setInto(e.target.value)}/></Field>
   <Field label={t('Requirements, one per line')}><textarea className="dz-input" name="requirements" rows={6} required value={text} onChange={e=>setText(e.target.value)}/></Field>
   <Extras pages={pages} setPages={setPages} signIn={signIn} setSignIn={setSignIn}/></>
  :<><p>{t('These files are created in')} <bdi dir="ltr">{plan.folder}</bdi></p>{plan.files.map(f=><details className="dz-change" key={f.path}><summary><strong dir="ltr">{f.path}</strong></summary><pre className="dz-letter" dir="ltr">{f.text}</pre></details>)}<p className="dz-muted">{t('Nothing is downloaded, started or published. Work begins on the branch “development”.')}</p></>}
  {error&&<Failed text={error}/>}
  <footer className="dz-actions"><Button disabled={busy} onClick={plan?()=>setPlan(null):close}>{plan?t('Back'):t('Cancel')}</Button><Button kind="primary" type="submit" disabled={busy}>{busy?t('Working…'):plan?t('Approve and create'):t('Show the files')}</Button></footer></form></Dialog>;
}
