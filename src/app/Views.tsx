import React,{useEffect,useRef,useState} from 'react';
import {Urgent} from './Urgent';
import {call,type Artifact,type Day,type Health,type Memory,type Mode,type Notice,type Project,type Run,type Schedule,type Summary} from './api';
import {bytes,duration,groupByDay,isActive} from './logic';
import {clock,date,dayName,explain,label,relative,t,title,weekday} from './i18n';
import {Code,Markdown} from './Rich';
import {RunControls,useNow} from './Activity';
import {ImportChats} from './Import';
import {ProjectCheck} from './Check';
import {CloneDialog} from './Profile';
import {NewApp} from './NewApp';
import {ProjectTools} from './ProjectTools';
import {Delivery} from './Delivery';
import {BoardChoice} from './Parts';
import {boardsOf} from './modules';
import {Triggers} from './Triggers';
import {CalendarPart} from './Calendar';
import {Milestones} from './Milestones';
import {ProjectRules} from './Rules';

import {Button,CopyButton,Dialog,Empty,Failed,Field,Icon,Menu,Page,Switch,useAct,useApp,useLoad,type IconName} from './ui';

export function useChatActions(){
 const {reload,go,confirm}=useApp(),act=useAct();
 return (c:Summary)=>[
  {label:c.pinned?t('Unpin'):t('Pin'),icon:'pin' as IconName,run:()=>void act(async()=>{await call('update_conversation',{id:c.id,pinned:!c.pinned});await reload()})},
  {label:c.archived?t('Restore from archive'):t('Archive'),icon:'archive' as IconName,run:()=>void act(async()=>{await call('update_conversation',{id:c.id,archived:!c.archived});await reload()})},
  null,
  {label:t('Delete chat'),icon:'trash' as IconName,danger:true,disabled:isActive(c.run_status),run:()=>void confirm({title:t('Delete this chat?'),body:t('Its messages, activity and attachments are removed from this computer. Saved files stay in Files.'),action:t('Delete chat'),danger:true}).then(ok=>{if(ok)void act(async()=>{await call('delete_conversation',{id:c.id});await reload();go({view:'history'})})})},
 ];
}
export function ChatRow({c,active,project,detail}:{c:Summary;active?:boolean;project?:string;detail?:boolean}){
 const {go}=useApp(),actions=useChatActions();
 return <div className={active?'dz-chat-row is-on':'dz-chat-row'}><button type="button" aria-current={active?'page':undefined} onClick={()=>go({view:'chat',id:c.id})}>{isActive(c.run_status)&&<i className={`dz-dot is-${c.run_status}`} title={label(c.run_status!)}/>}<bdi>{c.title}</bdi>{project&&<small>{project}</small>}{detail&&c.summary&&<small className="dz-row-summary" dir="auto">{c.summary}</small>}</button><Menu label={t('Chat options')} items={actions(c)}/></div>;
}
export function History(){
 const {conversations,projects,version}=useApp();
 const [query,setQuery]=useState(''),[text,setText]=useState(''),[importing,setImporting]=useState(false),[only,setOnly]=useState('');
 useEffect(()=>{const timer=setTimeout(()=>setQuery(text),200);return()=>clearTimeout(timer)},[text]);
 const found=useLoad(()=>query.trim()?call<Summary[]>('conversations',{query}):Promise.resolve(conversations),[query,version]);
 const inProject=(c:Summary)=>!only||(only==='-'?!c.project_id:c.project_id===only);
 const list=(found.data??[]).filter(inProject);
 // Slower than the word search, so it follows on its own and never holds it up.
 const [near,setNear]=useState<{query:string;chats:Summary[]}>({query:'',chats:[]});
 useEffect(()=>{if(query.trim().length<3)return;let live=true;const timer=setTimeout(()=>void call<Summary[]>('related_chats',{query}).then(chats=>{if(live)setNear({query,chats})}).catch(()=>{}),400);return()=>{live=false;clearTimeout(timer)}},[query]);
 const related=found.loading||near.query!==query?[]:near.chats.filter(c=>inProject(c)&&!list.some(l=>l.id===c.id));
 return <Page title={t('History')} intro={t('Search titles and message text. Archived chats appear in search results.')} actions={<Button icon="download" onClick={()=>setImporting(true)}>{t('Import chats')}</Button>}>
  {importing&&<ImportChats close={()=>setImporting(false)}/>}
  <input className="dz-input dz-search" type="search" autoFocus value={text} onChange={e=>setText(e.target.value)} placeholder={t('Search chats')} aria-label={t('Search chats')}/>
  {projects.length>0&&<select className="dz-input dz-history-project" aria-label={t('Project')} value={only} onChange={e=>setOnly(e.target.value)}><option value="">{t('All projects')}</option><option value="-">{t('No project')}</option>{projects.map(p=><option key={p.id} value={p.id}>{p.name}</option>)}</select>}
  {found.error&&<Failed text={found.error} retry={found.reload}/>}
  {!found.loading&&!list.length&&!related.length&&<Empty icon="history" title={query?t('No chats match your search'):t('No chats yet')}/>}
  {groupByDay(list,new Date()).map(([period,items])=><section key={period}><h2 className="dz-group">{t(period)}</h2>{items.map(c=><ChatRow key={c.id} c={c} detail project={projects.find(p=>p.id===c.project_id)?.name}/>)}</section>)}
  {related.length>0&&<section className="dz-related"><h2 className="dz-group">{t('Similar in meaning')}</h2>{related.map(c=><ChatRow key={c.id} c={c} detail project={projects.find(p=>p.id===c.project_id)?.name}/>)}</section>}
 </Page>;
}

