import React,{useEffect,useState} from 'react';
import {explain,t} from './i18n';
import {work} from './ProjectTools';
import {Button,Dialog,Failed,Icon,useAct,useApp,useLoad} from './ui';

type State={results:{used:number;liked:number;disliked:number;unfinished:number;failed_tests:number;followed:number};enough:boolean;fewest:number;content:string;draft:{content:string;why:string;model:string}|null;running:boolean;error:string|null};
const sha=async(text:string)=>[...new Uint8Array(await crypto.subtle.digest('SHA-256',new TextEncoder().encode(text)))].map(b=>b.toString(16).padStart(2,'0')).join('');
/** A better wording for one saved prompt, learned from what its uses led to. */
export function Better({id,name,close}:{id:string;name:string;close:()=>void}){
 const {version,status,toast}=useApp(),act=useAct(),state=useLoad(()=>work<State>({do:'better',id}),[id,version]),s=state.data,[busy,setBusy]=useState(false),again=state.reload,running=!!s?.running;
 useEffect(()=>{if(!running)return;const timer=setInterval(again,1500);return()=>clearInterval(timer)},[running]);// eslint-disable-line react-hooks/exhaustive-deps
 const decide=async(accept:boolean)=>{setBusy(true);const done=await act(async()=>{await work({do:'decide_better',id,sha256:await sha(s!.draft!.content),accept});return true});setBusy(false);if(done){if(accept)toast(t('The new wording is in use. The old one is under Earlier versions.'),'success');close()}else again()};
 return <Dialog title={t('Better wording for {name}',{name})} onClose={close} wide>{state.error&&<Failed text={state.error} retry={again}/>}{s&&<div className="dz-better">
  <p className="dz-muted">{t('Used {n} times: {good} rated good, {bad} rated bad, {open} not finished, {tests} with a failed test, {next} followed by another message from you.',{n:s.results.used,good:s.results.liked,bad:s.results.disliked,open:s.results.unfinished,tests:s.results.failed_tests,next:s.results.followed})}</p>
  {s.error&&<p className="dz-warn"><Icon name="alert"/><span>{explain(s.error)}</span></p>}
  {!s.enough&&!s.draft&&!running&&<p className="dz-muted">{t('There is not enough to learn from yet. Send this prompt at least {n} times; after a refused draft, DAKZO waits for new results.',{n:s.fewest})}</p>}
  {running&&<p role="status">{t('A local model is writing a draft…')}</p>}
  {s.draft&&<><p>{s.draft.why}</p><div className="dz-two"><section><h3>{t('Now')}</h3><pre className="dz-letter" dir="auto" tabIndex={0} aria-label={t('Now')}>{s.content}</pre></section><section><h3>{t('Draft')}</h3><pre className="dz-letter" dir="auto" tabIndex={0} data-focus aria-label={t('Draft')}>{s.draft.content}</pre></section></div><p className="dz-muted">{t('Written by {model}. Whether it is better shows only in use.',{model:s.draft.model})}</p></>}
  <footer className="dz-actions">{s.draft?<><Button disabled={busy} onClick={()=>void decide(false)}>{t('Keep the old wording')}</Button><Button kind="primary" disabled={busy} onClick={()=>void decide(true)}>{t('Use the new wording')}</Button></>:<Button kind="primary" icon="spark" disabled={busy||running||!s.enough||!!status.blocked} onClick={()=>void act(async()=>{await work({do:'draft_better',id});again()})}>{t('Write a draft')}</Button>}</footer></div>}</Dialog>;
}
