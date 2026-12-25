import React,{useState} from 'react';
import {t} from './i18n';
import {work} from './ProjectTools';
import {ask} from './Services';
import {Button,Field,useAct,useApp,useLoad} from './ui';

/** The form of one real account. The secret leaves this window once and is never shown again. */
export function Account({title,prefix,who,steps,secret,address,off,connect,disconnect,done}:{title:string;prefix?:string;who:string|null;steps:string[];secret:string;address?:boolean;off?:string;connect:(secret:string,address:string)=>Promise<unknown>;disconnect:()=>Promise<unknown>;done:()=>void}){
 const act=useAct(),{status,confirm}=useApp(),[key,setKey]=useState(''),[mail,setMail]=useState(''),[busy,setBusy]=useState(false);
 const run=async(f:()=>Promise<unknown>)=>{setBusy(true);await act(f);setBusy(false);done()};
 if(who)return <p className="dz-ok dz-account"><span>{prefix&&`${prefix}: `}{t('Connected as {name}',{name:who})}</span><Button disabled={busy} onClick={()=>void confirm({title:t('Disconnect?'),body:t('The key is deleted on this computer. To end it completely, also delete it on the website where you made it.'),action:t('Disconnect')}).then(ok=>{if(ok)void run(disconnect)})}>{t('Disconnect')}</Button></p>;
 return <details className="dz-account"><summary>{title}</summary><ol className="dz-steps">{steps.map(s=><li key={s}>{s}</li>)}</ol>{off&&<p className="dz-muted">{off}</p>}
  <form onSubmit={e=>{e.preventDefault();const k=key;setKey('');void run(()=>connect(k,mail))}}>{address&&<Field label={t('Your email address')}><input className="dz-input" name="account-address" dir="ltr" autoComplete="off" required maxLength={254} value={mail} onChange={e=>setMail(e.target.value)}/></Field>}
   <Field label={secret} hint={t('It is kept on this computer only, never shown again and not part of any backup.')}><input className="dz-input" name="account-secret" type="password" dir="ltr" autoComplete="off" spellCheck={false} required maxLength={300} value={key} onChange={e=>setKey(e.target.value)}/></Field>
   <Button type="submit" disabled={busy||!!off||!!status.blocked||!key.trim()||(address&&!mail.trim())}>{busy?t('Checking the key…'):t('Connect')}</Button></form></details>;
}
export const useGithub=()=>{const {version}=useApp();return useLoad(()=>work<{user:string|null}>({do:'github'}),[version])};
export function Github({user,done}:{user:string|null;done:()=>void}){
 return <Account title={t('Connect your GitHub account')} who={user} secret={t('GitHub token')} done={done} connect={k=>work({do:'github_connect',key:k})} disconnect={()=>work({do:'github_disconnect'})}
  steps={[t('On GitHub, open Settings, Developer settings, Personal access tokens, Fine-grained tokens, and choose Generate new token.'),t('Choose Only select repositories and pick only the ones DAKZO may use.'),t('Give these rights and no others: Contents read, Actions read, Issues read and write, Pull requests read and write.'),t('Copy the token and paste it here. Never paste it into a chat.')]}/>;
}
export function Gmail({from,on,done}:{from:string|null;on:boolean;done:()=>void}){
 return <Account title={t('Connect your Gmail account')} who={from} address secret={t('App password')} off={on?undefined:t('Email is switched off. Switch it on under Security first.')} done={done} connect={(k,a)=>ask({do:'connect_mail',address:a,password:k})} disconnect={()=>ask({do:'disconnect_mail'})}
  steps={[t('Switch on 2-Step Verification in your Google account.'),t('Open myaccount.google.com/apppasswords and create an app password named DAKZO.'),t('Paste the 16 letters here, not your normal password. You can delete the app password at Google at any time.')]}/>;
}