type Listing={path:string;parent:string|null;git:boolean;dirs:{name:string;path:string;git:boolean}[];roots:string[]};
function FolderPicker({done,close}:{done:(p:Project)=>void;close:()=>void}){
 const [path,setPath]=useState<string|null>(null),[typed,setTyped]=useState(''),[name,setName]=useState(''),[busy,setBusy]=useState(false),act=useAct();
 const list=useLoad(()=>call<Listing>('browse',{path}),[path]);
 const shown=useRef('');
 // A listing that arrives late must not replace a path the owner is typing.
 useEffect(()=>{if(!list.data)return;const next=list.data.path,before=shown.current;shown.current=next;setTyped(old=>old===before||old===path?next:old)},[list.data]);
 return <Dialog wide title={t('Add a project')} onClose={close}>
  <p>{t('Choose a folder on this computer. DAKZO reads it only when you chat about it, and never changes a file without your approval.')}</p>
  <form className="dz-row" onSubmit={e=>{e.preventDefault();setPath(typed)}}><input className="dz-input dz-grow" dir="ltr" value={typed} onChange={e=>setTyped(e.target.value)} aria-label={t('Folder path')}/><Button type="submit">{t('Open')}</Button></form>
  {list.error&&<Failed text={list.error}/>}
  <div className="dz-browser" role="list">
   {list.data?.roots.map(r=><button type="button" role="listitem" key={r} onClick={()=>setPath(r)}><Icon name="folder"/><bdi dir="ltr">{r}</bdi></button>)}
   {list.data?.parent&&<button type="button" role="listitem" onClick={()=>setPath(list.data!.parent)}><Icon name="up"/>{t('Parent folder')}</button>}
   {list.data?.dirs.map(d=><button type="button" role="listitem" key={d.path} onClick={()=>setPath(d.path)}><Icon name="folder"/><bdi>{d.name}</bdi>{d.git&&<span className="dz-tag">Git</span>}</button>)}
   {list.data&&!list.data.dirs.length&&<p className="dz-muted">{t('No subfolders here')}</p>}
  </div>
  <Field label={t('Project name (optional)')}><input className="dz-input" value={name} onChange={e=>setName(e.target.value)}/></Field>
  <footer className="dz-actions">{list.data?.git&&<span className="dz-muted">{t('Git repository found')}</span>}<Button onClick={close}>{t('Cancel')}</Button><Button kind="primary" disabled={!list.data||busy} onClick={()=>{setBusy(true);void act(async()=>done(await call<Project>('add_project',{path:list.data!.path,name:name||null}))).then(()=>setBusy(false))}}>{t('Use this folder')}</Button></footer>
 </Dialog>;
}
type Info={profile:{kind:string;total_files:number;total_bytes:number;languages:Record<string,number>}|null;profile_error:string|null;git:{branch:string|null;head:string|null;remote:string|null;changes:number|null}|null};
function ProjectView({p,close}:{p:Project;close:()=>void}){
 const {conversations,go,reload,confirm,toast}=useApp(),act=useAct();
 const info=useLoad(()=>call<Info>('project_info',{id:p.id}),[p.id]),files=useLoad(()=>call<{files:string[];more:boolean}>('project_files',{id:p.id,path:''}),[p.id]);
 const [name,setName]=useState(p.name),[instructions,setInstructions]=useState(p.instructions),[filter,setFilter]=useState(''),[file,setFile]=useState<{path:string;text:string}|null>(null);
 const chats=conversations.filter(c=>c.project_id===p.id),shown=(files.data?.files??[]).filter(f=>f.toLowerCase().includes(filter.toLowerCase()));
 const d=info.data;
 return <Page title={p.name} intro={p.path} actions={<><Button onClick={close}>{t('All projects')}</Button><Button kind="primary" icon="plus" onClick={()=>go({view:'chat',id:null,project:p.id})}>{t('New chat in this project')}</Button></>}>
  {info.error&&<Failed text={info.error} retry={info.reload}/>}
  {d&&<dl className="dz-facts">
   {d.profile&&<><div><dt>{t('Files')}</dt><dd>{d.profile.total_files.toLocaleString()} · {bytes(d.profile.total_bytes)}</dd></div><div><dt>{t('Languages')}</dt><dd>{Object.entries(d.profile.languages).sort((a,b)=>b[1]-a[1]).slice(0,4).map(([l,n])=>`${l} ${n}`).join(' · ')||t('None detected')}</dd></div></>}
   {d.profile_error&&<div><dt>{t('Files')}</dt><dd>{explain(d.profile_error)}</dd></div>}
   {d.git?<><div><dt>{t('Branch')}</dt><dd><bdi>{d.git.branch||t('Detached')}</bdi></dd></div><div><dt>{t('Latest commit')}</dt><dd dir="auto">{d.git.head??'—'}</dd></div><div><dt>{t('Uncommitted files')}</dt><dd>{d.git.changes??'—'}</dd></div><div><dt>{t('Remote')}</dt><dd dir="ltr">{d.git.remote??t('Not connected')}</dd></div></>:<div><dt>Git</dt><dd>{t('This folder is not a Git repository')}</dd></div>}
  </dl>}
  <ProjectCheck p={p}/>
  <ProjectTools key={`t${p.id}`} p={p}/>
  <Delivery key={`d${p.id}`} p={p}/>
  <ProjectRules key={p.id} p={p}/>
  <section><h2>{t('Chats')}</h2>{chats.length?chats.map(c=><ChatRow key={c.id} c={c}/>):<p className="dz-muted">{t('No chats in this project yet')}</p>}</section>
  <section><h2>{t('Files')}</h2><input className="dz-input" type="search" value={filter} onChange={e=>setFilter(e.target.value)} placeholder={t('Filter files')} aria-label={t('Filter files')}/>{files.error&&<Failed text={files.error}/>}<div className="dz-browser">{shown.slice(0,200).map(f=><button type="button" key={f} onClick={()=>void act(async()=>setFile(await call('project_file',{id:p.id,path:f})))}><Icon name="file" size={15}/><bdi dir="ltr">{f}</bdi></button>)}</div>{(files.data?.more||shown.length>200)&&<p className="dz-muted">{t('Only the first files are listed. Use the filter or ask DAKZO to search.')}</p>}</section>
  <section><h2>{t('Project settings')}</h2><Field label={t('Name')}><input className="dz-input" value={name} onChange={e=>setName(e.target.value)}/></Field><Field label={t('Instructions for this project')} hint={t('Sent with every chat in this project.')}><textarea className="dz-input" rows={5} dir="auto" value={instructions} onChange={e=>setInstructions(e.target.value)}/></Field>
   <div className="dz-actions"><Button kind="danger" onClick={()=>void confirm({title:t('Remove this project from DAKZO?'),body:t('The folder and its files are not touched. Chats are kept. You can add the folder again later.'),action:t('Remove project')}).then(ok=>{if(ok)void act(async()=>{await call('update_project',{id:p.id,archived:true});await reload();close()})})}>{t('Remove project')}</Button><Button kind="primary" disabled={!name.trim()} onClick={()=>void act(async()=>{await call('update_project',{id:p.id,name,instructions});await reload();toast(t('Saved'),'success')})}>{t('Save')}</Button></div></section>
  {file&&<Dialog wide title={file.path} onClose={()=>setFile(null)}><Code text={file.text} lang={file.path.split('.').pop()??''}/></Dialog>}
 </Page>;
}
export function Projects({id}:{id?:string|null}){
 const {projects,go,reload}=useApp(),[clone,setClone]=useState(false),[create,setCreate]=useState(false);
 const project=projects.find(p=>p.id===id);
 if(project)return <ProjectView key={project.id} p={project} close={()=>go({view:'projects'})}/>;
 return <Page title={t('Projects')} intro={t('Connect a folder so DAKZO can read, search, review and change its files with you.')} actions={<><Button onClick={()=>setCreate(true)}>{t('Create a new application')}</Button><Button onClick={()=>setClone(true)}>{t('Clone a repository')}</Button><Button kind="primary" icon="plus" onClick={()=>go({view:'projects',id:'new'})}>{t('Add a project')}</Button></>}>
  {!projects.length&&<Empty icon="folder" title={t('No projects yet')}><p>{t('Add a folder to start. Nothing in it is changed.')}</p></Empty>}
  <div className="dz-list">{projects.map(p=><button type="button" className="dz-list-row" key={p.id} onClick={()=>go({view:'projects',id:p.id})}><Icon name="folder"/><span><strong>{p.name}</strong><small dir="ltr">{p.path}</small></span><Icon name="chevron"/></button>)}</div>
  {create&&<NewApp close={()=>setCreate(false)} done={p=>{setCreate(false);void reload().then(()=>go({view:'projects',id:p.id}))}}/>}
  {clone&&<CloneDialog close={()=>setClone(false)} done={p=>{setClone(false);void reload().then(()=>go({view:'projects',id:p.id}))}}/>}
  {id==='new'&&<FolderPicker close={()=>go({view:'projects'})} done={p=>{void reload().then(()=>go({view:'projects',id:p.id}))}}/>}
 </Page>;
}

