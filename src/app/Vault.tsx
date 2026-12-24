import React,{useState} from 'react';
import {call,errorCode} from './api';
import {explain,t} from './i18n';
import {Button,Dialog,Field,Icon,useAct,useApp,useLoad} from './ui';

type State={available:boolean;on:boolean;leaving:boolean;left:number};
/** Encryption of the saved data: off until the owner turns it on. */
export function VaultSettings(){
 const {confirm,toast}=useApp(),act=useAct(),found=useLoad(()=>call<State>('vault_state'),[]),s=found.data;
 const [code,setCode]=useState(''),[typed,setTyped]=useState(''),[step,setStep]=useState<'show'|'type'|null>(null),[busy,setBusy]=useState(false),[error,setError]=useState('');
 const close=()=>{if(busy)return;setStep(null);setCode('');setTyped('');setError('')};
 const start=()=>void act(async()=>{setCode((await call<{code:string}>('vault_code')).code);setStep('show')});
 const finish=async(e:React.FormEvent)=>{
  e.preventDefault();if(busy)return;setBusy(true);setError('');const was=s?.on;
  try{await call('vault_on',{code:typed});setStep(null);setCode('');setTyped('');toast(was?t('The new recovery code is in force'):t('Your data is encrypted'),'success')}catch(x){setError(explain(errorCode(x)))}
  setBusy(false);found.reload();
 };
 const work=async(op:'vault_off'|'vault_go_on',text:string)=>{setBusy(true);await act(async()=>{await call(op);toast(text,'success')});setBusy(false);found.reload()};
 const off=()=>void confirm({title:t('Turn off encryption?'),body:t('Everything is saved unencrypted again. Nothing is lost. The recovery code is then no longer needed.'),action:t('Turn off encryption'),danger:true}).then(ok=>{if(ok)void work('vault_off',t('Your data is no longer encrypted'))});
 return <section className="dz-settings dz-vault"><h2>{t('Encryption')}</h2>
  <p className="dz-muted">{t('Encrypts chats, memory, settings, attachments, saved files and the backups kept here. DAKZO still opens by itself under your Windows account. Your project folders, copies in Downloads, the separate browser profile and the data of the Engine room are not included.')}</p>
  {s&&!s.available&&<p className="dz-muted">{t('Encryption needs Windows.')}</p>}
  {s?.on&&<p className="dz-ok"><Icon name="shield"/>{t('Encryption is on')}</p>}
  {s&&s.left>0&&(s.on||s.leaving)&&<><p className="dz-warn"><Icon name="alert"/>{t('{n} files still have to be changed. Everything stays usable meanwhile.',{n:s.left})}</p><div className="dz-row"><Button kind="primary" disabled={busy} onClick={()=>void work('vault_go_on',t('All files are changed'))}>{busy?t('Working…'):t('Continue now')}</Button></div></>}
  {s?.available&&!s.leaving&&<div className="dz-row">{s.on?<><Button disabled={busy} onClick={start}>{t('Make a new recovery code')}</Button><Button disabled={busy} onClick={off}>{busy?t('Working…'):t('Turn off encryption')}</Button></>:<Button icon="shield" disabled={busy} onClick={start}>{t('Turn on encryption')}</Button>}</div>}
  {step==='show'&&<Dialog title={t('Write down the recovery code for your data')} onClose={close}>
   <p>{t('You need it if you reinstall Windows, change the computer or lose your Windows account. It is shown only now.')}</p><p className="dz-code-once"><bdi dir="ltr">{code}</bdi></p>
   <p className="dz-warn"><Icon name="alert"/>{t('If you lose both your Windows account and this code, your chats are gone. Nobody can bring them back, not even DAKZO.')}</p>
   {s?.on&&<p className="dz-muted">{t('Copies of the data folder you made earlier still open with the earlier code.')}</p>}
   <footer className="dz-actions"><Button onClick={close}>{t('Cancel')}</Button><Button kind="primary" onClick={()=>setStep('type')}>{t('I have written it down')}</Button></footer></Dialog>}
  {step==='type'&&<Dialog title={t('Type the recovery code')} onClose={close}><form onSubmit={e=>void finish(e)}>
   <p>{s?.on?t('This makes sure that your note is right.'):t('This makes sure that your note is right. DAKZO then makes a backup, checks it and encrypts your data. This can take a few minutes.')}</p>
   <Field label={t('Recovery code for your data')}><input className="dz-input" dir="ltr" autoFocus autoComplete="off" spellCheck={false} required maxLength={60} value={typed} onChange={e=>setTyped(e.target.value)}/></Field>
   {error&&<p className="dz-warn" role="alert"><Icon name="alert"/><span>{error}</span></p>}
   <footer className="dz-actions"><Button disabled={busy} onClick={()=>{setStep('show');setError('')}}>{t('Show the code again')}</Button><Button kind="primary" type="submit" disabled={busy||!typed.trim()}>{busy?t('Working…'):s?.on?t('Use this code'):t('Encrypt now')}</Button></footer></form></Dialog>}
 </section>;
}

/** Shown instead of the app when Windows no longer knows the account that encrypted the data. */
export function VaultLocked({done}:{done:(text?:string)=>void}){
 const [code,setCode]=useState(''),[busy,setBusy]=useState(false),[error,setError]=useState(''),[leave,setLeave]=useState(false);
 const run=async(work:()=>Promise<void>)=>{setBusy(true);setError('');try{await work()}catch(e){setError(explain(errorCode(e)))}setBusy(false)};
 return <><p className="dz-muted">{t('This happens after Windows was reinstalled, on another computer or under another account. Nothing was changed.')}</p>
  <form className="dz-vault-open" onSubmit={e=>{e.preventDefault();void run(async()=>{await call('vault_open',{code});done(t('DAKZO opens again under this account.'))})}}>
   <Field label={t('Recovery code for your data')}><input className="dz-input" dir="ltr" autoFocus autoComplete="off" spellCheck={false} maxLength={60} value={code} onChange={e=>setCode(e.target.value)}/></Field>
   {error&&<p className="dz-warn" role="alert"><Icon name="alert"/>{error}</p>}
   <Button kind="primary" type="submit" disabled={busy||!code.trim()}>{busy?t('Working…'):t('Open my data')}</Button></form>
  {leave?<><p className="dz-warn"><Icon name="alert"/>{t('DAKZO starts with empty data. The encrypted data is moved aside and kept, in case you find the code later.')}</p><div className="dz-row"><Button onClick={()=>setLeave(false)}>{t('Cancel')}</Button><Button kind="danger" disabled={busy} onClick={()=>void run(async()=>{await call('vault_leave');done(t('DAKZO started with empty data.'))})}>{t('Start with empty data')}</Button></div></>
   :<Button onClick={()=>setLeave(true)}>{t('I no longer have the code')}</Button>}</>;
}
