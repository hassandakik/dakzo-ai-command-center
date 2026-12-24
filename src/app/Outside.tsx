import React,{useState} from 'react';
import {call} from './api';
import {date,explain,t} from './i18n';
import {Folders} from './Folders';
import {Button,Dialog,Field,Icon,useAct,useApp,useLoad} from './ui';

type State={on:boolean;dir?:string;folder?:string;last_ms?:number;error:string|null};
/** A folder on another disk that gets a sealed copy of every backup. */
export function Outside({changed,seen}:{changed:()=>void;seen:unknown}){
 const {confirm,toast}=useApp(),act=useAct(),found=useLoad(()=>call<State>('outside_state'),[seen]),s=found.data;
 const [choose,setChoose]=useState(false),[dir,setDir]=useState<string|null>(null),[password,setPassword]=useState(''),[again,setAgain]=useState(''),[busy,setBusy]=useState(false);
 const different=!!again&&again!==password,close=()=>{if(busy)return;setDir(null);setPassword('');setAgain('')};
 const work=async(run:()=>Promise<void>)=>{setBusy(true);await act(run);setBusy(false);found.reload();changed()};
 const start=(e:React.FormEvent)=>{e.preventDefault();if(different||busy)return;void work(async()=>{await call('outside_on',{dir,password});setDir(null);setPassword('');setAgain('');toast(t('The first copy is there and was checked'),'success')})};
 const stop=()=>void confirm({title:t('Stop copying backups there?'),body:t('Copies that are there already stay. DAKZO forgets the password.'),action:t('Stop copying')}).then(ok=>{if(ok)void work(async()=>{await call('outside_off')})});
 return <div className="dz-outside"><h3>{t('Second place for backups')}</h3>
  <p className="dz-muted">{t('Choose a folder on another disk, for example a USB drive. Every backup is also copied there, protected by your password. If a cloud program such as OneDrive watches the folder, it uploads the protected copies.')}</p>
  {s?.on&&<p className="dz-ok"><Icon name="shield"/><span>{t('Copies go to {path}.',{path:s.folder??''})} {!!s.last_ms&&t('Last copy: {time}',{time:date(s.last_ms)})}</span></p>}
  {s?.error&&<p className="dz-warn"><Icon name="alert"/><span>{explain(s.error)}</span></p>}
  {s&&<div className="dz-row">{s.on?<><Button disabled={busy} onClick={()=>void work(async()=>{await call('outside_now');toast(t('The newest backup is there'),'success')})}>{busy?t('Working…'):t('Copy now')}</Button><Button disabled={busy} onClick={()=>setChoose(true)}>{t('Choose another folder')}</Button><Button disabled={busy} onClick={stop}>{t('Stop copying')}</Button></>:<Button icon="folder" disabled={busy} onClick={()=>setChoose(true)}>{t('Choose a folder')}</Button>}</div>}
  {choose&&<Folders title={t('Second place for backups')} intro={t('DAKZO makes its own folder inside the one you choose and changes nothing else there.')} close={()=>setChoose(false)} pick={path=>{setChoose(false);setDir(path)}}/>}
  {dir&&<Dialog title={t('Password for the copies')} onClose={close}><form onSubmit={start}>
   <p>{t('You need this password to restore a copy, also on a new computer. Write it down and keep it away from this computer. Here Windows keeps it for your account, so copies are made by themselves.')}</p>
   <Field label={t('Password')} hint={t('At least 10 characters. Without it, nobody can open the copies, not even you.')}><input className="dz-input dz-password" type="password" autoComplete="off" required minLength={10} maxLength={256} value={password} onChange={e=>setPassword(e.target.value)}/></Field>
   <Field label={t('Password again')}><input className="dz-input dz-again" type="password" autoComplete="off" required maxLength={256} value={again} onChange={e=>setAgain(e.target.value)}/></Field>
   {different&&<p className="dz-warn"><Icon name="alert"/>{t('The two passwords differ.')}</p>}
   <footer className="dz-actions"><Button disabled={busy} onClick={close}>{t('Cancel')}</Button><Button kind="primary" type="submit" disabled={busy||different}>{busy?t('Working…'):t('Start copying')}</Button></footer></form></Dialog>}
 </div>;
}