type Task=Omit<Run,"verdict">&{verdict?:string;title:string;latest:string|null};
export function Tasks(){
 const {version,go,status,confirm,toast}=useApp(),act=useAct();
 const tasks=useLoad(()=>call<Task[]>('tasks'),[version,status.active.length]);
 const active=(tasks.data??[]).filter(r=>isActive(r.status)),past=(tasks.data??[]).filter(r=>!isActive(r.status)),now=useNow(active.length>0);
 const row=(r:Task)=><div className="dz-task" key={r.id}><button type="button" className="dz-list-row" onClick={()=>go({view:'chat',id:r.conversation_id})}><i className={`dz-dot is-${r.status}`}/><span><strong dir="auto">{r.title}</strong><small>{label(r.status==='completed'&&r.verdict&&r.verdict!=='done'?`verdict_${r.verdict}`:r.status)}{r.latest&&<> · {title(r.latest)}</>}{r.error&&<> · {explain(r.error)}</>}</small></span><small className="dz-task-meta">{label(r.mode)} · {r.started_ms?duration((r.ended_ms??now)-r.started_ms):t('Not started')}<br/>{date(r.created_ms)}</small></button>{isActive(r.status)&&<RunControls run={r}/>}</div>;
 return <Page title={t('Active tasks')} intro={t('Work continues while you use other chats. Closing DAKZO completely interrupts it.')} actions={active.length>0&&<Button icon="stop" onClick={()=>void confirm({title:t('Cancel all running tasks?'),body:t('Their activity and partial answers are kept.'),action:t('Cancel all')}).then(ok=>{if(ok)void act(async()=>{const r=await call<{requested:number}>('cancel_all');toast(t('Cancellation requested for {n} task(s)',{n:r.requested}))})})}>{t('Cancel all')}</Button>}>
  {status.waiting&&<p className="dz-warn"><Icon name="alert"/>{explain(status.waiting)}</p>}
  <Urgent/>
  {tasks.error&&<Failed text={tasks.error} retry={tasks.reload}/>}
  {active.length?active.map(row):!tasks.loading&&<Empty icon="pulse" title={t('Nothing is running')}><p>{t('Tasks you start in a chat appear here.')}</p></Empty>}
  {past.length>0&&<section><h2>{t('Recent')}</h2>{past.map(row)}</section>}
 </Page>;
}

