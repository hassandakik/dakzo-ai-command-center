import React,{useRef,useState} from 'react';
import {errorCode} from './api';
import {clock,date,explain,format,label,t} from './i18n';
import {choices,readCalendar,writeCalendar,type CalendarEvent,type Read,type Repeat} from './ics';
import {work} from './ProjectTools';
import {Button,Dialog,Failed,Field,Icon,Switch,useAct,useApp,useLoad} from './ui';
import {local} from './Views';

type Shown={id:string;at_ms:number;until_ms:number;event:CalendarEvent;of_ms?:number|null;series?:CalendarEvent};
const midnight=(ms:number,days=0)=>{const d=new Date(ms);return new Date(d.getFullYear(),d.getMonth(),d.getDate()+days).getTime()};
const monday=(ms:number)=>midnight(ms,-((new Date(ms).getDay()+6)%7));
const day=(ms:number)=>format({dateStyle:'full'}).format(ms);

const weekday=(d:number)=>format({weekday:'long'}).format(new Date(2024,0,1+d));
const listed=(l:string[])=>l.join(document.documentElement.lang==='ar'?'، ':', ');
/** What a repeat means, in words. */
function spoken(r:Repeat,start:number){
 const nth=(n:number)=>label(`nth_${n}`),parts=[r.interval===1?label(`repeat_${r.every}`):t(({day:'Every {n} days',week:'Every {n} weeks',month:'Every {n} months',year:'Every {n} years'} as const)[r.every],{n:r.interval})];
 if(r.days.length)parts.push(listed([...r.days].sort().map(weekday)));
 if(r.months)parts.push(listed(r.months.map(m=>format({month:'long'}).format(new Date(2024,m-1,1)))));
 if(r.dates)parts.push(listed(r.dates.map(n=>n===-1?t('on the last day of the month'):n>0?t('on day {n}',{n}):t('{n} days before the end of the month',{n:-n-1}))));
 if(r.on)parts.push(listed(r.on.map(([n,d])=>n?t('on the {nth} {day}',{nth:nth(n),day:weekday(d)}):weekday(d))));
 if(!r.on&&!r.dates&&r.every==='month')parts.push(t('on day {n}',{n:new Date(start).getDate()}));
 if(r.pos)parts.push(t('of these only number {list}, counted from the end if negative',{list:listed(r.pos.map(String))}));
 if(r.count)parts.push(t('{n} times',{n:r.count}));if(r.until_ms!==null)parts.push(t('until {date}',{date:format({dateStyle:'medium'}).format(r.until_ms)}));
 return parts.join(' · ');
}
/** The choice inside a month that a repeat stands for; none for a richer rule from a file. */
const inMonth=(r:Repeat)=>r.pos||(r.on?.length??0)+(r.dates?.length??0)>1||(r.months?.length??0)>1?null:r.on?`${r.on[0][0]}`:r.dates?r.dates[0]===-1?'end':null:'date';
function EventForm({at,start,close,done}:{at:Shown|null;start:number;close:()=>void;done:()=>void}){
 const act=useAct(),{confirm}=useApp(),whole=at?.series??at?.event,[one,setOne]=useState(!!at?.series),single=():CalendarEvent=>({...at!.event,uid:null,start_ms:at!.at_ms,end_ms:at!.until_ms,repeat:null,except:[],moved:undefined}),[e,setE]=useState<CalendarEvent>(at?.series?single():at?.event??{uid:null,title:'',start_ms:start,end_ms:start+3_600_000,all_day:false,place:'',note:'',remind:15,repeat:null,except:[]}),[busy,setBusy]=useState(false);
 const put=(c:Partial<CalendarEvent>)=>setE(o=>({...o,...c})),run=async(r:Record<string,unknown>)=>{setBusy(true);const ok=await act(async()=>{await work(r);return true});setBusy(false);if(ok){done();close()}};
 const read=(v:string)=>v?new Date(e.all_day?`${v}T00:00`:v).getTime():NaN,begin=(v:string)=>{const ms=read(v);if(!Number.isNaN(ms))put({start_ms:ms,repeat:follow(e.repeat,ms),end_ms:e.all_day?midnight(ms,Math.max(1,Math.round((e.end_ms-e.start_ms)/86_400_000))):ms+(e.end_ms-e.start_ms)})};
 // A repeat that names a weekday or the last day follows the date it begins on.
 const follow=(r:Repeat|null,ms:number):Repeat|null=>{if(!r||r.every!=='month'&&r.every!=='year')return r;const key=inMonth(r);if(key===null)return r;const {on:_,dates:__,months:___,...rest}=r,c=choices(ms);const rule=(c.find(x=>x.key===key)??c[key==='-1'?1:0]).rule;return {...rest,...rule,...(r.every==='year'&&(rule.on||rule.dates)?{months:[new Date(ms).getMonth()+1]}:{})}};
 const change=(c:Partial<Repeat>)=>put({repeat:{...e.repeat!,...c},except:[],moved:undefined});
 const within=(key:string)=>{const {on:_,dates:__,pos:___,months:____,...rest}=e.repeat!,rule=choices(e.start_ms).find(x=>x.key===key)!.rule;put({repeat:{...rest,...rule,...(e.repeat!.every==='year'&&key!=='date'?{months:[new Date(e.start_ms).getMonth()+1]}:{})},except:[],moved:undefined})};
 const own=(new Date(e.start_ms).getDay()+6)%7,toggle=(d:number)=>{const l=e.repeat!.days.length?e.repeat!.days:[own],n=l.includes(d)?l.filter(x=>x!==d):[...l,d];if(n.length)change({days:n.sort()})};
 const repeat=(every:string)=>put({repeat:every?{every:every as Repeat['every'],interval:1,count:null,until_ms:null,days:[]}:null,except:[],moved:undefined});
 const only=(event:CalendarEvent|null,leave_out:boolean)=>run({do:'save_event_date',id:at!.id,at_ms:at!.of_ms,event,leave_out});
 return <Dialog title={at?t('Change this event'):t('New event')} onClose={close}><form onSubmit={x=>{x.preventDefault();void (one?only(e,false):run({do:'save_event',id:at?.id??null,event:e}))}}>
  {at?.of_ms!=null&&<Field label={t('What the change is for')} hint={one?t('The other dates stay as they are.'):undefined}><select className="dz-input" name="event-scope" value={one?'one':'all'} onChange={x=>{const on=x.target.value==='one';setOne(on);setE(on?single():whole!)}}><option value="all">{t('All dates of this event')}</option><option value="one">{t('Only {date}',{date:format({dateStyle:'medium'}).format(at.of_ms)})}</option></select></Field>}
  <Field label={t('Title')}><input className="dz-input" name="event-title" required maxLength={120} dir="auto" value={e.title} onChange={x=>put({title:x.target.value})}/></Field>
  <Switch label={t('Whole day')} on={e.all_day} change={on=>put(on?{all_day:true,start_ms:midnight(e.start_ms),end_ms:midnight(e.end_ms-1,1)}:{all_day:false,start_ms:midnight(e.start_ms)+9*3_600_000,end_ms:midnight(e.start_ms)+10*3_600_000})}/>
  <div className="dz-columns"><Field label={t('Begins')}><input className="dz-input" name="event-start" required type={e.all_day?'date':'datetime-local'} value={local(e.start_ms).slice(0,e.all_day?10:16)} onChange={x=>begin(x.target.value)}/></Field>
   <Field label={e.all_day?t('Last day'):t('Ends')}><input className="dz-input" name="event-end" required type={e.all_day?'date':'datetime-local'} min={local(e.start_ms).slice(0,e.all_day?10:16)} value={local(e.all_day?midnight(e.end_ms,-1):e.end_ms).slice(0,e.all_day?10:16)} onChange={x=>{const ms=read(x.target.value);if(!Number.isNaN(ms))put({end_ms:e.all_day?midnight(ms,1):ms})}}/></Field></div>
  <Field label={t('Place')}><input className="dz-input" name="event-place" maxLength={250} dir="auto" value={e.place} onChange={x=>put({place:x.target.value})}/></Field>
  <div className="dz-columns">{!one&&<Field label={t('Repeats')}><select className="dz-input" name="event-repeat" value={e.repeat?.every??''} onChange={x=>repeat(x.target.value)}><option value="">{t('Never')}</option>{(['day','week','month','year'] as const).map(k=><option key={k} value={k}>{label(`repeat_${k}`)}</option>)}</select></Field>}
   <Field label={t('Remind me')}><select className="dz-input" name="event-remind" value={e.remind??''} onChange={x=>put({remind:x.target.value===''?null:+x.target.value})}><option value="">{t('Never')}</option>{[...new Set([0,5,15,60,1440,...(e.remind===null?[]:[e.remind])])].map(n=><option key={n} value={n}>{n?t('{n} minutes before',{n}):t('When it begins')}</option>)}</select></Field></div>
  {e.repeat&&<fieldset className="dz-repeat"><legend>{t('How it repeats')}</legend>
   <div className="dz-columns"><Field label={t(({day:'Days from one to the next',week:'Weeks from one to the next',month:'Months from one to the next',year:'Years from one to the next'} as const)[e.repeat.every])}><input className="dz-input" name="event-interval" type="number" min={1} max={400} value={e.repeat.interval} onChange={x=>change({interval:Math.min(400,Math.max(1,Math.round(+x.target.value)||1))})}/></Field>
    {(e.repeat.every==='month'||e.repeat.every==='year')&&<Field label={t('Which day')}><select className="dz-input" name="event-within" value={inMonth(e.repeat)??'own'} onChange={x=>within(x.target.value)}>{inMonth(e.repeat)===null&&<option value="own" disabled>{t('As in the file')}</option>}{choices(e.start_ms).map(c=><option key={c.key} value={c.key}>{c.key==='date'?t('on day {n}',{n:new Date(e.start_ms).getDate()}):c.key==='end'?t('on the last day of the month'):t('on the {nth} {day}',{nth:label(`nth_${c.key}`),day:weekday(own)})}</option>)}</select></Field>}</div>
   {e.repeat.every==='week'&&<div className="dz-weekdays">{[0,1,2,3,4,5,6].map(d=><label className="dz-check" key={d}><input type="checkbox" name={`event-day-${d}`} checked={(e.repeat!.days.length?e.repeat!.days:[own]).includes(d)} onChange={()=>toggle(d)}/> {weekday(d)}</label>)}</div>}
   <div className="dz-columns"><Field label={t('It ends')}><select className="dz-input" name="event-until" value={e.repeat.count?'count':e.repeat.until_ms!==null?'date':''} onChange={x=>change(x.target.value==='count'?{count:10,until_ms:null}:x.target.value==='date'?{count:null,until_ms:midnight(e.start_ms,365)-1000}:{count:null,until_ms:null})}><option value="">{t('Never')}</option><option value="count">{t('After a number of times')}</option><option value="date">{t('On a date')}</option></select></Field>
    {e.repeat.count!==null&&<Field label={t('Number of times')}><input className="dz-input" name="event-count" type="number" min={1} max={10000} value={e.repeat.count} onChange={x=>change({count:Math.min(10000,Math.max(1,Math.round(+x.target.value)||1))})}/></Field>}
    {e.repeat.until_ms!==null&&<Field label={t('Last possible day')}><input className="dz-input" name="event-until-date" type="date" required min={local(e.start_ms).slice(0,10)} value={local(e.repeat.until_ms).slice(0,10)} onChange={x=>{const ms=new Date(`${x.target.value}T00:00`).getTime();if(!Number.isNaN(ms))change({until_ms:midnight(ms,1)-1000})}}/></Field>}</div>
   <p className="dz-muted" role="status">{spoken(e.repeat,e.start_ms)}</p>{e.except.length>0&&<p className="dz-muted">{t('{n} single dates are left out. They come back when you change the repeat.',{n:e.except.length})}</p>}{!!e.moved?.length&&<p className="dz-muted">{t('{n} single dates are different. They become like the others when you change the repeat.',{n:e.moved.length})}</p>}</fieldset>}
  <Field label={t('Note')}><textarea className="dz-input" name="event-note" rows={3} maxLength={5000} dir="auto" value={e.note} onChange={x=>put({note:x.target.value})}/></Field>
  <footer className="dz-actions">{one&&<Button kind="danger" disabled={busy} onClick={()=>void only(null,true)}>{t('Leave out this date')}</Button>}{one&&at?.series&&<Button disabled={busy} onClick={()=>void only(null,false)}>{t('Like the other dates again')}</Button>}{at&&!one&&<Button kind="danger" disabled={busy} onClick={()=>void confirm({title:t('Delete this event?'),body:e.repeat?t('All its repeats are deleted as well.'):e.title,action:t('Delete'),danger:true}).then(ok=>{if(ok)void run({do:'delete_event',id:at.id})})}>{t('Delete')}</Button>}<Button onClick={close}>{t('Cancel')}</Button><Button kind="primary" type="submit" disabled={busy||e.end_ms<e.start_ms}>{t('Save')}</Button></footer></form></Dialog>;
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
  {[0,1,2,3,4,5,6].map(n=>{const from=midnight(week,n),to=midnight(week,n+1),mine=s.events.filter(e=>e.at_ms<to&&(e.until_ms>from||e.at_ms>=from));return !!mine.length&&<div key={n}><h3>{day(from)}</h3><div className="dz-list">{mine.map(e=><button type="button" className="dz-list-row" key={e.id+e.at_ms} onClick={()=>setOpen(e)}><Icon name={e.of_ms!=null?'retry':'clock'}/><span><strong dir="auto">{e.event.title}</strong><small>{e.event.all_day?t('Whole day'):`${clock(e.at_ms)} – ${clock(e.until_ms)}`}{e.event.place&&<> · <bdi>{e.event.place}</bdi></>}{e.series&&<> · {t('Different from the other dates')}</>}</small></span></button>)}</div></div>})}
  {!s.events.length&&<p className="dz-muted">{t('No events in this week.')}</p>}
  <input ref={picker} type="file" name="calendar-file" accept=".ics,text/calendar" hidden onChange={e=>{const f=e.target.files?.[0];e.target.value='';if(f)void read(f)}}/>
  <div className="dz-actions"><Button icon="plus" onClick={()=>setOpen('new')}>{t('New event')}</Button><Button onClick={()=>picker.current?.click()}>{t('Read an .ics file')}</Button><Button icon="download" disabled={!s.total} title={s.total?undefined:t('There is no event to save.')} onClick={save}>{t('Save as an .ics file')}</Button></div></>}
  {open&&<EventForm at={open==='new'?null:open} start={Math.max(week,midnight(Date.now()))+9*3_600_000} close={()=>setOpen(null)} done={state.reload}/>}
  {file&&<Dialog title={t('Add these events?')} onClose={()=>setFile(null)}><p>{t('{n} events were read.',{n:file.events.length})}</p><ul>{file.events.slice(0,5).map((e,i)=><li key={i}><bdi>{e.title}</bdi> · {date(e.start_ms)}</li>)}</ul>
   {!!file.skipped&&<p className="dz-warn"><Icon name="alert"/><span>{t('{n} entries are cancelled or have no readable time and are left out.',{n:file.skipped})}</span></p>}{!!file.rules&&<p className="dz-warn"><Icon name="alert"/><span>{t('{n} events repeat in a way DAKZO cannot follow. Only their first date is added.',{n:file.rules})}</span></p>}{!!file.zones.length&&<p className="dz-warn"><Icon name="alert"/><span>{t('Unknown time zones: {list}. Their times are read as times of this computer.',{list:file.zones.join(', ')})}</span></p>}
   <footer className="dz-actions"><Button onClick={()=>setFile(null)}>{t('Cancel')}</Button><Button kind="primary" disabled={!file.events.length} onClick={bring}>{t('Add them')}</Button></footer></Dialog>}
 </section>;
}
