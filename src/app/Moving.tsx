import React,{useState} from 'react';
import {call,errorCode} from './api';
import {bytes} from './logic';
import {t} from './i18n';
import {Folders} from './Folders';
import {Button,Dialog,Failed,Field,Icon,useAct,useApp,useLoad} from './ui';

type Project={id:string;name:string;path:string;there:boolean;git:boolean};
type State={projects:Project[];schedules:number;goals:number;models:string[];packs:{name:string;size:number}[]};
type Step={do:'pack';p:Project}|{do:'find';p:Project}|{do:'open';p:Project|null};
/** Takes projects to another computer and connects them again there. */
export function Moving(){
 const {confirm,toast,reload,version,status}=useApp(),act=useAct(),found=useLoad(()=>call<State>('moved'),[version]),s=found.data;
 const [step,setStep]=useState<Step|null>(null),[password,setPassword]=useState(''),[again,setAgain]=useState(''),[pack,setPack]=useState(''),[into,setInto]=useState<string|null>(null),[choose,setChoose]=useState(false),[busy,setBusy]=useState(false);
 const close=()=>{if(busy)return;setStep(null);setPassword('');setAgain('');setInto(null);setChoose(false)};
 const work=async(run:()=>Promise<void>)=>{setBusy(true);const ok=await act(async()=>{await run();return true});setBusy(false);if(ok){setStep(null);setPassword('');setAgain('');setInto(null)}found.reload()};
 const sure=async(code:string,ask:Parameters<typeof confirm>[0],run:(yes:boolean)=>Promise<void>)=>{try{await run(false)}catch(e){if(errorCode(e)!==code)throw e;if(await confirm(ask))await run(true)}};
 const connect=(p:Project,path:string)=>work(()=>sure('PROJECT_OTHER_FOLDER',{title:t('Is this the right folder?'),body:t('None of the files DAKZO changed in {name} are in this folder.',{name:p.name}),action:t('Use it anyway')},async yes=>{await call('relocate',{id:p.id,path,sure:yes});await reload();toast(t('Project connected'),'success')}));
 const save=(p:Project)=>work(()=>sure('PACK_UNCOMMITTED',{title:t('Some work is not committed'),body:t('The file holds only what is committed in Git. Changes that are not committed stay on this computer.'),action:t('Continue without them')},async yes=>{const r=await call<{path:string}>('pack_project',{id:p.id,password,anyway:yes});toast(t('Saved to {path}',{path:r.path}),'success')}));
 const unpack=(p:Project|null)=>work(async()=>{await call('unpack_project',{name:pack,password,into,id:p?.id??null});await reload();toast(t('Project connected'),'success')});
 const different=!!again&&again!==password,missing=s?.projects.filter(p=>!p.there)??[],here=s?.projects.filter(p=>p.git)??[];
 const open=(p:Project|null)=>{setPack(s?.packs[0]?.name??'');setStep({do:'open',p})};
 return <section className="dz-settings dz-moving"><h2>{t('Moving to another computer')}</h2>
  <p className="dz-muted">{t('1. Here, copy a backup to Downloads with a password and save your projects as files. 2. Take the files to the other computer’s Downloads folder and install DAKZO there. 3. There, restore the backup and connect your projects below.')}</p>
  <p className="dz-muted">{t('Logins are never copied. Sign in to GitHub and other services again on the new computer.')}</p>
  {found.error&&<Failed text={found.error} retry={found.reload}/>}
  {!!missing.length&&<><h3>{t('Folders that are not here')}</h3><div className="dz-list">{missing.map(p=><div className="dz-list-row" key={p.id}><Icon name="alert"/><span><strong dir="auto">{p.name}</strong><small><bdi dir="ltr">{p.path}</bdi></small></span><Button disabled={busy} onClick={()=>setStep({do:'find',p})}>{t('Choose its folder')}</Button>{!!s?.packs.length&&<Button disabled={busy||!!status.blocked} onClick={()=>open(p)}>{t('Open its file')}</Button>}</div>)}</div></>}
  {!!s?.models.length&&<p className="dz-warn"><Icon name="alert"/><span>{t('These AI models were used before but are not installed here: {models}',{models:s.models.join(', ')})}</span></p>}
  {!!missing.length&&!!(s?.schedules||s?.goals)&&<p className="dz-muted">{t('After a restore, {a} schedules are off and {b} roadmaps are paused. Turn on what you want to go on.',{a:s?.schedules??0,b:s?.goals??0})}</p>}
  {!!here.length&&<><h3>{t('Save a project as one file')}</h3><div className="dz-list">{here.map(p=><div className="dz-list-row" key={p.id}><Icon name="folder"/><span><strong dir="auto">{p.name}</strong><small><bdi dir="ltr">{p.path}</bdi></small></span><Button disabled={busy||!!status.blocked} onClick={()=>setStep({do:'pack',p})}>{t('Save as a file')}</Button></div>)}</div></>}
  {!!s?.packs.length&&<div className="dz-row"><Button icon="archive" disabled={busy||!!status.blocked} onClick={()=>open(null)}>{t('Open a project file as a new project')}</Button></div>}
  {step?.do==='find'&&<Folders git title={t('Where is {name} now?',{name:step.p.name})} intro={t('Chats, memory and rules of this project stay connected to it.')} close={close} pick={path=>connect(step.p,path)}/>}
  {step?.do==='pack'&&<Dialog title={t('Save {name} as a file',{name:step.p.name})} onClose={close}><form onSubmit={e=>{e.preventDefault();if(!different&&!busy)void save(step.p)}}>
   <p>{t('All branches and commits go into one file in Downloads, sealed with a password. Files that Git ignores, Git LFS files and submodules are not in it.')}</p>
   <Field label={t('Password')} hint={t('At least 10 characters. DAKZO does not store it. Without it, nobody can open the copy, not even you.')}><input className="dz-input dz-password" type="password" autoComplete="off" required minLength={10} maxLength={256} value={password} onChange={e=>setPassword(e.target.value)}/></Field>
   <Field label={t('Password again')}><input className="dz-input dz-again" type="password" autoComplete="off" required maxLength={256} value={again} onChange={e=>setAgain(e.target.value)}/></Field>
   {different&&<p className="dz-warn"><Icon name="alert"/>{t('The two passwords differ.')}</p>}
   <footer className="dz-actions"><Button disabled={busy} onClick={close}>{t('Cancel')}</Button><Button kind="primary" type="submit" disabled={busy||different}>{busy?t('Working…'):t('Save as a file')}</Button></footer></form></Dialog>}
  {step?.do==='open'&&!choose&&<Dialog title={step.p?t('Open the file of {name}',{name:step.p.name}):t('Open a project file as a new project')} onClose={close}><form onSubmit={e=>{e.preventDefault();if(into&&!busy)void unpack(step.p)}}>
   <Field label={t('File in Downloads')}><select className="dz-input" value={pack} onChange={e=>setPack(e.target.value)}>{s?.packs.map(p=><option key={p.name} value={p.name}>{p.name} · {bytes(p.size)}</option>)}</select></Field>
   <Field label={t('Password')}><input className="dz-input dz-password" type="password" autoComplete="off" required maxLength={256} value={password} onChange={e=>setPassword(e.target.value)}/></Field>
   <div className="dz-row"><span className="dz-grow">{into?<>{t('A new folder is made in')} <bdi dir="ltr">{into}</bdi></>:t('Choose where the project folder is made.')}</span><Button icon="folder" onClick={()=>setChoose(true)}>{t('Choose a folder')}</Button></div>
   <footer className="dz-actions"><Button disabled={busy} onClick={close}>{t('Cancel')}</Button><Button kind="primary" type="submit" disabled={busy||!into||!pack}>{busy?t('Working…'):t('Open')}</Button></footer></form></Dialog>}
  {choose&&<Folders title={t('Choose a folder')} intro={t('Choose where the project folder is made.')} close={()=>setChoose(false)} pick={path=>{setInto(path);setChoose(false)}}/>}
 </section>;
}