const blank:Omit<Schedule,'id'|'project'|'next_ms'|'last_ms'|'conversation_id'>={name:'',prompt:'',mode:'ask',project_id:null,kind:'daily',at_ms:null,minutes:540,weekday:1,catch_up:1,enabled:1};
const pad=(n:number)=>String(n).padStart(2,'0');
export const local=(ms:number)=>{const d=new Date(ms);return `${d.getFullYear()}-${pad(d.getMonth()+1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`};
function when(s:Schedule):string{
 const time=`${pad(Math.floor(s.minutes/60))}:${pad(s.minutes%60)}`;
 return s.kind==='once'?s.at_ms?date(s.at_ms):'':s.kind==='interval'?t('Every {n} minutes',{n:s.minutes}):s.kind==='daily'?t('Every day at {time}',{time}):t('Every {day} at {time}',{day:weekday(s.weekday),time});
}
export function Schedules(){
 const {projects,go,confirm,toast,version}=useApp(),act=useAct();
 const all=useLoad(()=>call<Schedule[]>('schedules'),[version]);
 const [draft,setDraft]=useState<(typeof blank&{id?:string})|null>(null);
 const set=(change:Partial<typeof blank>)=>setDraft(d=>d&&{...d,...change});
 const save=(s:typeof blank&{id?:string})=>act(async()=>{await call('save_schedule',{id:s.id??null,name:s.name,prompt:s.prompt,mode:s.mode,project_id:s.project_id,kind:s.kind,at_ms:s.kind==='once'?s.at_ms:null,minutes:s.minutes,weekday:s.weekday,catch_up:!!s.catch_up,enabled:!!s.enabled});setDraft(null);all.reload();toast(t('Saved'),'success')});
 return <Page title={t('Scheduled tasks')} intro={t('Scheduled tasks run while DAKZO is open or in the tray. They can read and report, but never change files.')} actions={<Button kind="primary" icon="plus" onClick={()=>setDraft({...blank})}>{t('New schedule')}</Button>}>
  {all.error&&<Failed text={all.error} retry={all.reload}/>}
  {all.data?.length===0&&<Empty icon="clock" title={t('No scheduled tasks')}><p>{t('Example: review uncommitted changes every weekday evening.')}</p></Empty>}
  <div className="dz-list">{all.data?.map(s=><div className="dz-list-row" key={s.id}><Icon name="clock"/><span><strong dir="auto">{s.name}</strong><small>{when(s)} · {label(s.mode)}{s.project&&<> · {s.project}</>}</small><small>{s.enabled?s.next_ms?t('Next: {time}',{time:date(s.next_ms)}):'':t('Off')}{s.last_ms&&<> · {t('Last: {time}',{time:date(s.last_ms)})}</>}</small></span>
   <Switch label={t('Enabled')} on={!!s.enabled} change={on=>void save({...s,enabled:on?1:0})}/>
   <Menu label={t('Options')} items={[{label:t('Edit'),icon:'edit',run:()=>setDraft(s)},{label:t('Open results'),icon:'history',disabled:!s.conversation_id,run:()=>go({view:'chat',id:s.conversation_id!})},null,{label:t('Delete'),icon:'trash',danger:true,run:()=>void confirm({title:t('Delete this schedule?'),body:s.name,action:t('Delete'),danger:true}).then(ok=>{if(ok)void act(async()=>{await call('delete_schedule',{id:s.id});all.reload()})})}]}/></div>)}</div>
  <Triggers/><CalendarPart/>
  {draft&&<Dialog title={draft.id?t('Edit schedule'):t('New schedule')} onClose={()=>setDraft(null)}><form onSubmit={e=>{e.preventDefault();void save(draft)}}>
   <Field label={t('Name')}><input className="dz-input" required maxLength={100} value={draft.name} onChange={e=>set({name:e.target.value})}/></Field>
   <Field label={t('What should DAKZO do?')}><textarea className="dz-input" required rows={4} dir="auto" value={draft.prompt} onChange={e=>set({prompt:e.target.value})}/></Field>
   <div className="dz-columns"><Field label={t('Repeat')}><select className="dz-input" value={draft.kind} onChange={e=>{const kind=e.target.value as Schedule['kind'];set({kind,minutes:kind==='interval'?60:540,at_ms:kind==='once'?Date.now()+3600_000:null})}}>{(['once','interval','daily','weekly'] as const).map(k=><option key={k} value={k}>{label(k)}</option>)}</select></Field>
   {draft.kind==='once'&&<Field label={t('Date and time')}><input className="dz-input" type="datetime-local" required value={draft.at_ms?local(draft.at_ms):''} onChange={e=>set({at_ms:e.target.value?new Date(e.target.value).getTime():null})}/></Field>}
   {draft.kind==='interval'&&<Field label={t('Minutes between runs')}><input className="dz-input" type="number" min={15} max={43200} required value={draft.minutes} onChange={e=>set({minutes:Number(e.target.value)})}/></Field>}
   {draft.kind==='weekly'&&<Field label={t('Day')}><select className="dz-input" value={draft.weekday} onChange={e=>set({weekday:Number(e.target.value)})}>{[0,1,2,3,4,5,6].map(d=><option key={d} value={d}>{weekday(d)}</option>)}</select></Field>}
   {(draft.kind==='daily'||draft.kind==='weekly')&&<Field label={t('Time')}><input className="dz-input" type="time" required value={`${pad(Math.floor(draft.minutes/60))}:${pad(draft.minutes%60)}`} onChange={e=>{const [h,m]=e.target.value.split(':').map(Number);if(Number.isFinite(h)&&Number.isFinite(m))set({minutes:h*60+m})}}/></Field>}
   <Field label={t('Mode')}><select className="dz-input" value={draft.mode} onChange={e=>set({mode:e.target.value as Mode})}>{(['ask','plan','review'] as const).map(m=><option key={m} value={m}>{label(m)}</option>)}</select></Field>
   <Field label={t('Project')}><select className="dz-input" value={draft.project_id??''} onChange={e=>set({project_id:e.target.value||null})}><option value="">{t('No project')}</option>{projects.map(p=><option key={p.id} value={p.id}>{p.name}</option>)}</select></Field></div>
   <Switch label={t('Run late if DAKZO was closed')} on={!!draft.catch_up} change={on=>set({catch_up:on?1:0})}/>
   <footer className="dz-actions"><Button onClick={()=>setDraft(null)}>{t('Cancel')}</Button><Button kind="primary" type="submit">{t('Save')}</Button></footer>
  </form></Dialog>}
 </Page>;
}

