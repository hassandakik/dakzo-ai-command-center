import React,{useState} from 'react';
import {call} from './api';
import {date,label,t} from './i18n';
import {Button,Failed,Icon,useAct,useLoad} from './ui';

type Idea={id:string;kind:'routing'|'finder';word?:string;mode?:string;own:[number,number,number];fixed?:[number,number,number];examples?:string[]};
type State={policy:{words:Record<string,string>;finder:number};report:null|{at_ms:number;routing:{own:[number,number];corrected:number;fixed:[number,number]};finder:{own:[number,number];then?:number};context?:{needed:[number,number];unrelated:[number,number];leaks:number};ideas:Idea[]}};
/** Measured suggestions from the owner's corrections. Nothing changes without a click. */
export function Learning(){
 const act=useAct(),state=useLoad(()=>call<State>('tuning',{run:false}),[]),[busy,setBusy]=useState(false),s=state.data,r=s?.report;
 const run=async(work:()=>Promise<unknown>)=>{setBusy(true);await act(async()=>{await work()});setBusy(false);state.reload()};
 const words=Object.entries(s?.policy.words??{});
 return <section><h2>{t('Learning from your corrections')}</h2>
  <p className="dz-muted">{t('When you repeat a request in another mode, DAKZO notes it. Once a day it compares possible improvements with the present version, on this computer. Approvals and safety rules are never part of this.')}</p>
  {state.error&&<Failed text={state.error} retry={state.reload}/>}
  {r&&<dl className="dz-facts">
   <div><dt>{t('Mode chosen as you wanted')}</dt><dd>{r.routing.own[1]?t('{n} of {all} of your requests',{n:r.routing.own[0],all:r.routing.own[1]}):t('No requests to measure yet')}</dd></div>
   <div><dt>{t('Fixed examples')}</dt><dd>{t('{n} of {all}',{n:r.routing.fixed[0],all:r.routing.fixed[1]})}</dd></div>
   <div><dt>{t('Search found the edited file')}</dt><dd>{r.finder.own[1]?t('{n} of {all}',{n:r.finder.own[0],all:r.finder.own[1]}):t('No edits to measure yet')}{!!r.finder.then&&<><br/><small>{t('{n} of them measured on the files as they were when you asked, from Git.',{n:r.finder.then})}</small></>}</dd></div>
   {r.context&&<div><dt>{t('Text sent along with a question')}</dt><dd>{t('{n} of {all} examples had the file they need; {away} of {other} unrelated files stayed out.',{n:r.context.needed[0],all:r.context.needed[1],away:r.context.unrelated[0],other:r.context.unrelated[1]})} {r.context.leaks?t('Private text was shown in {n} examples.',{n:r.context.leaks}):t('No private text was shown.')}</dd></div>}
   <div><dt>{t('Last compared')}</dt><dd>{date(r.at_ms)}</dd></div></dl>}
  {r?.ideas.map(i=><div className="dz-idea" key={i.id} role="group" aria-label={t('Suggestion')}><p><Icon name="spark"/> <strong>{i.kind==='routing'?t('Use {mode} mode for requests that begin with “{word}”?',{mode:label(i.mode??''),word:i.word??''}):t('Use the other way of searching project files?')}</strong></p>
   <p className="dz-muted">{t('Right for {after} instead of {before} of {all} measured requests.',{before:i.own[0],after:i.own[1],all:i.own[2]})}{i.fixed&&<> {t('Fixed examples: {after} of {all}, before {before}.',{before:i.fixed[0],after:i.fixed[1],all:i.fixed[2]})}</>}</p>
   {i.examples&&<ul>{i.examples.map((e,n)=><li key={n} dir="auto">{e}</li>)}</ul>}
   <div className="dz-actions"><Button disabled={busy} onClick={()=>void run(()=>call('decide_tuning',{id:i.id,accept:false}))}>{t('No, thanks')}</Button><Button kind="primary" disabled={busy} onClick={()=>void run(()=>call('decide_tuning',{id:i.id,accept:true}))}>{t('Accept')}</Button></div></div>)}
  {r&&!r.ideas.length&&<p className="dz-muted">{t('No improvement to suggest right now.')}</p>}
  {words.length>0&&<div className="dz-list">{words.map(([w,m])=><div className="dz-list-row" key={w}><Icon name="spark"/><span><strong dir="auto">{w}</strong><small>{label(m)}</small></span><Button kind="ghost" icon="trash" label={t('Forget “{word}”',{word:w})} disabled={busy} onClick={()=>void run(()=>call('forget_word',{word:w}))}/></div>)}</div>}
  <div className="dz-actions"><Button disabled={busy} onClick={()=>void run(()=>call('tuning',{run:true}))}>{t('Compare versions now')}</Button></div>
 </section>;
}
