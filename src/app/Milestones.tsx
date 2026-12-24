import React,{useState} from 'react';
import {call,type Goal} from './api';
import {date,explain,label,t} from './i18n';
import {work} from './ProjectTools';
import {Button,Dialog,Failed,Field,Icon,Switch,useAct,useApp,useLoad} from './ui';

const PARTS=['steps','changes','tests','blockers','next'] as const;
type Config={on:boolean;every:number;finished:boolean;blocked:boolean;parts:string[];projects:string[]};
type Step={title:string;error:string|null;conversation_id:string|null;run:string|null;ended_ms:number|null;files:string[]|null;commits:string[]|null;tests:{title:string;status:string;error:string|null}[]|null};
type Data={title:string;project:string|null;why:string;done:number;before:number;total:number;parts:string[];steps?:Step[];blockers?:{title:string;error:string|null;conversation_id:string|null}[];next?:string[]};
type State={config:Config;reports:{id:string;name:string;data:Data;created_ms:number}[]};

function Details({d}:{d:Data}){
 const {go}=useApp(),shown=(k:string)=>d.parts.includes(k);
 return <div>{d.steps&&<><h3>{t('Finished steps')}</h3>{d.steps.length?<ul>{d.steps.map((s,i)=><li key={i}><strong dir="auto">{s.title}</strong> {s.ended_ms&&<small className="dz-muted">{date(s.ended_ms)}</small>} {s.conversation_id&&<Button kind="ghost" onClick={()=>go({view:'chat',id:s.conversation_id!})}>{t('Open chat')}</Button>}
   {(shown('changes')||shown('tests'))&&<ul>{s.files?.map(f=><li key={f}><bdi dir="ltr">{f}</bdi></li>)}{s.commits?.map(c=><li key={c} dir="auto">{c}</li>)}{s.tests?.map((x,n)=><li key={n}>{x.status==='done'?t('Test passed'):t('Test failed')}{x.error&&` · ${explain(x.error)}`}</li>)}
    {!s.files?.length&&!s.commits?.length&&!s.tests?.length&&<li className="dz-muted">{t('No change or test is recorded for this step.')}</li>}</ul>}</li>)}</ul>:<p className="dz-muted">{t('No step is finished yet.')}</p>}</>}
  {d.blockers&&<><h3>{t('What stops it')}</h3>{d.blockers.length?<ul>{d.blockers.map((b,i)=><li key={i}><strong dir="auto">{b.title}</strong>{b.error&&`: ${explain(b.error)}`}</li>)}</ul>:<p className="dz-muted">{t('Nothing is blocked.')}</p>}</>}
  {d.next&&<><h3>{t('Next steps')}</h3>{d.next.length?<ul>{d.next.map((n,i)=><li key={i} dir="auto">{n}</li>)}</ul>:<p className="dz-muted">{t('No step is left.')}</p>}</>}</div>;
}
/** Reports at the points the owner chose, and the choice itself. */
export function Milestones(){
 const {version,projects,go}=useApp(),act=useAct(),state=useLoad(()=>work<State>({do:'milestones'}),[version]),goals=useLoad(()=>call<Goal[]>('goals'),[version]),[edit,setEdit]=useState<Config|null>(null),[open,setOpen]=useState<string|null>(null),[goal,setGoal]=useState(''),s=state.data;
 if(!s)return state.error?<Failed text={state.error} retry={state.reload}/>:<p className="dz-muted">{t('Loading…')}</p>;
 const one=s.reports.find(r=>r.id===open),names:Record<string,string>={steps:t('Finished steps'),changes:t('Changed files and commits'),tests:t('Tests'),blockers:t('What stops it'),next:t('Next steps')},c=s.config,asked=goal||goals.data?.[0]?.id||'';
 const flip=(list:string[],x:string)=>list.includes(x)?list.filter(y=>y!==x):[...list,x];
 return <><p className="dz-muted">{!c.on?t('Reports are off.'):[c.every?t('After every {n} finished steps',{n:c.every}):'',c.finished?t('At the end'):'',c.blocked?t('When it cannot go on'):''].filter(Boolean).join(' · ')||t('No occasion is chosen.')}</p>
  {s.reports.slice(0,5).map(r=><button type="button" className="dz-list-row" key={r.id} onClick={()=>setOpen(r.id)}><Icon name={r.data.why==='blocked'?'alert':'file'}/><span><strong dir="auto">{r.name}</strong><small>{label(`milestone_${r.data.why}`)} · {t('{a} of {b} steps done',{a:r.data.done,b:r.data.total})}</small></span><small>{date(r.created_ms)}</small></button>)}
  {!s.reports.length&&<p className="dz-muted">{t('No report yet.')}</p>}
  <div className="dz-row"><Button icon="edit" onClick={()=>setEdit(c)}>{t('Choose the reports')}</Button>
   {goals.data?.length?<><select className="dz-input" aria-label={t('Roadmap')} value={asked} onChange={e=>setGoal(e.target.value)}>{goals.data.map(g=><option key={g.id} value={g.id}>{g.title}</option>)}</select><Button onClick={()=>void act(async()=>{const r=await work<{id:string}>({do:'report_milestone',goal_id:asked});state.reload();setOpen(r.id)})}>{t('Report now')}</Button></>:<Button kind="ghost" onClick={()=>go({view:'roadmaps'})}>{t('Create a roadmap first')}</Button>}</div>
  {one&&<Dialog wide title={one.name} onClose={()=>setOpen(null)}><p>{one.data.project&&<><bdi>{one.data.project}</bdi> · </>}{label(`milestone_${one.data.why}`)} · {t('{a} of {b} steps done',{a:one.data.done,b:one.data.total})} · {date(one.created_ms)}</p><p className="dz-muted">{t('Counted from the records. No model writes this.')}</p><Details d={one.data}/></Dialog>}
  {edit&&<Dialog title={t('Choose the reports')} onClose={()=>setEdit(null)}><form onSubmit={e=>{e.preventDefault();void act(async()=>{await work({do:'save_milestones',config:edit});setEdit(null);state.reload()})}}>
   <Switch label={t('Milestone reports')} on={edit.on} change={on=>setEdit({...edit,on})}/>
   <Field label={t('After this many finished steps')} hint={t('0 means never')}><input className="dz-input" type="number" name="every" min={0} max={50} value={edit.every} onChange={e=>setEdit({...edit,every:Number(e.target.value)})}/></Field>
   <Switch label={t('At the end')} on={edit.finished} change={finished=>setEdit({...edit,finished})}/><Switch label={t('When it cannot go on')} on={edit.blocked} change={blocked=>setEdit({...edit,blocked})}/>
   <fieldset><legend>{t('Contents')}</legend>{PARTS.map(p=><label className="dz-inline" key={p}><input type="checkbox" checked={edit.parts.includes(p)} onChange={()=>setEdit({...edit,parts:flip(edit.parts,p)})}/>{names[p]}</label>)}</fieldset>
   {projects.length>0&&<fieldset><legend>{t('Only these projects (none chosen: all)')}</legend>{projects.map(p=><label className="dz-inline" key={p.id}><input type="checkbox" checked={edit.projects.includes(p.id)} onChange={()=>setEdit({...edit,projects:flip(edit.projects,p.id)})}/><bdi>{p.name}</bdi></label>)}</fieldset>}
   <footer className="dz-actions"><Button onClick={()=>setEdit(null)}>{t('Cancel')}</Button><Button kind="primary" type="submit" disabled={!edit.parts.length} title={edit.parts.length?undefined:t('Choose at least one part')}>{t('Save')}</Button></footer></form></Dialog>}</>;
}
