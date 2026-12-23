import React,{useEffect,useState} from 'react';
import {call} from './api';
import {bytes} from './logic';
import {date,explain,t} from './i18n';
import {Button,Failed,Field,Icon,useAct,useApp,useLoad} from './ui';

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
