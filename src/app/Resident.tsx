import React,{useEffect,useState} from 'react';
import {call,type Health} from './api';
import {bytes} from './logic';
import {date,explain,t} from './i18n';
import {Button,Failed,Field,Icon,Switch,useAct,useApp,useLoad} from './ui';

type Loaded={name:string;size:number;ours:boolean;answers:boolean};
/** Models that take memory now, how long they stay, and a way to end that. */
export function Resident(){
 const {settings,setSetting,status}=useApp(),act=useAct(),all=useLoad(()=>call<Loaded[]>('resident'),[]),[busy,setBusy]=useState(false);
 const again=all.reload;
 useEffect(()=>{const timer=setInterval(again,10_000);return()=>clearInterval(timer)},[]);// eslint-disable-line react-hooks/exhaustive-deps
 const unload=(model:string)=>void act(async()=>{setBusy(true);try{await call('unload',{model})}finally{setBusy(false);again()}});
 return <><Field label={t('Keep an AI model ready after an answer')} hint={t('The next answer starts sooner while the model stays in memory. When memory runs short and nothing is running, DAKZO lets its models go at once.')}><select className="dz-input dz-keep" value={settings.keep_minutes||'10'} onChange={e=>void setSetting('keep_minutes',e.target.value)}>{['2','10','30','60'].map(n=><option key={n} value={n}>{t('{n} minutes',{n})}</option>)}</select></Field>
  {!!all.data?.length&&<div className="dz-list dz-resident">{all.data.map(m=><div className="dz-list-row" key={m.name}><Icon name="brain"/><span><strong dir="ltr">{m.name}</strong><small>{t('In memory now')}{m.size>0&&<> · {bytes(m.size)}</>}{!m.ours&&<> · {t('not loaded by DAKZO since it started')}</>}</small></span>{m.answers&&<Button disabled={busy||status.active.length>0} title={status.active.length>0?t('Tasks are running'):undefined} onClick={()=>unload(m.name)}>{t('Free the memory')}</Button>}</div>)}</div>}</>;
}
/** How much of the processor and memory the AI may take. */
export function Pace({health,refresh}:{health:Health|null;refresh:()=>void}){
 const {settings,setSetting}=useApp(),p=health?.pace,set=(k:string,v:string)=>void setSetting(k,v).then(refresh,()=>{});
 const on=settings.behind!=='0',b=p?.behind,now=!b?'':!b.seen?t('DAKZO cannot see an Ollama process on this computer now.'):on?b.low===b.seen?t('Now: Ollama steps back for other programs.'):t('It takes effect with the next answer. At night it is not used.'):b.low?t('Ollama still steps back until it is started again.'):t('Now: Ollama is treated like every other program.');
 return <><Switch label={t('Other programs come first')} hint={t('Ollama gets the processor only when nothing else needs it, so your other programs stay quick. A free computer answers as fast as before.')} on={on} change={v=>set('behind',v?'1':'0')}/>
  {b&&<p className="dz-muted dz-behind">{now}</p>}
  {b&&(b.can_limit?<Field label={t('Most of the processor Ollama may take')} hint={b.limit?t('Now: Windows holds Ollama at {n}% at most.',{n:b.limit}):t('A hard limit that Windows keeps, also on a free computer, so answers take longer. Not at night. It ends when DAKZO is closed.')}><select className="dz-input dz-cap" value={settings.cpu_cap??''} onChange={e=>set('cpu_cap',e.target.value)}><option value="">{t('No limit')}</option>{['75','50','25'].map(n=><option key={n} value={n}>{n}%</option>)}</select></Field>:<p className="dz-muted">{t('An exact limit in percent is available on Windows only.')}</p>)}
  <Field label={t('Processor for the AI')} hint={!p?undefined:p.threads===null?t('Now: no limit. Ollama decides by itself.'):t('Now: {n} threads on a computer with {all} processors.',{n:p.threads,all:p.processors})}><select className="dz-input dz-budget" value={settings.cpu_budget??''} onChange={e=>set('cpu_budget',e.target.value)}><option value="">{t('Automatic: less on battery')}</option><option value="full">{t('No limit')}</option><option value="balanced">{t('Leave room for other programs')}</option><option value="gentle">{t('Gentle: slow answers, quiet computer')}</option></select></Field>
  <Field label={t('Memory to keep free for other programs')} hint={t('Automatic choice prefers a model that leaves this much free, and DAKZO lets idle models go first. A model you choose yourself is still used.')}><select className="dz-input dz-reserve" value={settings.reserve_gb??''} onChange={e=>set('reserve_gb',e.target.value)}><option value="">{p?t('Automatic ({n})',{n:bytes(p.reserve)}):t('Automatic')}</option>{['1','2','4','8','16'].map(n=><option key={n} value={n}>{n} GB</option>)}</select></Field></>;
}
/** Hours in which nobody uses the computer. */
export function Night({health,refresh}:{health:Health|null;refresh:()=>void}){
 const {settings,setSetting}=useApp(),on=settings.night==='1';
 const set=async(k:string,v:string)=>{await setSetting(k,v)},turn=async(v:boolean)=>{if(v){if(!settings.night_from)await set('night_from','23:00');if(!settings.night_to)await set('night_to','07:00')}await set('night',v?'1':'0');refresh()};
 return <><Switch label={t('Work harder at night')} hint={t('While plugged in, the AI uses the whole processor, as many tasks run as fit, and DAKZO keeps the computer awake for due work. It stays quiet and pauses at 80 °C. On battery, background work waits. In the morning one notification sums it up.')} on={on} change={v=>void turn(v).catch(()=>{})}/>
  {on&&<><div className="dz-columns dz-night">{([['night_from',t('From')],['night_to',t('Until')]] as const).map(([k,name])=><Field key={k} label={name}><input className="dz-input" type="time" required value={settings[k]??''} onChange={e=>{if(e.target.value)void set(k,e.target.value).then(refresh,()=>{})}}/></Field>)}</div>{health?.pace?.night&&<p className="dz-muted">{t('The night settings are in use now.')}</p>}</>}</>;
}
type State={state:'ready'|'resting'|'stopped';jobs:number;restarts:number;seen:{ms:number;what:string}[]};
/** The separate process that opens documents from others. */
export function Reader(){
 const state=useLoad(()=>call<State>('worker',{}),[]),act=useAct(),{toast}=useApp(),[busy,setBusy]=useState(false),s=state.data;
 const what=(k:string)=>k==='crashed'?t('It ended unexpectedly'):k==='frozen'?t('It stopped answering'):k==='too_slow'?t('A document took too long'):k==='given_up'?t('Not started again after several failures'):t('It could not be started');
 const check=()=>void act(async()=>{setBusy(true);try{await call('worker',{check:true});toast(t('The document reader works'),'success')}finally{setBusy(false);state.reload()}});
 return <section className="dz-connection dz-reader"><Icon name="file" size={22}/><div><h2>{t('Document reader')}{s&&<span className={`dz-tag is-${s.state==='stopped'?'error':'on'}`}>{s.state==='stopped'?t('Stopped'):t('Ready')}</span>}</h2>
  <p>{t('Opens PDF and Office files in a separate process, so a damaged or hostile file cannot stop DAKZO. It starts when needed and starts again after a failure.')}</p>
  {state.error&&<Failed text={state.error} retry={state.reload}/>}
  {s&&s.state==='stopped'&&<p>{explain('WORKER_STOPPED')}</p>}
  {!!s?.seen.length&&<details><summary>{t('What happened')}</summary><ul>{s.seen.map((e,i)=><li key={i}>{date(e.ms)} · {what(e.what)}</li>)}</ul></details>}
  <Button disabled={busy} onClick={check}>{busy?t('Checking…'):t('Test it')}</Button></div></section>;
}
