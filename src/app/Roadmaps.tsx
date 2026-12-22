import React,{useState} from 'react';
import {call,type Goal,type GoalStep,type Mode} from './api';
import {explain,label,t} from './i18n';
import {Button,Dialog,Empty,Failed,Field,Icon,Menu,Page,useAct,useApp,useLoad} from './ui';

type Draft={id:string|null;project_id:string|null;title:string;objective:string;steps:{title:string;prompt:string;mode:Mode;depends:number[]}[]};
const step=(depends:number[]=[]):Draft['steps'][number]=>({title:'',prompt:'',mode:'ask',depends});
/** Removing a step also removes and renumbers what later steps wait for. */
export const without=(steps:Draft['steps'],at:number)=>steps.filter((_,i)=>i!==at).map(s=>({...s,depends:s.depends.filter(d=>d!==at+1).map(d=>d>at+1?d-1:d)}));

function Editor({start,close,saved}:{start:Draft;close:()=>void;saved:()=>void}){
 const {projects}=useApp(),act=useAct(),[draft,setDraft]=useState(start);
 const set=(change:Partial<Draft>)=>setDraft(d=>({...d,...change}));
 const edit=(at:number,change:Partial<Draft['steps'][number]>)=>setDraft(d=>({...d,steps:d.steps.map((s,i)=>i===at?{...s,...change}:s)}));
 return <Dialog wide title={draft.id?t('Edit roadmap'):t('New roadmap')} onClose={close}><form onSubmit={e=>{e.preventDefault();void act(async()=>{await call('save_goal',{...draft});saved()})}}>
  <Field label={t('Name')}><input className="dz-input" required maxLength={100} dir="auto" value={draft.title} onChange={e=>set({title:e.target.value})}/></Field>
  <Field label={t('Goal')}><textarea className="dz-input" rows={2} dir="auto" value={draft.objective} onChange={e=>set({objective:e.target.value})}/></Field>
  <Field label={t('Project')} hint={t('Steps that change files need a project.')}><select className="dz-input" value={draft.project_id??''} onChange={e=>set({project_id:e.target.value||null})}><option value="">{t('No project')}</option>{projects.map(p=><option key={p.id} value={p.id}>{p.name}</option>)}</select></Field>
  {draft.steps.map((s,i)=><fieldset className="dz-step-edit" key={i}><legend>{t('Step {n}',{n:i+1})}</legend>
   <div className="dz-columns"><Field label={t('Name')}><input className="dz-input" required maxLength={100} dir="auto" value={s.title} onChange={e=>edit(i,{title:e.target.value})}/></Field>
   <Field label={t('Mode')}><select className="dz-input" value={s.mode} onChange={e=>edit(i,{mode:e.target.value as Mode})}>{(['ask','plan','execute','review'] as const).map(m=><option key={m} value={m}>{label(m)}</option>)}</select></Field></div>
   <Field label={t('What should DAKZO do?')}><textarea className="dz-input" required rows={3} dir="auto" value={s.prompt} onChange={e=>edit(i,{prompt:e.target.value})}/></Field>
   {i>0&&<div className="dz-row"><span className="dz-muted">{t('Starts after')}</span>{draft.steps.slice(0,i).map((_,n)=><label className="dz-check" key={n}><input type="checkbox" checked={s.depends.includes(n+1)} onChange={e=>edit(i,{depends:e.target.checked?[...s.depends,n+1].sort((a,b)=>a-b):s.depends.filter(d=>d!==n+1)})}/>{t('Step {n}',{n:n+1})}</label>)}</div>}
   {draft.steps.length>1&&<Button kind="ghost" icon="trash" onClick={()=>set({steps:without(draft.steps,i)})}>{t('Remove step')}</Button>}
  </fieldset>)}
  <Button icon="plus" disabled={draft.steps.length>=30} onClick={()=>set({steps:[...draft.steps,step([draft.steps.length])]})}>{t('Add step')}</Button>
  <footer className="dz-actions"><Button onClick={close}>{t('Cancel')}</Button><Button kind="primary" type="submit">{t('Save')}</Button></footer>
 </form></Dialog>;
}
function Step({s,reload}:{s:GoalStep;reload:()=>void}){
 const {go,status}=useApp(),act=useAct();
 return <li className={`dz-goal-step is-${s.status}`}><i className={`dz-dot is-${s.status==='done'?'completed':s.run_status??s.status}`}/><span><strong dir="auto">{s.position}. {s.title}</strong><small>{label(s.mode)} · {s.status==='running'&&s.run_status?label(s.run_status):label(s.status)}{s.depends.length>0&&s.status==='pending'&&<> · {t('after step {list}',{list:s.depends.join(', ')})}</>}{s.error&&<> · {explain(s.error)}</>}</small></span>
  {s.conversation_id&&s.error!=='CHAT_DELETED'&&<Button onClick={()=>go({view:'chat',id:s.conversation_id})}>{t('Open chat')}</Button>}
  {s.status==='failed'&&<Button icon="retry" disabled={!!status.blocked} onClick={()=>void act(async()=>{await call('retry_step',{id:s.id});reload()})}>{t('Try again')}</Button>}</li>;
}
export function Roadmaps(){
 const {version,status,confirm,go}=useApp(),act=useAct(),[draft,setDraft]=useState<Draft|null>(null);
 const all=useLoad(()=>call<Goal[]>('goals'),[version,status.active.length]);
 const action=(g:Goal,name:'start'|'pause')=>void act(async()=>{await call('goal_action',{id:g.id,action:name});all.reload()});
 return <Page title={t('Roadmaps')} intro={t('Split a larger goal into steps. Each step runs as its own chat, in order, and still asks before it changes anything.')} actions={<Button kind="primary" icon="plus" onClick={()=>setDraft({id:null,project_id:null,title:'',objective:'',steps:[step()]})}>{t('New roadmap')}</Button>}>
  {all.error&&<Failed text={all.error} retry={all.reload}/>}
  {status.waiting&&all.data?.some(g=>g.status==='running')&&<p className="dz-warn"><Icon name="alert"/>{explain(status.waiting)}</p>}
  {all.data?.length===0&&<Empty icon="map" title={t('No roadmaps')}><p>{t('Create one here, or ask in Plan mode: “Make a roadmap for…”.')}</p><Button onClick={()=>go({view:'chat',id:null})}>{t('New chat')}</Button></Empty>}
  {all.data?.map(g=>{const done=g.steps.filter(s=>s.status==='done').length;return <section className="dz-goal" key={g.id}><header><div><h2 dir="auto">{g.title}<span className={`dz-tag is-${g.status==='done'?'on':g.status==='blocked'?'error':'off'}`}>{label(`goal_${g.status}`)}</span></h2><p className="dz-muted">{t('{done} of {all} steps done',{done,all:g.steps.length})}{g.project&&<> · {g.project}</>}</p></div>
   <div className="dz-row">{g.status==='running'?<Button icon="pause" title={t('Steps already running finish; no new step starts.')} onClick={()=>action(g,'pause')}>{t('Pause')}</Button>:g.status!=='done'&&g.status!=='blocked'&&<Button kind="primary" icon="play" disabled={!!status.blocked} onClick={()=>action(g,'start')}>{g.status==='draft'?t('Start'):t('Resume')}</Button>}
    <Menu label={t('Options')} items={[{label:t('Edit'),icon:'edit',disabled:g.status!=='draft',run:()=>setDraft({id:g.id,project_id:g.project_id,title:g.title,objective:g.objective,steps:g.steps.map(({title,prompt,mode,depends})=>({title,prompt,mode,depends}))})},null,{label:t('Delete'),icon:'trash',danger:true,disabled:g.status==='running',run:()=>void confirm({title:t('Delete this roadmap?'),body:t('Chats from its steps stay in History.'),action:t('Delete'),danger:true}).then(ok=>{if(ok)void act(async()=>{await call('delete_goal',{id:g.id});all.reload()})})}]}/></div></header>
   {g.objective&&<p dir="auto">{g.objective}</p>}<ol>{g.steps.map(s=><Step key={s.id} s={s} reload={all.reload}/>)}</ol></section>})}
  {draft&&<Editor start={draft} close={()=>setDraft(null)} saved={()=>{setDraft(null);all.reload()}}/>}
 </Page>;
}
