import React,{useState} from 'react';
import {call} from './api';
import {work} from './ProjectTools';
import {date,label,t} from './i18n';
import {Button,Failed,Icon,Switch,useAct,useApp,useLoad} from './ui';

type Idea={id:string;kind:'routing'|'finder'|'back';what?:string;word?:string;mode?:string;own?:[number,number,number];tasks?:[number,number,number,number];fixed?:[number,number,number];examples?:string[]};
type State={policy:{words:Record<string,string>;finder:number};report:null|{at_ms:number;routing:{own:[number,number];corrected:number;fixed:[number,number]};finder:{own:[number,number];then?:number};context?:{needed:[number,number];unrelated:[number,number];leaks:number};progress?:Progress;ideas:Idea[]}};
type Verdict='better'|'worse'|'same'|'few';
type Kind={kind:string;now:[number,number];before:[number,number];verdict:Verdict;unknown:number;minutes:[number|null,number|null];why:[string,number][];models:[string,number,number][]};
type Progress={kinds:Kind[];marks:{what:string;value:string;ms:number;verdict:Verdict;tasks:[number,number,number,number]}[]};
/** Whole tasks from request to result, now and before. */
function Whole({p}:{p:Progress}){
 const said=(v:Verdict)=>v==='better'?t('Better than before.'):v==='worse'?t('Worse than before.'):v==='same'?t('No clear difference.'):t('Too few judged tasks to compare.');
 return <div className="dz-whole"><h3>{t('Do whole tasks turn out better?')}</h3>
  <p className="dz-muted">{t('A task counts as good if its tests passed after the last change or you rated it well, and as bad if you took it back, asked again, rated it badly or it did not finish. Everything else is not judged.')}</p>
  {!p.kinds.length&&<p className="dz-muted">{t('No finished tasks yet.')}</p>}
  {p.kinds.map(k=><div className="dz-list-row" key={k.kind}><Icon name={k.verdict==='better'?'check':k.verdict==='worse'?'alert':'file'}/><span><strong>{label(`task_${k.kind}`)}</strong>
   <small>{k.now[1]?t('{n} of the last {all} judged tasks went well.',{n:k.now[0],all:k.now[1]}):t('None of them was judged.')}{k.before[1]>0&&<> {t('Before that: {n} of {all}.',{n:k.before[0],all:k.before[1]})}</>} <b>{said(k.verdict)}</b></small>
   {k.why.length>0&&<small>{t('What went wrong')}: {k.why.map(([w,n])=>`${label(`went_${w}`)} (${n})`).join(', ')}</small>}
   {k.minutes[0]!==null&&<small>{t('A good one takes about {n} minutes.',{n:Math.max(1,Math.round(k.minutes[0]))})}{k.minutes[1]!==null&&<> {t('Before that: {n}.',{n:Math.max(1,Math.round(k.minutes[1]))})}</>}</small>}
   {k.models.length>1&&<small dir="ltr">{k.models.map(([m,n,all])=>`${m}: ${n}/${all}`).join(' · ')}</small>}
   {k.unknown>0&&<small>{t('{n} not judged',{n:k.unknown})}</small>}</span></div>)}
  {p.marks.length>0&&<><h4>{t('Before and after a change')}</h4><ul>{p.marks.map(m=><li key={m.ms}>{date(m.ms)}: {label(`mark_${m.what}`)} {m.what!=='back'&&m.what!=='finder'&&<bdi>{m.value}</bdi>} · {m.tasks[1]>0&&<>{t('after it {n} of {all} went well, before it {m} of {was}',{n:m.tasks[0],all:m.tasks[1],m:m.tasks[2],was:m.tasks[3]})}. </>}{said(m.verdict)}</li>)}</ul></>}</div>;
}
type Miss={id:string;project:string;path:string;ms:number;why:string;note:string;change:string};
/** What did not work, and is therefore told to the next task. */
function Earlier(){
 const {settings,setSetting}=useApp(),act=useAct(),on=settings.earlier!=='0',state=useLoad(()=>work<{on:boolean;items:Miss[]}>({do:'earlier'}),[on]);
 return <div className="dz-earlier"><h3>{t('What did not work')}</h3>
  <Switch label={t('Tell later tasks what did not work')} hint={t('Changes you took back, refused or rated badly, or whose tests failed. A task on the same file hears of it, and exactly the same change is held back once.')} on={on} change={v=>void setSetting('earlier',v?'1':'0')}/>
  {on&&!!state.data&&(state.data.items.length?<div className="dz-list">{state.data.items.map(m=><div className="dz-list-row" key={m.id}><Icon name="file"/><span><strong dir="ltr">{m.path}</strong><small><bdi>{m.project}</bdi> · {date(m.ms)} · {label(`miss_${m.why}`)}{m.note&&<>: <bdi>{m.note}</bdi></>}</small><small dir="ltr">{m.change}</small></span><Button onClick={()=>void act(async()=>{await work({do:'leave_out',id:m.id});state.reload()})}>{t('Leave out')}</Button></div>)}</div>:<p className="dz-muted">{t('Nothing recorded.')}</p>)}
 </div>;
}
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
  {r?.progress&&<Whole p={r.progress}/>}
  <Earlier/>
  {r?.ideas.map(i=><div className="dz-idea" key={i.id} role="group" aria-label={t('Suggestion')}><p><Icon name="spark"/> <strong>{i.kind==='routing'?t('Use {mode} mode for requests that begin with “{word}”?',{mode:label(i.mode??''),word:i.word??''}):i.kind==='back'?t('Take back what you accepted earlier: {what}?',{what:i.what==='finder'?label('mark_finder'):`${label('mark_routing')} “${i.word}”`}):t('Use the other way of searching project files?')}</strong></p>
   {i.tasks&&<p className="dz-muted">{t('Since then {n} of {all} judged tasks went well, before it {m} of {was}.',{n:i.tasks[0],all:i.tasks[1],m:i.tasks[2],was:i.tasks[3]})}</p>}
   {i.own&&<p className="dz-muted">{t('Right for {after} instead of {before} of {all} measured requests.',{before:i.own[0],after:i.own[1],all:i.own[2]})}{i.fixed&&<> {t('Fixed examples: {after} of {all}, before {before}.',{before:i.fixed[0],after:i.fixed[1],all:i.fixed[2]})}</>}</p>}
   {i.examples&&<ul>{i.examples.map((e,n)=><li key={n} dir="auto">{e}</li>)}</ul>}
   <div className="dz-actions"><Button disabled={busy} onClick={()=>void run(()=>call('decide_tuning',{id:i.id,accept:false}))}>{t('No, thanks')}</Button><Button kind="primary" disabled={busy} onClick={()=>void run(()=>call('decide_tuning',{id:i.id,accept:true}))}>{t('Accept')}</Button></div></div>)}
  {r&&!r.ideas.length&&<p className="dz-muted">{t('No improvement to suggest right now.')}</p>}
  {words.length>0&&<div className="dz-list">{words.map(([w,m])=><div className="dz-list-row" key={w}><Icon name="spark"/><span><strong dir="auto">{w}</strong><small>{label(m)}</small></span><Button kind="ghost" icon="trash" label={t('Forget “{word}”',{word:w})} disabled={busy} onClick={()=>void run(()=>call('forget_word',{word:w}))}/></div>)}</div>}
  <div className="dz-actions"><Button disabled={busy} onClick={()=>void run(()=>call('tuning',{run:true}))}>{t('Compare versions now')}</Button></div>
 </section>;
}