export function Files({id}:{id?:string|null}){
 const {go,confirm,toast,version}=useApp(),act=useAct();
 const all=useLoad(()=>call<Artifact[]>('artifacts'),[version]);
 const open=useLoad(()=>id?call<Artifact>('artifact',{id}):Promise.resolve(null),[id]);
 const [query,setQuery]=useState('');
 const save=(a:Artifact)=>void act(async()=>{const r=await call<{path:string}>('export_artifact',{id:a.id});toast(t('Saved to {path}',{path:r.path}),'success')});
 const a=open.data;
 return <Page title={t('Files & artifacts')} intro={t('Documents and code that DAKZO created for you. Each save keeps the earlier versions.')}>
  {all.error&&<Failed text={all.error} retry={all.reload}/>}
  {all.data?.length===0?<Empty icon="file" title={t('No files yet')}><p>{t('Ask DAKZO to save a document, table or code file.')}</p></Empty>:<input className="dz-input" type="search" value={query} onChange={e=>setQuery(e.target.value)} placeholder={t('Filter files')} aria-label={t('Filter files')}/>}
  <div className="dz-list">{all.data?.filter(f=>f.name.toLowerCase().includes(query.toLowerCase())).map(f=><div className="dz-list-row" key={f.id}><Icon name="file"/><button type="button" className="dz-cell" onClick={()=>go({view:'files',id:f.id})}><strong dir="auto">{f.name}</strong><small>v{f.version} · {bytes(f.size)} · {date(f.created_ms)}{f.conversation&&<> · {f.conversation}</>}</small></button><Button kind="ghost" icon="download" label={t('Save to Downloads')} onClick={()=>save(f)}/><Menu label={t('Options')} items={[{label:t('Open the chat'),icon:'history',disabled:!f.conversation_id,run:()=>go({view:'chat',id:f.conversation_id!})},null,{label:t('Delete'),icon:'trash',danger:true,run:()=>void confirm({title:t('Delete this file?'),body:f.name,action:t('Delete'),danger:true}).then(ok=>{if(ok)void act(async()=>{await call('delete_artifact',{id:f.id});all.reload()})})}]}/></div>)}</div>
  {open.error&&id&&<Failed text={open.error}/>}
  {id&&a&&<Dialog wide title={`${a.name} · v${a.version}`} onClose={()=>go({view:'files'})}><div className="dz-row">{a.text!==undefined&&<CopyButton text={a.text}/>}<Button icon="download" onClick={()=>save(a)}>{t('Save to Downloads')}</Button></div>{a.data_url?<img className="dz-preview" src={a.data_url} alt={a.name}/>:a.text===undefined?<p>{t('This format cannot be previewed')}</p>:a.mime==='text/markdown'?<Markdown text={a.text}/>:<Code text={a.text} lang={a.name.split('.').pop()??''}/>}</Dialog>}
 </Page>;
}

export function Connections(){
 const {settings,setSetting,projects,go}=useApp();
 const health=useLoad(()=>call<Health>('health'),[]);
 const remote=useLoad(async()=>{for(const p of projects){const i=await call<Info>('project_info',{id:p.id}).catch(()=>null);if(i?.git?.remote)return {project:p.name,url:i.git.remote}}return null},[projects.length]);
 const h=health.data;
 const card=(icon:IconName,name:string,state:'on'|'off'|'error'|'locked',status:string,body:React.ReactNode)=><section className="dz-connection" key={name}><Icon name={icon} size={22}/><div><h2>{name}<span className={`dz-tag is-${state}`}>{status}</span></h2>{body}</div></section>;
 const web=settings.web==='1';
 return <Page title={t('Connected applications')} intro={t('What DAKZO can reach right now. Each status is checked when you open this page.')} actions={<Button icon="retry" disabled={health.loading} onClick={health.reload}>{health.loading?t('Checking…'):t('Check again')}</Button>}>
  {health.error&&<Failed text={health.error} retry={health.reload}/>}
  {h&&<>
   {card('brain',t('Local AI (Ollama)'),h.ollama?'error':h.models.length?'on':'off',h.ollama?t('Not reachable'):h.models.length?t('Connected'):t('No models'),h.ollama||!h.models.length?<><p>{explain(h.ollama??'NO_LOCAL_MODELS')}</p><ol className="dz-steps"><li>{t('Install Ollama from ollama.com and start it.')}</li><li>{t('In the Ollama app, choose a model that fits your computer and download it.')}</li><li>{t('Return here and select Check again.')}</li></ol></>:<><p>{t('Free and private: models run on this computer at 127.0.0.1:11434.')}</p><Field label={t('Default model')} hint={t('Automatic picks an installed model for each request.')}><select className="dz-input" value={settings.default_model??''} onChange={e=>void setSetting('default_model',e.target.value)}><option value="">{t('Automatic model')}</option>{h.models.map(m=><option key={m.name} value={m.name}>{m.name} · {bytes(m.size)}</option>)}</select></Field></>)}
   {card('git','Git',h.git?'on':'error',h.git?t('Ready'):t('Not found'),<p>{h.git??t('Install Git for Windows to use history, commits and branches.')}</p>)}
   {card('git','GitHub',remote.data?'on':'off',remote.data?t('Remote found'):t('No remote'),<p>{remote.data?<><bdi>{remote.data.project}</bdi> → <bdi dir="ltr">{remote.data.url}</bdi>. {t('Pushes use the sign-in already saved in Git on this computer, and each push needs your approval.')}</>:t('Add a project whose Git remote is on GitHub. DAKZO uses the sign-in already saved in Git and never asks for your password.')}</p>)}
   {card('terminal',t('Isolated test sandbox'),h.sandbox?h.sandbox.error?'error':'on':'off',h.sandbox?label(h.sandbox.status):t('Not available'),<><p>{t('Runs your project’s tests in a container without network access.')}</p>{h.sandbox?.error&&<p>{explain(h.sandbox.error)}</p>}<Button onClick={()=>go({view:'engine'})}>{t('Open Engine room')}</Button></>)}
   {card('globe',t('Browser testing'),h.browser?'on':'off',h.browser?t('Ready'):t('Not found'),<p>{h.browser?t('In Execute mode, DAKZO can test an app that runs on this computer in {browser}. You approve the steps. The browser starts empty, without your sign-ins, and cannot reach other sites.',{browser:h.browser}):t('Install Microsoft Edge or Google Chrome to test your apps in a browser.')}</p>)}
   {card('globe',t('Web pages'),web?'on':'off',web?t('On'):t('Off'),<><p>{t('Lets DAKZO read a public web page after you approve its exact address. It can also search Wikipedia and compare several pages. It sends no cookies, files or chat text. There is no general web search.')}</p><Switch label={t('Allow DAKZO to ask to open web pages')} on={web} change={on=>void setSetting('web',on?'1':'0')}/></>)}
   {card('spark','ChatGPT, Claude, Gemini','locked',t('Not available'),<p>{t('DAKZO does not use cloud AI. A ChatGPT or Claude subscription does not include API access, API use costs money, and the project’s spending and account approvals are still pending. No key can be entered yet.')}</p>)}
   {card('plug',t('iPhone and remote access'),'locked',t('Not available'),<p>{t('DAKZO accepts no connections from other devices. Remote access needs a separate security approval first.')}</p>)}
  </>}
 </Page>;
}

