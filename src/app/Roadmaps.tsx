import React,{useState} from 'react';
import {call,type Goal,type GoalStep,type Mode,type PlanStep} from './api';
import {date,explain,label,t} from './i18n';
import {Button,Dialog,Empty,Failed,Field,Icon,Menu,Page,useAct,useApp,useLoad} from './ui';
import {local} from './Views';

type Draft={id:string|null;project_id:string|null;title:string;objective:string;steps:PlanStep[];fixed:number};
const step=(depends:number[]=[]):Draft['steps'][number]=>({title:'',prompt:'',mode:'ask',depends,check:''});
const plain=({id,title,prompt,mode,depends,check,file}:PlanStep):PlanStep=>({id,title,prompt,mode,depends,check,file});
/** Everything up to the last finished or running step stays as it is. */
const fixed=(g:Goal)=>g.steps.reduce((n,s)=>s.status==='done'||s.status==='running'?s.position:n,0);
/** Removing a step also removes and renumbers what later steps wait for. */
export const without=(steps:Draft['steps'],at:number)=>steps.filter((_,i)=>i!==at).map(s=>({...s,depends:s.depends.filter(d=>d!==at+1).map(d=>d>at+1?d-1:d)}));

function Editor({start,close,saved}:{start:Draft;close:()=>void;saved:()=>void}){
 const {projects}=useApp(),act=useAct(),[draft,setDraft]=useState(start);
 const set=(change:Partial<Draft>)=>setDraft(d=>({...d,...change}));
 const edit=(at:number,change:Partial<Draft['steps'][number]>)=>setDraft(d=>({...d,steps:d.steps.map((s,i)=>i===at?{...s,...change}:s)}));
 return <Dialog wide title={draft.id?t('Edit roadmap'):t('New roadmap')} onClose={close}><form onSubmit={e=>{e.preventDefault();void act(async()=>{const {fixed:_,...goal}=draft;await call('save_goal',goal);saved()})}}>
  <Field label={t('Name')}><input className="dz-input" required maxLength={100} dir="auto" value={draft.title} onChange={e=>set({title:e.target.value})}/></Field>
  <Field label={t('Goal')}><textarea className="dz-input" rows={2} dir="auto" value={draft.objective} onChange={e=>set({objective:e.target.value})}/></Field>
  <Field label={t('Project')} hint={t('Steps that change files need a project.')}><select className="dz-input" disabled={draft.fixed>0} value={draft.project_id??''} onChange={e=>set({project_id:e.target.value||null})}><option value="">{t('No project')}</option>{projects.map(p=><option key={p.id} value={p.id}>{p.name}</option>)}</select></Field>
  {draft.steps.map((s,i)=><fieldset className="dz-step-edit" key={s.id??i} disabled={i<draft.fixed}><legend>{t('Step {n}',{n:i+1})}{i<draft.fixed&&<> · {t('cannot change any more')}</>}</legend>
   <div className="dz-columns"><Field label={t('Name')}><input className="dz-input" required maxLength={100} dir="auto" value={s.title} onChange={e=>edit(i,{title:e.target.value})}/></Field>
   <Field label={t('Mode')}><select className="dz-input" value={s.mode} onChange={e=>edit(i,{mode:e.target.value as Mode})}>{(['ask','plan','execute','review'] as const).map(m=><option key={m} value={m}>{label(m)}</option>)}</select></Field></div>
   <Field label={t('What should DAKZO do?')}><textarea className="dz-input" required rows={3} dir="auto" value={s.prompt} onChange={e=>edit(i,{prompt:e.target.value})}/></Field>
   {s.file&&<p className="dz-muted">{t('Changes only this file:')} <bdi dir="ltr">{s.file}</bdi></p>}
   <Field label={t('Done when')} hint={t('Optional. Another check reads the result and the files, and the next step waits until it agrees.')}><input className="dz-input dz-step-check" maxLength={500} dir="auto" value={s.check} onChange={e=>edit(i,{check:e.target.value})}/></Field>
   {i>0&&<div className="dz-row"><span className="dz-muted">{t('Starts after')}</span>{draft.steps.slice(0,i).map((_,n)=><label className="dz-check" key={n}><input type="checkbox" checked={s.depends.includes(n+1)} onChange={e=>edit(i,{depends:e.target.checked?[...s.depends,n+1].sort((a,b)=>a-b):s.depends.filter(d=>d!==n+1)})}/>{t('Step {n}',{n:n+1})}</label>)}</div>}
   {draft.steps.length>1&&i>=draft.fixed&&<Button kind="ghost" icon="trash" onClick={()=>set({steps:without(draft.steps,i)})}>{t('Remove step')}</Button>}
  </fieldset>)}
  <Button icon="plus" disabled={draft.steps.length>=60} onClick={()=>set({steps:[...draft.steps,step([draft.steps.length])]})}>{t('Add step')}</Button>
  <footer className="dz-actions"><Button onClick={close}>{t('Cancel')}</Button><Button kind="primary" type="submit">{t('Save')}</Button></footer>
 </form></Dialog>;
}
function Step({s,reload}:{s:GoalStep;reload:()=>void}){
 const {go,status}=useApp(),act=useAct();
 return <li className={`dz-goal-step is-${s.status}`}><i className={`dz-dot is-${s.status==='done'?'completed':s.run_status??s.status}`}/><span><strong dir="auto">{s.position}. {s.title}</strong><small>{label(s.mode)} · {s.checking?t('Checking the result'):s.status==='running'&&s.run_status?label(s.run_status):label(s.status)}{s.depends.length>0&&s.status==='pending'&&<> · {t('after step {list}',{list:s.depends.join(', ')})}</>}{s.branch&&<> · {t('Own folder')}: <bdi>{s.branch}</bdi></>}{s.tries>0&&<> · {t('Attempt {n}',{n:s.tries+1})}</>}{s.status==='pending'&&!!s.next_ms&&s.next_ms>Date.now()&&<> · {t('again at {time}',{time:date(s.next_ms)})}</>}{s.error&&<> · {explain(s.error)}</>}</small>{s.check&&<small dir="auto">{t('Done when')}: {s.check}</small>}</span>
  {s.conversation_id&&s.error!=='CHAT_DELETED'&&<Button onClick={()=>go({view:'chat',id:s.conversation_id})}>{t('Open chat')}</Button>}
  {s.check_conversation&&<Button onClick={()=>go({view:'chat',id:s.check_conversation})}>{t('Open check')}</Button>}
  {s.status==='failed'&&<Button icon="retry" disabled={!!status.blocked} onClick={()=>void act(async()=>{await call('retry_step',{id:s.id});reload()})}>{t('Try again')}</Button>}</li>;
}
function Urgency({goal,close,saved}:{goal:Goal;close:()=>void;saved:()=>void}){
 const act=useAct(),[priority,setPriority]=useState(goal.priority),[due,setDue]=useState(goal.due_ms),[retries,setRetries]=useState(goal.retries);
 return <Dialog title={t('Priority, deadline and repeats')} onClose={close}><form onSubmit={e=>{e.preventDefault();void act(async()=>{await call('goal_urgency',{id:goal.id,priority,due_ms:due,retries});saved()})}}>
  <p className="dz-muted">{t('Decides which roadmap gets the next free place. Among equals, projects take turns, and waiting raises the rank.')}</p>
  <Field label={t('Priority')}><select className="dz-input" value={priority} onChange={e=>setPriority(Number(e.target.value))}>{[1,0,-1].map(p=><option key={p} value={p}>{label(`priority_${p}`)}</option>)}</select></Field>
  <Field label={t('Deadline')} hint={t('Optional. It moves ahead in the last three days, and again on the last day.')}><input className="dz-input" type="datetime-local" value={due?local(due):''} onChange={e=>setDue(e.target.value?new Date(e.target.value).getTime():null)}/></Field>
  <Field label={t('Repeat a failed step by itself')} hint={t('The next attempt learns what went wrong, and the last of several uses another local model if there is one. Steps you cancelled or refused are never repeated.')}><select className="dz-input dz-retries" value={retries} onChange={e=>setRetries(Number(e.target.value))}>{[0,1,2,3].map(n=><option key={n} value={n}>{n?t('Up to {n} times',{n}):t('Never')}</option>)}</select></Field>
  <footer className="dz-actions"><Button onClick={close}>{t('Cancel')}</Button><Button kind="primary" type="submit">{t('Save')}</Button></footer></form></Dialog>;
}
function Versions({goal,close,use}:{goal:Goal;close:()=>void;use:(v:Goal['versions'][number])=>void}){
 const open=['draft','paused','blocked'].includes(goal.status);
 return <Dialog wide title={t('Earlier versions')} onClose={close}><p className="dz-muted">{open?t('Using a version opens it in the editor. Nothing changes until you save.'):t('Pause the roadmap to use an earlier version.')}</p>
  <div className="dz-list">{goal.versions.map((v,i)=><div className="dz-list-row" key={i}><span><strong dir="auto">{v.title}</strong><small>{t('Until {time}',{time:date(v.ms)})} · {v.by==='assistant'?t('Then a task added a step'):t('Then you changed it')}</small><small dir="auto">{v.steps.map((s,n)=>`${n+1}. ${s.title}`).join(' · ')}</small></span><Button disabled={!open} title={open?undefined:t('Pause the roadmap to use an earlier version.')} onClick={()=>use(v)}>{t('Use this version')}</Button></div>)}</div></Dialog>;
}
export function Roadmaps(){
 const {version,status,confirm,go}=useApp(),act=useAct(),[draft,setDraft]=useState<Draft|null>(null),[urgent,setUrgent]=useState<Goal|null>(null),[old,setOld]=useState<Goal|null>(null);
 const all=useLoad(()=>call<Goal[]>('goals'),[version,status.active.length]);
 const action=(g:Goal,name:'start'|'pause')=>void act(async()=>{await call('goal_action',{id:g.id,action:name});all.reload()});
 return <Page title={t('Roadmaps')} intro={t('Split a larger goal into steps. Each step runs as its own chat, in order, and still asks before it changes anything.')} actions={<Button kind="primary" icon="plus" onClick={()=>setDraft({id:null,project_id:null,title:'',objective:'',steps:[step()],fixed:0})}>{t('New roadmap')}</Button>}>
  {all.error&&<Failed text={all.error} retry={all.reload}/>}
  {status.waiting&&all.data?.some(g=>g.status==='running')&&<p className="dz-warn"><Icon name="alert"/>{explain(status.waiting)}</p>}
  {all.data?.length===0&&<Empty icon="map" title={t('No roadmaps')}><p>{t('Create one here, or ask in Plan mode: “Make a roadmap for…”.')}</p><Button onClick={()=>go({view:'chat',id:null})}>{t('New chat')}</Button></Empty>}
  {all.data?.map(g=>{const done=g.steps.filter(s=>s.status==='done').length;return <section className="dz-goal" key={g.id}><header><div><h2 dir="auto">{g.title}<span className={`dz-tag is-${g.status==='done'?'on':g.status==='blocked'?'error':'off'}`}>{label(`goal_${g.status}`)}</span></h2><p className="dz-muted">{t('{done} of {all} steps done',{done,all:g.steps.length})}{g.project&&<> · {g.project}</>}{g.priority!==0&&<> · {label(`priority_${g.priority}`)}</>}{g.due_ms&&<> · <span className={g.status!=='done'&&g.due_ms<Date.now()?'dz-late':undefined}>{t('due {time}',{time:date(g.due_ms)})}</span></>}</p></div>
   <div className="dz-row">{g.status==='running'?<Button icon="pause" title={t('Steps already running finish; no new step starts.')} onClick={()=>action(g,'pause')}>{t('Pause')}</Button>:g.status!=='done'&&g.status!=='blocked'&&<Button kind="primary" icon="play" disabled={!!status.blocked} onClick={()=>action(g,'start')}>{g.status==='draft'?t('Start'):t('Resume')}</Button>}
    <Menu label={t('Options')} items={[{label:g.status==='running'?t('Pause to edit'):t('Edit'),icon:'edit',disabled:g.status==='running'||g.status==='done',run:()=>setDraft({id:g.id,project_id:g.project_id,title:g.title,objective:g.objective,steps:g.steps.map(plain),fixed:fixed(g)})},{label:t('Priority, deadline and repeats'),icon:'clock',disabled:g.status==='done',run:()=>setUrgent(g)},{label:t('Use again'),icon:'copy',run:()=>setDraft({id:null,project_id:g.project_id,title:g.title,objective:g.objective,steps:g.steps.map(s=>({...plain(s),id:null})),fixed:0})},{label:t('Earlier versions'),icon:'history',disabled:!g.versions.length,run:()=>setOld(g)},null,{label:t('Delete'),icon:'trash',danger:true,disabled:g.status==='running',run:()=>void confirm({title:t('Delete this roadmap?'),body:t('Chats from its steps stay in History.'),action:t('Delete'),danger:true}).then(ok=>{if(ok)void act(async()=>{await call('delete_goal',{id:g.id});all.reload()})})}]}/></div></header>
   {g.objective&&<p dir="auto">{g.objective}</p>}<ol>{g.steps.map(s=><Step key={s.id} s={s} reload={all.reload}/>)}</ol>
   {g.proposed.map(p=><div className="dz-idea" key={p.id}><strong dir="auto"><Icon name="map"/>{t('Add this step?')} {p.step.title}</strong><small>{label(p.step.mode)} · {t('after step {list}',{list:p.from})}</small>{p.reason&&<p dir="auto">{p.reason}</p>}<p className="dz-muted" dir="auto">{p.step.prompt}</p><div className="dz-actions">{[false,true].map(accept=><Button key={String(accept)} kind={accept?'primary':undefined} onClick={()=>void act(async()=>{await call('goal_proposal',{id:g.id,proposal:p.id,accept});all.reload()})}>{accept?t('Add step'):t('No, thanks')}</Button>)}</div></div>)}</section>})}
  {urgent&&<Urgency goal={urgent} close={()=>setUrgent(null)} saved={()=>{setUrgent(null);all.reload()}}/>}
  {old&&<Versions goal={old} close={()=>setOld(null)} use={v=>{setOld(null);setDraft({id:old.id,project_id:old.project_id,title:v.title,objective:v.objective,steps:v.steps.map(plain),fixed:fixed(old)})}}/>}
  {draft&&<Editor start={draft} close={()=>setDraft(null)} saved={()=>{setDraft(null);all.reload()}}/>}
 </Page>;
}
