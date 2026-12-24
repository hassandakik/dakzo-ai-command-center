import React,{useEffect,useRef,useState} from 'react';
import {errorCode,type Mode} from './api';
import {date,explain,label,t,weekday} from './i18n';
import {work} from './ProjectTools';
import {afterTriggerSave,triggerWriter} from './trigger-save';
import {Button,Dialog,Failed,Field,Icon,Switch,useAct,useApp,useLoad} from './ui';

type Rule={when:'monthly';day:number;minutes:number;except?:string[]}|{when:'nth';week:number;weekday:number;minutes:number;except?:string[]}|{when:'weekdays';days:number[];minutes:number;except?:string[]}|{when:'yearly';month:number;day:number;minutes:number;except?:string[]}|{when:'dates';dates:string[];minutes:number}|{when:'commit'|'task_failed'|'task_done'|'check_found'|'release_unhealthy'}|{when:'file';path:string};
type When=Rule['when'];
type Draft={id?:string;name:string;prompt:string;mode:Mode;project_id:string|null;rule:Rule;catch_up:number|boolean;enabled:number|boolean};
type Row=Draft&{id:string;project:string|null;next_ms:number|null;last_ms:number|null;conversation_id:string|null};
const CALENDAR:When[]=['monthly','nth','weekdays','yearly','dates'],EVENTS:When[]=['commit','file','task_failed','task_done','check_found','release_unhealthy'];
const pad=(n:number)=>String(n).padStart(2,'0'),clockOf=(m:number)=>`${pad(Math.floor(m/60))}:${pad(m%60)}`;
const month=(m:number)=>new Intl.DateTimeFormat(document.documentElement.lang||'en',{month:'long',timeZone:'UTC'}).format(Date.UTC(2023,m-1,1));
const week=(n:number)=>n===0?t('last'):`${n}.`;
const start=(when:When):Rule=>when==='monthly'?{when,day:1,minutes:540}:when==='nth'?{when,week:1,weekday:1,minutes:540}:when==='weekdays'?{when,days:[1,2,3,4,5],minutes:540}:when==='yearly'?{when,month:1,day:1,minutes:540}:when==='dates'?{when,dates:[],minutes:540}:when==='file'?{when,path:''}:{when};
export function said(r:Rule):string{
 const time='minutes' in r?clockOf(r.minutes):'';
 switch(r.when){
  case 'monthly':return r.day?t('Day {day} of every month at {time}',{day:r.day,time}):t('Last day of every month at {time}',{time});
  case 'nth':return t('Every month: {week} {day} at {time}',{week:week(r.week),day:weekday(r.weekday),time});
  case 'weekdays':return `${[...r.days].sort().map(weekday).join(', ')} · ${time}`;
  case 'yearly':return `${r.day} ${month(r.month)} · ${time}`;
  case 'dates':return `${r.dates.join(', ')} · ${time}`;
  case 'file':return `${label('on_file')}: ${r.path}`;
  default:return label(`on_${r.when}`);
 }
}
/** Tasks that start on calendar days or because something happened. */
export function Triggers(){
 const {projects,go,confirm,toast,version,status}=useApp(),act=useAct(),all=useLoad(()=>work<Row[]>({do:'triggers'}),[version]),[draft,setDraft]=useState<Draft|null>(null),[times,setTimes]=useState<number[]|string|null>(null);
 const writer=useRef(triggerWriter()).current,[saving,setSaving]=useState(false);
 const close=()=>{if(!writer.busy)setDraft(null)};
 const set=(change:Partial<Draft>)=>{if(!writer.busy)setDraft(d=>d&&{...d,...change})},rule=draft?.rule,change=(more:object)=>set({rule:{...rule,...more} as Rule});
 const key=rule&&CALENDAR.includes(rule.when)?JSON.stringify(rule):'';
 useEffect(()=>{setTimes(null);if(!key)return;let live=true;const timer=setTimeout(()=>void work<number[]>({do:'preview_trigger',rule:JSON.parse(key)}).then(x=>{if(live)setTimes(x)},e=>{if(live)setTimes(explain(errorCode(e)))}),250);return()=>{live=false;clearTimeout(timer)}},[key]);
 const save=(d:Draft,editor=true)=>act(()=>writer.run(async()=>{
  setSaving(true);
  try{
   let value=d;
   if(!editor){
    const current=(await work<Row[]>({do:'triggers'})).find(x=>x.id===d.id);
    if(!current){all.reload();return}
    value={...current,enabled:d.enabled};
   }
   await work({do:'save_trigger',id:value.id??null,name:value.name,prompt:value.prompt,mode:value.mode,project_id:value.project_id,rule:value.rule,catch_up:!!value.catch_up,enabled:!!value.enabled});
   setDraft(current=>afterTriggerSave(current,d,editor));all.reload();toast(t('Saved'),'success');
  }finally{setSaving(false)}
 }));
 const days=(text:string)=>text.split(/[\s,;،]+/).filter(Boolean),needs=rule&&(rule.when==='commit'||rule.when==='file')&&!draft?.project_id;
 return <section className="dz-triggers" aria-busy={saving}><div className="dz-row"><h2 className="dz-grow">{t('By calendar or event')}</h2><Button icon="plus" disabled={saving} onClick={()=>{if(!writer.busy)setDraft({name:'',prompt:'',mode:'ask',project_id:null,rule:start('monthly'),catch_up:1,enabled:1})}}>{t('New trigger')}</Button></div>
  <p className="dz-muted">{t('Several missed times or events start the task only once.')}</p>
  {all.error&&<Failed text={all.error} retry={all.reload}/>}{all.data?.length===0&&<p className="dz-muted">{t('No triggers yet. Example: a review after every new commit, or a report on the last day of the month.')}</p>}
  <div className="dz-list">{all.data?.map(x=><div className="dz-list-row" key={x.id}><Icon name={EVENTS.includes(x.rule.when)?'pulse':'clock'}/><span><strong dir="auto">{x.name}</strong><small>{said(x.rule)} · {label(x.mode)}{x.project&&<> · {x.project}</>}</small><small>{x.enabled?x.next_ms?t('Next: {time}',{time:date(x.next_ms)}):t('Waits for the event'):t('Off')}{x.last_ms&&<> · {t('Last: {time}',{time:date(x.last_ms)})}</>}</small></span>
   <Switch label={t('Enabled')} on={!!x.enabled} change={on=>{if(!all.loading&&!writer.busy)void save({...x,enabled:on},false)}}/>
   <Button kind="ghost" icon="play" disabled={!!status.blocked||saving||all.loading} label={t('Start “{name}” now',{name:x.name})} onClick={()=>void act(async()=>{const r=await work<{conversation_id:string}>({do:'start_trigger',id:x.id});go({view:'chat',id:r.conversation_id})})}/><Button kind="ghost" icon="history" disabled={!x.conversation_id} title={x.conversation_id?t('Open results'):t('It has not run yet')} label={t('Open results')} onClick={()=>go({view:'chat',id:x.conversation_id!})}/><Button kind="ghost" icon="edit" label={t('Edit “{name}”',{name:x.name})} disabled={saving||all.loading} onClick={()=>{if(!writer.busy)setDraft(x)}}/>
   <Button kind="ghost" icon="trash" disabled={saving||all.loading} label={t('Delete “{name}”',{name:x.name})} onClick={()=>void confirm({title:t('Delete this trigger?'),body:x.name,action:t('Delete'),danger:true}).then(ok=>{if(ok)void act(async()=>{await work({do:'delete_trigger',id:x.id});all.reload()})})}/></div>)}</div>
  {draft&&rule&&<Dialog title={draft.id?t('Edit trigger'):t('New trigger')} onClose={close}><form onSubmit={e=>{e.preventDefault();void save(draft)}}><fieldset disabled={saving} style={{border:0,padding:0,margin:0,minWidth:0}}>
   <Field label={t('Name')}><input className="dz-input" name="name" required maxLength={100} dir="auto" value={draft.name} onChange={e=>set({name:e.target.value})}/></Field>
   <Field label={t('What should DAKZO do?')}><textarea className="dz-input" name="prompt" required rows={3} dir="auto" value={draft.prompt} onChange={e=>set({prompt:e.target.value})}/></Field>
   <div className="dz-columns"><Field label={t('Starts')}><select className="dz-input" name="when" value={rule.when} onChange={e=>set({rule:start(e.target.value as When)})}><optgroup label={t('Calendar')}>{CALENDAR.map(k=><option key={k} value={k}>{label(`on_${k}`)}</option>)}</optgroup><optgroup label={t('Event')}>{EVENTS.map(k=><option key={k} value={k}>{label(`on_${k}`)}</option>)}</optgroup></select></Field>
    {rule.when==='monthly'&&<Field label={t('Day of the month')}><select className="dz-input" name="day" value={rule.day} onChange={e=>change({day:Number(e.target.value)})}>{Array.from({length:31},(_,i)=><option key={i+1} value={i+1}>{i+1}</option>)}<option value={0}>{t('Last day')}</option></select></Field>}
    {rule.when==='nth'&&<><Field label={t('Which one')}><select className="dz-input" value={rule.week} onChange={e=>change({week:Number(e.target.value)})}>{[1,2,3,4,0].map(n=><option key={n} value={n}>{week(n)}</option>)}</select></Field><Field label={t('Day')}><select className="dz-input" value={rule.weekday} onChange={e=>change({weekday:Number(e.target.value)})}>{[0,1,2,3,4,5,6].map(d=><option key={d} value={d}>{weekday(d)}</option>)}</select></Field></>}
    {rule.when==='yearly'&&<><Field label={t('Month')}><select className="dz-input" value={rule.month} onChange={e=>change({month:Number(e.target.value)})}>{Array.from({length:12},(_,i)=><option key={i+1} value={i+1}>{month(i+1)}</option>)}</select></Field><Field label={t('Day of the month')}><input className="dz-input" type="number" min={1} max={31} required value={rule.day} onChange={e=>change({day:Number(e.target.value)})}/></Field></>}
    {'minutes' in rule&&<Field label={t('Time')}><input className="dz-input" type="time" required value={clockOf(rule.minutes)} onChange={e=>{const [h,m]=e.target.value.split(':').map(Number);if(Number.isFinite(h)&&Number.isFinite(m))change({minutes:h*60+m})}}/></Field>}
    {rule.when==='file'&&<Field label={t('File in the project')}><input className="dz-input" name="path" dir="ltr" required value={rule.path} onChange={e=>change({path:e.target.value})}/></Field>}</div>
   {rule.when==='weekdays'&&<fieldset className="dz-choice"><legend>{t('Days')}</legend>{[1,2,3,4,5,6,0].map(d=><label key={d}><input type="checkbox" checked={rule.days.includes(d)} onChange={()=>change({days:rule.days.includes(d)?rule.days.filter(x=>x!==d):[...rule.days,d]})}/><span>{weekday(d)}</span></label>)}</fieldset>}
   {rule.when==='dates'&&<Dates label={t('Dates, such as 2027-01-31')} value={rule.dates} change={dates=>change({dates})} split={days} required/>}
   {'minutes' in rule&&rule.when!=='dates'&&<Dates label={t('Not on these dates (optional)')} value={rule.except??[]} change={except=>change({except})} split={days}/>}
   {typeof times==='string'?<p className="dz-warn">{times}</p>:times&&<p className="dz-muted" data-times>{times.length?`${t('Next times')}: ${times.map(date).join(' · ')}`:t('This never happens. Choose other days.')}</p>}
   <div className="dz-columns"><Field label={t('Mode')}><select className="dz-input" value={draft.mode} onChange={e=>set({mode:e.target.value as Mode})}>{(['ask','plan','review'] as const).map(m=><option key={m} value={m}>{label(m)}</option>)}</select></Field>
    <Field label={t('Project')}><select className="dz-input" name="project" value={draft.project_id??''} onChange={e=>set({project_id:e.target.value||null})}><option value="">{t('No project')}</option>{projects.map(p=><option key={p.id} value={p.id}>{p.name}</option>)}</select></Field></div>
   {needs&&<p className="dz-warn">{explain('TRIGGER_NEEDS_PROJECT')}</p>}
   <Switch label={t('Make up for it once if DAKZO was closed')} on={!!draft.catch_up} change={on=>set({catch_up:on})}/>
   <footer className="dz-actions"><Button onClick={close}>{t('Cancel')}</Button><Button kind="primary" type="submit" disabled={!!needs||saving}>{t('Save')}</Button></footer></fieldset></form></Dialog>}</section>;
}
function Dates({label,value,change,split,required}:{label:string;value:string[];change:(v:string[])=>void;split:(text:string)=>string[];required?:boolean}){
 const [text,setText]=useState(value.join(', '));
 return <Field label={label}><input className="dz-input" dir="ltr" required={required} value={text} onChange={e=>{setText(e.target.value);change(split(e.target.value))}}/></Field>;
}
