import React,{useEffect,useState} from 'react';
import {errorCode} from './api';
import {date,explain,t} from './i18n';
import {readCalendar} from './ics';
import {runFeedBatch,runFeedRead,type FeedGate} from './feed-watch';
import {work} from './ProjectTools';
import {Button,Failed,Field,Icon,useAct,useApp,useLoad} from './ui';

export type Feed={id:string;name:string;read_ms:number|null;error:string|null;events?:number;left_out?:number;apple?:boolean;write?:boolean};
/** Reads what a calendar says now and puts it in the place of what it said before. */
export async function take(id:string,text:string){const r=readCalendar(text);await work({do:'feed_events',id,events:r.events.slice(0,5000),left_out:r.skipped+r.rules+(r.alarms??0)+Math.max(0,r.events.length-5000)})}
const look=(id:string,allowed:()=>boolean)=>runFeedRead(allowed,async()=>({...await work<{text:string}>({do:'feed_get',id}),id}),take);
const LOOKED='dakzo-feeds-looked';
/** Looks at calendars from elsewhere again when they are due, whichever page is open. Reminders of moved events stay right this way. */
export function useFeedWatch(blocked:boolean,gate:FeedGate){
 useEffect(()=>{if(blocked)return;let busy=false,live=true;
  const go=async()=>{if(busy||!live)return;const admitted=gate.admission(),allowed=()=>live&&admitted();if(!allowed())return;busy=true;try{
   await runFeedBatch(allowed,()=>work<string[]>({do:'feeds_due'}),id=>work<{text:string}>({do:'feed_get',id}),take,()=>window.dispatchEvent(new Event(LOOKED)));
  }catch{/* asked again in a minute */}finally{busy=false}};
  const first=setTimeout(()=>void go(),5000),n=setInterval(()=>void go(),60_000);return()=>{live=false;clearTimeout(first);clearInterval(n)}},[blocked,gate]);
}
/** Calendars that live elsewhere. */
export function Feeds({feeds,changed}:{feeds:ReturnType<typeof useLoad<Feed[]>>;changed:()=>void}){
 const act=useAct(),{confirm,status,feedGate}=useApp(),[name,setName]=useState(''),[address,setAddress]=useState(''),[busy,setBusy]=useState(false),list=feeds.data??[];
 useEffect(()=>{const seen=()=>{feeds.reload();changed()};window.addEventListener(LOOKED,seen);return()=>window.removeEventListener(LOOKED,seen)});
 const run=async(f:()=>Promise<unknown>)=>{setBusy(true);await act(f);setBusy(false);feeds.reload();changed()};
 const add=()=>run(()=>runFeedRead(feedGate.admission(),async()=>{const a=address;setAddress('');const r=await work<{id:string;text:string}>({do:'feed_add',name,address:a});setName('');return r},take));
 return <section className="dz-feeds"><h3>{t('Calendars from elsewhere')}</h3><p className="dz-muted">{t('Google, Apple, Outlook and others give a private address for a calendar. DAKZO shows it here and looks again once an hour, also when another page is open or the window is hidden. It cannot change it.')}</p>
  {feeds.error&&<Failed text={feeds.error} retry={feeds.reload}/>}
  {!!list.length&&<div className="dz-list">{list.map(f=><div className="dz-list-row" key={f.id}><Icon name="globe"/><span><strong dir="auto">{f.name}</strong><small>{f.read_ms?t('{n} events, read {time}',{n:f.events??0,time:date(f.read_ms)}):t('Not read yet')}{!!f.left_out&&` · ${t('{n} could not be read',{n:f.left_out})}`}</small>{f.error&&<small className="dz-bad">{explain(f.error)}</small>}</span><Button icon="retry" label={t('Look again')} kind="ghost" disabled={busy||!!status.blocked} onClick={()=>void run(()=>look(f.id,feedGate.admission()))}/><Button icon="x" label={t('Remove')} kind="ghost" disabled={busy} onClick={()=>void confirm({title:t('Remove this calendar?'),body:t('Its events disappear here. The calendar itself stays as it is.'),action:t('Remove')}).then(ok=>{if(ok)void run(()=>work({do:'feed_remove',id:f.id}))})}/></div>)}</div>}
  <details><summary>{t('Add a calendar from elsewhere')}</summary><ul className="dz-steps"><li>{t('Google: on calendar.google.com open the settings of the calendar, Integrate calendar, and copy the Secret address in iCal format. Google can take some hours to show changes there.')}</li><li>{t('Apple: in Calendar on iCloud.com share the calendar, choose Public Calendar and copy the link. Whoever has this link can read the calendar.')}</li><li>{t('Outlook: in the settings open Calendar, Shared calendars, publish the calendar and copy the ICS link.')}</li></ul>
   <form onSubmit={e=>{e.preventDefault();void add()}}><Field label={t('Name')}><input className="dz-input" name="feed-name" required maxLength={60} dir="auto" value={name} onChange={e=>setName(e.target.value)}/></Field>
    <Field label={t('Private address')} hint={t('It opens your calendar for anyone who has it. It is kept on this computer only and never shown again.')}><input className="dz-input" name="feed-address" type="password" dir="ltr" autoComplete="off" spellCheck={false} required maxLength={2000} value={address} onChange={e=>setAddress(e.target.value)}/></Field>
    <Button type="submit" disabled={busy||!!status.blocked||!name.trim()||!address.trim()}>{busy?t('Reading the calendar…'):t('Add')}</Button></form></details>
 </section>;
}
