import React from 'react';
import {t} from './i18n';
import {Field,useApp} from './ui';

/** What one task may use before it asks, and how often a failed answer is tried again. */
export function Limits(){
 const {settings,setSetting}=useApp(),none=t('No limit');
 const pick=(key:string,label:string,hint:string,start:string,options:[string,string][])=><Field label={label} hint={hint}><select className="dz-input" name={key} value={settings[key]||start} onChange={e=>void setSetting(key,e.target.value)}>{(options.some(([v])=>v===(settings[key]||start))?options:[...options,[settings[key],settings[key]] as [string,string]]).map(([v,text])=><option key={v} value={v}>{text}</option>)}</select></Field>;
 return <><h3>{t('Limits of one task')}</h3>
  {pick('limit_minutes',t('Working time before it asks'),t('Waiting for you, for a free place or during a pause does not count. You can extend it up to four times.'),'60',[...['15','30','60','120','240'].map(n=>[n,t('{n} minutes',{n})] as [string,string]),['0',none]])}
  {pick('limit_tokens',t('Tokens before it asks'),t('Counts what the model reads and writes in one task.'),'200000',[...[50000,100000,200000,500000,1000000].map(n=>[String(n),n.toLocaleString()] as [string,string]),['0',none]])}
  {pick('attempts',t('New attempts after a failed answer'),t('DAKZO says why it failed, then tries once more, with less text or with another installed model. A model you chose yourself is never replaced.'),'2',['0','1','2','3','4'].map(n=>[n,n]))}</>;
}
