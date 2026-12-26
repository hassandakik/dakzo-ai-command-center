import React,{useState} from 'react';
import {date,format,t} from './i18n';
import type {CalendarEvent} from './ics';
import {readCalendar} from './ics';
import {work} from './ProjectTools';
import {ask} from './Services';
import {Account} from './Signins';
import {take,type Feed} from './Feeds';
import {Button,Dialog,Failed,Field,Switch,useAct,useApp,useLoad} from './ui';

type Place={url:string;name:string;write:boolean};
export type Face=Pick<CalendarEvent,'title'|'start_ms'|'end_ms'|'all_day'|'place'|'note'|'remind'>;
type Plan={action_id:string;calendar:string;before:Face|null;after:Face};
const DAY=86_400_000,when=(e:Face)=>e.all_day?`${format({dateStyle:'full'}).format(e.start_ms)}${e.end_ms-e.start_ms>1.5*DAY?` – ${format({dateStyle:'full'}).format(e.end_ms-1)}`:''} · ${t('Whole day')}`:`${date(e.start_ms)} – ${date(e.end_ms)}`;
/** Exactly what is written into the Apple calendar. */
export function AppleApproval({d}:{d:{calendar:string;before:Face|null;after:Face}}){
 const rows:[string,(e:Face)=>string][]=[[t('Title'),e=>e.title],[t('Time'),when],[t('Place'),e=>e.place],[t('Note'),e=>e.note]];
 return <><p className="dz-muted">{t('This is written into your real Apple calendar, on all your devices.')}</p><dl className="dz-facts"><div><dt>{t('Calendar')}</dt><dd><bdi>{d.calendar}</bdi></dd></div>{rows.filter(([,f])=>f(d.after)||d.before&&f(d.before)).map(([k,f])=><div key={k}><dt>{k}</dt><dd dir="auto">{d.before&&f(d.before)!==f(d.after)&&<><s>{f(d.before)||'—'}</s><br/></>}{f(d.after)||'—'}</dd></div>)}</dl></>;
}
const pad=(n:number)=>String(n).padStart(2,'0'),local=(ms:number)=>{const d=new Date(ms);return `${d.getFullYear()}-${pad(d.getMonth()+1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`},midnight=(ms:number,days=0)=>{const d=new Date(ms);return new Date(d.getFullYear(),d.getMonth(),d.getDate()+days).getTime()};
/** A new or changed event for the Apple calendar: first written here, then shown once more, then sent. */
export function AppleEvent({feeds,event,feed,start,close,done}:{feeds:Feed[];event:CalendarEvent|null;feed?:string;start:number;close:()=>void;done:()=>void}){
 const act=useAct(),{status,toast}=useApp(),places=feeds.filter(f=>f.apple&&f.write),[place,setPlace]=useState(feed??places[0]?.id??''),[busy,setBusy]=useState(false),[plan,setPlan]=useState<Plan|null>(null);
 const [e,setE]=useState<CalendarEvent>(event??{uid:null,title:'',start_ms:start,end_ms:start+3_600_000,all_day:false,place:'',note:'',remind:null,repeat:null,except:[]}),put=(c:Partial<CalendarEvent>)=>setE(o=>({...o,...c})),read=(v:string)=>new Date(e.all_day?`${v}T00:00`:v).getTime();
 const run=async(f:()=>Promise<unknown>)=>{setBusy(true);await act(f);setBusy(false)};
 const decide=(approve:boolean)=>run(async()=>{const id=plan!.action_id;if(!approve){await ask({do:'decide',id,approve});setPlan(null);return}try{await ask({do:'decide',id,approve});toast(t('Written into your Apple calendar.'),'success');close()}finally{setPlan(null);done()}});
 if(plan)return <Dialog title={plan.before?t('Change this event in the Apple calendar?'):t('Add this event to the Apple calendar?')} onClose={()=>void decide(false)}><AppleApproval d={plan}/><footer className="dz-actions"><Button disabled={busy} onClick={()=>void decide(false)}>{t('Back')}</Button><Button kind="primary" disabled={busy||!!status.blocked} onClick={()=>void decide(true)}>{t('Approve and write')}</Button></footer></Dialog>;
 return <Dialog title={event?t('Change this event'):t('New event in the Apple calendar')} onClose={close}><form onSubmit={x=>{x.preventDefault();void run(async()=>setPlan(await work<Plan>({do:'apple_plan',feed:place,uid:event?.uid??null,event:{...e,uid:null}})))}}>
  {!event&&places.length>1&&<Field label={t('Calendar')}><select className="dz-input" name="apple-place" value={place} onChange={x=>setPlace(x.target.value)}>{places.map(f=><option key={f.id} value={f.id}>{f.name}</option>)}</select></Field>}
  <Field label={t('Title')}><input className="dz-input" name="apple-title" required maxLength={120} dir="auto" value={e.title} onChange={x=>put({title:x.target.value})}/></Field>
  <Switch label={t('Whole day')} on={e.all_day} change={on=>put(on?{all_day:true,start_ms:midnight(e.start_ms),end_ms:midnight(e.end_ms-1,1)}:{all_day:false,start_ms:midnight(e.start_ms)+9*3_600_000,end_ms:midnight(e.start_ms)+10*3_600_000})}/>
  <div className="dz-columns"><Field label={t('Begins')}><input className="dz-input" name="apple-start" required type={e.all_day?'date':'datetime-local'} value={local(e.start_ms).slice(0,e.all_day?10:16)} onChange={x=>{const ms=read(x.target.value);if(!Number.isNaN(ms))put({start_ms:ms,end_ms:e.all_day?midnight(ms,Math.max(1,Math.round((e.end_ms-e.start_ms)/DAY))):ms+e.end_ms-e.start_ms})}}/></Field>
   <Field label={e.all_day?t('Last day'):t('Ends')}><input className="dz-input" name="apple-end" required type={e.all_day?'date':'datetime-local'} value={local(e.all_day?midnight(e.end_ms,-1):e.end_ms).slice(0,e.all_day?10:16)} onChange={x=>{const ms=read(x.target.value);if(!Number.isNaN(ms))put({end_ms:e.all_day?midnight(ms,1):ms})}}/></Field></div>
  <Field label={t('Place')}><input className="dz-input" name="apple-where" maxLength={250} dir="auto" value={e.place} onChange={x=>put({place:x.target.value})}/></Field>
  <Field label={t('Note')}><textarea className="dz-input" name="apple-note" rows={3} maxLength={5000} dir="auto" value={e.note} onChange={x=>put({note:x.target.value})}/></Field>
  <footer className="dz-actions"><Button onClick={close}>{t('Cancel')}</Button><Button kind="primary" type="submit" disabled={busy||!!status.blocked||!place||!e.title.trim()||e.end_ms<e.start_ms}>{busy?t('Asking the calendar…'):t('Show what will be written')}</Button></footer></form></Dialog>;
}
/** The sign-in to Apple and the choice of calendars. */
export function AppleAccount({feeds,changed}:{feeds:Feed[];changed:()=>void}){
 const {version,status}=useApp(),act=useAct(),state=useLoad(()=>work<{user:string|null}>({do:'apple'}),[version]),[places,setPlaces]=useState<Place[]|null>(null),[busy,setBusy]=useState(false),shown=feeds.filter(f=>f.apple);
 const run=async(f:()=>Promise<unknown>)=>{setBusy(true);await act(f);setBusy(false);state.reload();changed()};
 return <section className="dz-apple"><h3>{t('Your Apple calendar')}</h3><p className="dz-muted">{t('DAKZO shows it here and can add and change single events. You see and approve each one before it is written. Repeats and events with guests are only shown.')}</p>
  {state.error&&<Failed text={state.error} retry={state.reload}/>}
  {state.data&&<Account title={t('Connect your Apple calendar')} who={state.data.user} address secret={t('App-specific password')} done={state.reload} connect={async(k,a)=>{const r=await work<{calendars:Place[]}>({do:'apple_connect',address:a,key:k});setPlaces(r.calendars)}} disconnect={async()=>{await work({do:'apple_disconnect'});setPlaces(null);changed()}}
   steps={[t('Your Apple Account needs two-factor authentication.'),t('On account.apple.com open Sign-In and Security, App-Specific Passwords, and create one named DAKZO.'),t('Paste the password with the form xxxx-xxxx-xxxx-xxxx here, never your normal password. You can delete it at Apple at any time.')]}/>}
  {state.data?.user&&<><Button disabled={busy||!!status.blocked} onClick={()=>void run(async()=>setPlaces(await work<Place[]>({do:'apple_calendars'})))}>{t('Choose the calendars to show')}</Button>
   {places&&(places.length?<div className="dz-list">{places.map(c=>{const has=shown.some(f=>f.name===c.name);return <div className="dz-list-row" key={c.url}><span><strong dir="auto">{c.name}</strong><small>{c.write?t('Can be changed from here'):t('Only shown')}</small></span><Button disabled={busy||has||!!status.blocked} title={has?t('A calendar with this name is already shown.'):undefined} onClick={()=>void run(async()=>{const r=await work<{id:string;text:string}>({do:'apple_show',url:c.url,name:c.name,write:c.write});readCalendar(r.text);await take(r.id,r.text)})}>{t('Show it')}</Button></div>})}</div>:<p className="dz-muted">{t('No calendars were found.')}</p>)}</>}
 </section>;
}
