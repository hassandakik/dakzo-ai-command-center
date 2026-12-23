import React,{useRef,useState} from 'react';
import {errorCode} from './api';
import {clock,date,explain,format,label,t} from './i18n';
import {readCalendar,writeCalendar,type CalendarEvent,type Read,type Repeat} from './ics';
import {work} from './ProjectTools';
import {Button,Dialog,Failed,Field,Icon,Switch,useAct,useApp,useLoad} from './ui';
import {local} from './Views';

type Shown={id:string;at_ms:number;until_ms:number;event:CalendarEvent};
const midnight=(ms:number,days=0)=>{const d=new Date(ms);return new Date(d.getFullYear(),d.getMonth(),d.getDate()+days).getTime()};
const monday=(ms:number)=>midnight(ms,-((new Date(ms).getDay()+6)%7));
const day=(ms:number)=>format({dateStyle:'full'}).format(ms);

function EventForm({at,start,close,done}:{at:Shown|null;start:number;close:()=>void;done:()=>void}){
 const act=useAct(),{confirm}=useApp(),[e,setE]=useState<CalendarEvent>(at?.event??{uid:null,title:'',start_ms:start,end_ms:start+3_600_000,all_day:false,place:'',note:'',remind:15,repeat:null,except:[]}),[busy,setBusy]=useState(false);
 const put=(c:Partial<CalendarEvent>)=>setE(o=>({...o,...c})),run=async(r:Record<string,unknown>)=>{setBusy(true);const ok=await act(async()=>{await work(r);return true});setBusy(false);if(ok){done();close()}};
 const read=(v:string)=>v?new Date(e.all_day?`${v}T00:00`:v).getTime():NaN,begin=(v:string)=>{const ms=read(v);if(!Number.isNaN(ms))put({start_ms:ms,end_ms:e.all_day?midnight(ms,Math.max(1,Math.round((e.end_ms-e.start_ms)/86_400_000))):ms+(e.end_ms-e.start_ms)})};
 const repeat=(every:string)=>put({repeat:every?{every:every as Repeat['every'],interval:1,count:null,until_ms:null,days:[]}:null,except:[]});
 return <Dialog title={at?t('Change this event'):t('New event')} onClose={close}><form onSubmit={x=>{x.preventDefault();void run({do:'save_event',id:at?.id??null,event:e})}}>
  <Field label={t('Title')}><input className="dz-input" name="event-title" required maxLength={120} dir="auto" value={e.title} onChange={x=>put({title:x.target.value})}/></Field>
  <Switch label={t('Whole day')} on={e.all_day} change={on=>put(on?{all_day:true,start_ms:midnight(e.start_ms),end_ms:midnight(e.end_ms-1,1)}:{all_day:false,start_ms:midnight(e.start_ms)+9*3_600_000,end_ms:midnight(e.start_ms)+10*3_600_000})}/>
  <div className="dz-columns"><Field label={t('Begins')}><input className="dz-input" name="event-start" required type={e.all_day?'date':'datetime-local'} value={local(e.start_ms).slice(0,e.all_day?10:16)} onChange={x=>begin(x.target.value)}/></Field>
   <Field label={e.all_day?t('Last day'):t('Ends')}><input className="dz-input" name="event-end" required type={e.all_day?'date':'datetime-local'} min={local(e.start_ms).slice(0,e.all_day?10:16)} value={local(e.all_day?midnight(e.end_ms,-1):e.end_ms).slice(0,e.all_day?10:16)} onChange={x=>{const ms=read(x.target.value);if(!Number.isNaN(ms))put({end_ms:e.all_day?midnight(ms,1):ms})}}/></Field></div>
  <Field label={t('Place')}><input className="dz-input" name="event-place" maxLength={250} dir="auto" value={e.place} onChange={x=>put({place:x.target.value})}/></Field>
  <div className="dz-columns"><Field label={t('Repeats')}><select className="dz-input" name="event-repeat" value={e.repeat?.every??''} onChange={x=>repeat(x.target.value)}><option value="">{t('Never')}</option>{(['day','week','month','year'] as const).map(k=><option key={k} value={k}>{label(`repeat_${k}`)}</option>)}</select></Field>
   <Field label={t('Remind me')}><select className="dz-input" name="event-remind" value={e.remind??''} onChange={x=>put({remind:x.target.value===''?null:+x.target.value})}><option value="">{t('Never')}</option>{[...new Set([0,5,15,60,1440,...(e.remind===null?[]:[e.remind])])].map(n=><option key={n} value={n}>{n?t('{n} minutes before',{n}):t('When it begins')}</option>)}</select></Field></div>
  {e.repeat&&(e.repeat.interval>1||e.repeat.count||e.repeat.until_ms||e.repeat.days.length>0||e.except.length>0)&&<p className="dz-muted">{t('This event has further rules from its file. They stay unless you choose another repeat.')}</p>}
  <Field label={t('Note')}><textarea className="dz-input" name="event-note" rows={3} maxLength={5000} dir="auto" value={e.note} onChange={x=>put({note:x.target.value})}/></Field>
  <footer className="dz-actions">{at&&<Button kind="danger" disabled={busy} onClick={()=>void confirm({title:t('Delete this event?'),body:e.repeat?t('All its repeats are deleted as well.'):e.title,action:t('Delete'),danger:true}).then(ok=>{if(ok)void run({do:'delete_event',id:at.id})})}>{t('Delete')}</Button>}<Button onClick={close}>{t('Cancel')}</Button><Button kind="primary" type="submit" disabled={busy||e.end_ms<e.start_ms}>{t('Save')}</Button></footer></form></Dialog>;
}
/** The calendar of this computer, one week at a time. */
export function CalendarPart(){
 const {version,go,toast}=useApp(),act=useAct(),[week,setWeek]=useState(()=>monday(Date.now())),state=useLoad(()=>work<{on:boolean;total?:number;events:Shown[]}>({do:'calendar',from_ms:week,to_ms:midnight(week,7)}),[week,version]),s=state.data;
 const [open,setOpen]=useState<Shown|'new'|null>(null),[file,setFile]=useState<Read|null>(null),picker=useRef<HTMLInputElement>(null);
 const read=async(f:File)=>{try{if(f.size>5<<20)throw Error('FILE_TOO_LARGE');setFile(readCalendar(await f.text()))}catch(e){toast(explain(errorCode(e)),'error')}};
 const save=()=>void act(async()=>{const r=await work<{path:string}>({do:'save_calendar_file',text:writeCalendar(await work<CalendarEvent[]>({do:'all_events'}))});toast(t('Saved to {path}',{path:r.path}),'success')});
 const bring=()=>void act(async()=>{const r=await work<{added:number;changed:number}>({do:'import_events',events:file!.events});toast(t('{n} events added, {m} updated.',{n:r.added,m:r.changed}),'success');setFile(null);state.reload()});
 return <section className="dz-calendar"><h2>{t('Calendar')}</h2>{!s?state.error?<Failed text={state.error} retry={state.reload}/>:<p className="dz-muted">{t('Loading…')}</p>:!s.on?<p className="dz-muted">{t('The calendar is switched off.')} <button type="button" className="dz-link" onClick={()=>go({view:'security'})}>{t('Open the permissions')}</button></p>:<>
  <p className="dz-muted">{t('Stored only on this computer. No calendar account is connected; other calendars exchange .ics files with it.')}</p>
  <div className="dz-row"><Button onClick={()=>setWeek(w=>midnight(w,-7))}>{t('Week before')}</Button><Button onClick={()=>setWeek(monday(Date.now()))}>{t('This week')}</Button><Button onClick={()=>setWeek(w=>midnight(w,7))}>{t('Week after')}</Button><span>{format({dateStyle:'medium'}).format(week)} – {format({dateStyle:'medium'}).format(midnight(week,6))}</span></div>
  {[0,1,2,3,4,5,6].map(n=>{const from=midnight(week,n),to=midnight(week,n+1),mine=s.events.filter(e=>e.at_ms<to&&(e.until_ms>from||e.at_ms>=from));return !!mine.length&&<div key={n}><h3>{day(from)}</h3><div className="dz-list">{mine.map(e=><button type="button" className="dz-list-row" key={e.id+e.at_ms} onClick={()=>setOpen(e)}><Icon name={e.event.repeat?'retry':'clock'}/><span><strong dir="auto">{e.event.title}</strong><small>{e.event.all_day?t('Whole day'):`${clock(e.at_ms)} – ${clock(e.until_ms)}`}{e.event.place&&<> · <bdi>{e.event.place}</bdi></>}</small></span></button>)}</div></div>})}
  {!s.events.length&&<p className="dz-muted">{t('No events in this week.')}</p>}
  <input ref={picker} type="file" name="calendar-file" accept=".ics,text/calendar" hidden onChange={e=>{const f=e.target.files?.[0];e.target.value='';if(f)void read(f)}}/>
  <div className="dz-actions"><Button icon="plus" onClick={()=>setOpen('new')}>{t('New event')}</Button><Button onClick={()=>picker.current?.click()}>{t('Read an .ics file')}</Button><Button icon="download" disabled={!s.total} title={s.total?undefined:t('There is no event to save.')} onClick={save}>{t('Save as an .ics file')}</Button></div></>}
  {open&&<EventForm at={open==='new'?null:open} start={Math.max(week,midnight(Date.now()))+9*3_600_000} close={()=>setOpen(null)} done={state.reload}/>}
  {file&&<Dialog title={t('Add these events?')} onClose={()=>setFile(null)}><p>{t('{n} events were read.',{n:file.events.length})}</p><ul>{file.events.slice(0,5).map((e,i)=><li key={i}><bdi>{e.title}</bdi> · {date(e.start_ms)}</li>)}</ul>
   {!!file.skipped&&<p className="dz-warn"><Icon name="alert"/><span>{t('{n} entries are cancelled or have no readable time and are left out.',{n:file.skipped})}</span></p>}{!!file.rules&&<p className="dz-warn"><Icon name="alert"/><span>{t('{n} events repeat in a way DAKZO cannot follow. Only their first date is added.',{n:file.rules})}</span></p>}{!!file.zones.length&&<p className="dz-warn"><Icon name="alert"/><span>{t('Unknown time zones: {list}. Their times are read as times of this computer.',{list:file.zones.join(', ')})}</span></p>}
   <footer className="dz-actions"><Button onClick={()=>setFile(null)}>{t('Cancel')}</Button><Button kind="primary" disabled={!file.events.length} onClick={bring}>{t('Add them')}</Button></footer></Dialog>}
 </section>;
}