type MemoryDraft={id?:string;project_id:string|null;kind:string;content:string;files:string};
export function MemoryView(){
 const {projects,confirm,toast,version}=useApp(),act=useAct();
 const all=useLoad(()=>call<Memory[]>('memories'),[version]);
 const [draft,setDraft]=useState<MemoryDraft|null>(null),[old,setOld]=useState<Memory|null>(null);
 const edit=(m:Memory)=>setDraft({id:m.id,project_id:m.project_id,kind:m.kind,content:m.content,files:m.files.join('\n')});
 const save=(m:MemoryDraft)=>act(async()=>{await call('save_memory',{id:m.id??null,project_id:m.project_id,kind:m.kind,content:m.content,files:m.project_id?m.files.split('\n'):[]});setDraft(null);all.reload();toast(t('Saved'),'success')});
 // Saving again records the files as they are now. A deleted file is dropped.
 const confirmed=(m:Memory)=>save({...m,files:m.files.filter(f=>!m.stale.some(s=>s.missing&&s.path===f)).join('\n')});
 const change=(op:string,args:Record<string,unknown>)=>void act(async()=>{await call(op,args);all.reload()});
 const forget=(m:Memory)=>void confirm({title:t('Forget this?'),body:m.content,action:t('Forget'),danger:true}).then(ok=>{if(ok)change('delete_memory',{id:m.id})});
 const list=all.data??[],current=list.filter(m=>!m.superseded_by),replaced=list.filter(m=>m.superseded_by);
 const proposed=current.filter(m=>m.status==='proposed'),approved=current.filter(m=>m.status==='approved');
 const pairs=current.flatMap(m=>m.conflicts.filter(c=>c.preferred===false).map(c=>[current.find(x=>x.id===c.id)!,m] as const)).filter(([a])=>a);
 const twins=current.flatMap(m=>(m.twins??[]).filter(c=>c.preferred===false).map(c=>[current.find(x=>x.id===c.id)!,m] as const)).filter(([a])=>a);
 const meta=(m:Memory)=><small>{label(m.kind)} · {m.project??t('All chats')} · {title(m.source)} · {date(m.updated_ms)}{m.files.length>0&&<> · <bdi dir="ltr">{m.files.join(', ')}{m.revision&&` @ ${m.revision}`}</bdi></>}{m.trust&&!m.superseded_by&&<> · <span className={`dz-trust is-${m.trust.level}`}>{label(`trust_${m.trust.level}`)}: {label(`why_${m.trust.why}`)}</span></>}</small>;
 const doubt=(m:Memory)=>m.stale.length>0&&<small className="dz-doubt"><Icon name="alert" size={14}/> {t('May be outdated. Changed since saving: {files}',{files:m.stale.map(s=>s.path).join(', ')})}</small>;
 return <Page title={t('Memory')} intro={t('Only approved memories are used in chats. They stay on this computer.')} actions={<Button kind="primary" icon="plus" onClick={()=>setDraft({project_id:null,kind:'preference',content:'',files:''})}>{t('Add memory')}</Button>}>
  {all.error&&<Failed text={all.error} retry={all.reload}/>}
  {pairs.length>0&&<section><h2>{t('These may contradict each other')}</h2><p className="dz-muted">{t('Approved memories that contradict each other are not used until you choose.')}</p>{pairs.map(pair=><div className="dz-conflict" key={pair[0].id+pair[1].id}>{pair.map((m,i)=><div className="dz-list-row" key={m.id}><Icon name="alert"/><span><strong dir="auto">{m.content}</strong>{meta(m)}{i===0&&<small>{t('Suggested choice')}</small>}{doubt(m)}</span><Button kind={i===0?'primary':'plain'} onClick={()=>change('resolve_memory',{keep:m.id,other:pair[1-i].id,both:false})}>{t('Use this one')}</Button></div>)}<div className="dz-actions"><Button onClick={()=>change('resolve_memory',{keep:pair[0].id,other:pair[1].id,both:true})}>{t('Both are right')}</Button></div></div>)}</section>}
  {twins.length>0&&<section><h2>{t('These say the same')}</h2><p className="dz-muted">{t('Only one of them is sent to the AI.')}</p>{twins.map(([a,b])=><div className="dz-conflict" key={a.id+b.id}>{[a,b].map(m=><div className="dz-list-row" key={m.id}><Icon name="brain"/><span><strong dir="auto">{m.content}</strong>{meta(m)}</span><Button onClick={()=>change('resolve_memory',{keep:m.id,other:m===a?b.id:a.id,both:false})}>{t('Keep this one')}</Button></div>)}<div className="dz-actions"><Button onClick={()=>change('resolve_memory',{keep:a.id,other:b.id,both:true})}>{t('Keep both')}</Button></div></div>)}</section>}
  {proposed.length>0&&<section><h2>{t('Suggested by DAKZO')}</h2><div className="dz-list">{proposed.map(m=><div className="dz-list-row" key={m.id}><Icon name="spark"/><span><strong dir="auto">{m.content}</strong>{meta(m)}</span><Button onClick={()=>change('delete_memory',{id:m.id})}>{t('Dismiss')}</Button><Button kind="primary" onClick={()=>void confirmed(m)}>{t('Remember')}</Button></div>)}</div></section>}
  {all.data?.length===0&&<Empty icon="brain" title={t('Nothing remembered yet')}><p>{t('Add preferences or facts you do not want to repeat.')}</p></Empty>}
  <div className="dz-list">{approved.map(m=><div className="dz-list-row" key={m.id}><Icon name="brain"/><span><strong dir="auto">{m.content}</strong>{meta(m)}{doubt(m)}</span>{(m.stale.length>0||m.trust?.why==='old')&&<Button onClick={()=>void confirmed(m)}>{t('Still right')}</Button>}<Menu label={t('Options')} items={[{label:t('Edit'),icon:'edit',run:()=>edit(m)},{label:t('Earlier versions'),icon:'history',disabled:!m.versions.length,run:()=>setOld(m)},{label:t('Forget'),icon:'trash',danger:true,run:()=>forget(m)}]}/></div>)}</div>
  {replaced.length>0&&<details><summary>{t('Replaced')} ({replaced.length})</summary><div className="dz-list">{replaced.map(m=><div className="dz-list-row" key={m.id}><Icon name="history"/><span><strong dir="auto">{m.content}</strong>{meta(m)}</span><Menu label={t('Options')} items={[{label:t('Use again'),icon:'history',run:()=>change('restore_memory',{id:m.id})},{label:t('Forget'),icon:'trash',danger:true,run:()=>forget(m)}]}/></div>)}</div></details>}
  {old&&<Dialog title={t('Earlier versions')} onClose={()=>setOld(null)}><div className="dz-list">{old.versions.map((v,i)=><div className="dz-list-row" key={i}><span><strong dir="auto">{v.content}</strong><small>{label(v.kind)} · {date(v.updated_ms)}</small></span><Button onClick={()=>{edit({...old,kind:v.kind,content:v.content});setOld(null)}}>{t('Use this version')}</Button></div>)}</div></Dialog>}
  {draft&&<Dialog title={draft.id?t('Edit memory'):t('Add memory')} onClose={()=>setDraft(null)}><form onSubmit={e=>{e.preventDefault();void save(draft)}}><Field label={t('What should DAKZO remember?')} hint={t('Do not store passwords or keys.')}><textarea className="dz-input" rows={3} required maxLength={1500} dir="auto" value={draft.content} onChange={e=>setDraft({...draft,content:e.target.value})}/></Field><div className="dz-columns"><Field label={t('Type')}><select className="dz-input" value={draft.kind} onChange={e=>setDraft({...draft,kind:e.target.value})}>{['preference','fact','rule','lesson','solution'].map(k=><option key={k} value={k}>{label(k)}</option>)}</select></Field><Field label={t('Use in')}><select className="dz-input" value={draft.project_id??''} onChange={e=>setDraft({...draft,project_id:e.target.value||null})}><option value="">{t('All chats')}</option>{projects.map(p=><option key={p.id} value={p.id}>{p.name}</option>)}</select></Field></div>
   {draft.project_id&&<Field label={t('Files and tests it depends on')} hint={t('Optional, one path per line. DAKZO warns you when one of them changes.')}><textarea className="dz-input dz-paths" rows={2} dir="ltr" value={draft.files} onChange={e=>setDraft({...draft,files:e.target.value})}/></Field>}
   <footer className="dz-actions"><Button onClick={()=>setDraft(null)}>{t('Cancel')}</Button><Button kind="primary" type="submit">{t('Save')}</Button></footer></form></Dialog>}
 </Page>;
}

export function Notifications(){
 const {go,reload,status}=useApp();
 const all=useLoad(()=>call<Notice[]>('notifications'),[status.unread]);
 useEffect(()=>{if(all.data?.some(n=>!n.read)){const timer=setTimeout(()=>void call('read_notifications').then(reload,()=>{}),1500);return()=>clearTimeout(timer)}},[all.data]);
 return <Page title={t('Notifications')}>{all.error&&<Failed text={all.error} retry={all.reload}/>}{all.data?.length===0&&<Empty icon="bell" title={t('No notifications')}/>}<div className="dz-list">{all.data?.map(n=><button type="button" className={n.read?'dz-list-row':'dz-list-row is-new'} key={n.id} disabled={!n.conversation_id&&!['Daily summary','Project check'].includes(n.title)} onClick={()=>go(n.conversation_id?{view:'chat',id:n.conversation_id}:{view:n.title==='Project check'?'projects':'dashboard'})}><Icon name={n.severity==='approval'?'shield':n.severity==='info'?'check':'alert'}/><span><strong>{title(n.title)}</strong><small dir="auto">{title(n.body)}</small></span><small>{relative(n.created_ms)}</small></button>)}</div></Page>;
}

type Usage={model:string;mode:string;runs:number;completed:number;failed:number;input_tokens:number;output_tokens:number;feedback:number;busy_ms:number};
export function UsageTable(){
 const usage=useLoad(()=>call<Usage[]>('usage'),[]);
 if(!usage.data?.length)return <p className="dz-muted">{usage.error||t('No usage recorded yet')}</p>;
 return <div className="dz-table" tabIndex={0}><table><thead><tr>{['Model','Mode','Tasks','Completed','Failed','Input tokens','Output tokens','Time','Rating'].map(h=><th scope="col" key={h}>{t(h)}</th>)}</tr></thead><tbody>{usage.data.map(u=><tr key={u.model+u.mode}><td><bdi>{u.model}</bdi></td><td>{label(u.mode)}</td><td>{u.runs}</td><td>{u.completed}</td><td>{u.failed}</td><td>{u.input_tokens.toLocaleString()}</td><td>{u.output_tokens.toLocaleString()}</td><td>{duration(u.busy_ms)}</td><td>{u.feedback>0?`+${u.feedback}`:u.feedback}</td></tr>)}</tbody></table></div>;
}
/** Counts and links from recorded work, for today or an earlier day. */
function DaySummary(){
 const {go,version}=useApp(),[day,setDay]=useState<string|null>(null),found=useLoad(()=>call<Day>('day_summary',{day}),[day,version]),d=found.data;
 if(!d)return <p className="dz-muted">{found.error||t('Loading…')}</p>;
 const move=(n:number)=>setDay(new Date(Date.parse(`${d.day}T00:00:00Z`)+n*86_400_000).toISOString().slice(0,10));
 const facts:[string,number][]=[[t('Completed'),d.completed],[t('Not finished'),d.failed],[t('Cancelled'),d.cancelled],[t('Files changed'),d.files_changed],[t('Commits'),d.commits],[t('Pushes'),d.pushes],[t('Approved by you'),d.approved],[t('Rejected by you'),d.rejected],[t('Files saved'),d.saved_files]];
 return <><div className="dz-row"><Button kind="ghost" icon="chevron" className="dz-to-back" label={t('Previous day')} onClick={()=>move(-1)}/><strong>{dayName(d.day)}</strong><Button kind="ghost" icon="chevron" label={t('Next day')} disabled={day===null} onClick={()=>move(1)}/>{day!==null&&<Button kind="ghost" onClick={()=>setDay(null)}>{t('Today')}</Button>}</div>
  <dl className="dz-day">{facts.map(([name,n])=><div key={name}><dt>{name}</dt><dd>{n}</dd></div>)}</dl>
  {d.tasks.length?<div className="dz-list">{d.tasks.slice(0,8).map(r=><button type="button" className="dz-list-row" key={r.id} onClick={()=>go({view:'chat',id:r.conversation_id})}><span><strong dir="auto">{r.title}</strong><small>{label(r.status)}{r.error&&<> · {explain(r.error)}</>} · {r.files||r.commits||r.tests?t('Recorded: {a} files, {b} commits, {c} tests',{a:r.files,b:r.commits,c:r.tests}):t('No change or test recorded')}</small></span><small>{clock(r.ended_ms)}</small></button>)}</div>:<p className="dz-muted">{t('No finished tasks on this day')}</p>}
  {d.blocked.length>0&&<p className="dz-warn"><Icon name="alert"/><span>{t('Roadmaps that need you: {names}',{names:d.blocked.map(b=>b.title).join(', ')})}</span></p>}</>;
}
const CARDS=['day','milestones','tasks','approvals','recent','schedules','health','usage'] as const;
type Card=typeof CARDS[number];
export function Dashboard(){
 const {settings,setSetting,conversations,go,version,status}=useApp();
 const [arrange,setArrange]=useState(false);
 const boards=boardsOf(settings),stored=boards.active?boards.list[boards.active]:settings.dashboard;
 const saved=stored===undefined?[...CARDS]:stored.split(',').filter((c):c is Card=>(CARDS as readonly string[]).includes(c));
 const tasks=useLoad(()=>call<Task[]>('tasks'),[version]),schedules=useLoad(()=>call<Schedule[]>('schedules'),[version]),health=useLoad(()=>call<Health>('health'),[]);
 const names:Record<Card,string>={day:t('Daily summary'),milestones:t('Milestone reports'),tasks:t('Active tasks'),approvals:t('Waiting for you'),recent:t('Recent chats'),schedules:t('Next scheduled'),health:t('System'),usage:t('AI usage')};
 const write=(cards:Card[])=>void(boards.active?setSetting('dashboards',JSON.stringify({...boards,list:{...boards.list,[boards.active]:cards.join(',')}})):setSetting('dashboard',cards.join(',')));
 const active=(tasks.data??[]).filter(r=>isActive(r.status)),waiting=active.filter(r=>r.status==='waiting_approval');
 const line=(key:string,text:React.ReactNode,meta:React.ReactNode,run?:()=>void)=><button type="button" className="dz-list-row" key={key} disabled={!run} onClick={run}><span><strong dir="auto">{text}</strong><small>{meta}</small></span></button>;
 const none=(text:string)=><p className="dz-muted">{text}</p>;
 const body:Record<Card,()=>React.ReactNode>={
  day:()=><DaySummary/>,
  milestones:()=><Milestones/>,
  tasks:()=>active.length?active.map(r=>line(r.id,r.title,<>{label(r.status)}{r.latest&&<> · {title(r.latest)}</>}</>,()=>go({view:'chat',id:r.conversation_id}))):none(t('Nothing is running')),
  approvals:()=>waiting.length?waiting.map(r=>line(r.id,r.title,r.latest&&title(r.latest),()=>go({view:'chat',id:r.conversation_id}))):none(t('No approvals are waiting')),
  recent:()=>conversations.length?conversations.slice(0,6).map(c=>line(c.id,c.title,relative(c.updated_ms),()=>go({view:'chat',id:c.id}))):none(t('No chats yet')),
  schedules:()=>{const next=(schedules.data??[]).filter(s=>s.next_ms).slice(0,5);return next.length?next.map(s=>line(s.id,s.name,date(s.next_ms!),()=>go({view:'schedules'}))):none(t('No scheduled tasks'))},
  health:()=>{const h=health.data;return h?<dl className="dz-facts"><div><dt>{t('AI execution')}</dt><dd>{status.blocked?explain(status.blocked):t('Allowed')}</dd></div><div><dt>Ollama</dt><dd>{h.ollama?explain(h.ollama):t('Installed models: {n}',{n:h.models.length})}</dd></div><div><dt>Git</dt><dd>{h.git??t('Not found')}</dd></div><div><dt>{t('Version')}</dt><dd>{h.version}</dd></div></dl>:none(health.error||t('Loading…'))},
  usage:()=><UsageTable/>,
 };
 return <Page title={t('Dashboard')} actions={<Button icon="grid" aria-pressed={arrange} onClick={()=>setArrange(!arrange)}>{arrange?t('Done'):t('Customise')}</Button>}>
  {arrange&&<BoardChoice cards={saved}/>}
  {arrange&&<div className="dz-arrange">{[...saved,...CARDS.filter(c=>!saved.includes(c))].map(c=>{const at=saved.indexOf(c),on=at>=0;return <div key={c}><label className="dz-inline"><input type="checkbox" checked={on} onChange={()=>write(on?saved.filter(x=>x!==c):[...saved,c])}/>{names[c]}</label><Button kind="ghost" icon="chevron" className="dz-to-up" label={t('Move {name} up',{name:names[c]})} disabled={at<=0} onClick={()=>{const n=[...saved];[n[at-1],n[at]]=[n[at],n[at-1]];write(n)}}/><Button kind="ghost" icon="chevron" className="dz-to-down" label={t('Move {name} down',{name:names[c]})} disabled={!on||at===saved.length-1} onClick={()=>{const n=[...saved];[n[at+1],n[at]]=[n[at],n[at+1]];write(n)}}/></div>})}</div>}
  <div className="dz-cards">{saved.map(c=><section key={c} className={c==='usage'||c==='day'||c==='milestones'?'dz-span':''}><h2>{names[c]}</h2>{body[c]()}</section>)}</div>
  {!saved.length&&<Empty icon="grid" title={t('All cards are hidden')}><p>{t('Select Customise to show some.')}</p></Empty>}
 </Page>;
}
