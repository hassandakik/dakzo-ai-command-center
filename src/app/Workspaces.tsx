import React,{useState} from 'react';
import {t} from './i18n';
import {work,type Tool} from './ProjectTools';
import {Button,Failed,Icon,Switch,useAct,useApp,useLoad} from './ui';

type Space={id:string;name:string;project_id:string;branch:string;there:boolean;files:string[];commits:number;uncommitted:boolean;merged:boolean};
type State={git:boolean;auto:boolean;parent:{id:string;name:string;branch:string}|null;list:Space[];clashes:{a:string;b:string|null;files:string[]}[]};

export function Workspaces({p}:Tool){
 const {version,status,confirm,toast,go}=useApp(),act=useAct(),state=useLoad(()=>work<State>({do:'workspaces',project_id:p.id}),[p.id,version]),s=state.data;
 const [task,setTask]=useState(''),[busy,setBusy]=useState(false);
 if(!s)return state.error?<Failed text={state.error} retry={state.reload}/>:<p className="dz-muted">{t('Loading…')}</p>;
 const openProject=(id:string)=>go({view:'chat',id:null,project:id});
 if(s.parent)return <p><Icon name="branch"/> {t('This is a workspace of {name} on the branch {branch}.',{name:s.parent.name,branch:s.parent.branch})}</p>;
 if(!s.git)return <p className="dz-muted">{t('This folder is not a Git repository')}</p>;
 const run=async(f:()=>Promise<unknown>,done?:string)=>{setBusy(true);const ok=await act(async()=>{await f();return true});setBusy(false);state.reload();if(ok&&done)toast(done,'success')};
 return <><p className="dz-muted">{t('A workspace is a folder and branch of its own for one task. Several tasks can work at the same time, and this folder and its branches stay untouched until you merge.')}</p>
  <Switch label={t('Give every new changing task its own workspace')} hint={t('This also counts for roadmap steps that change files. A later step goes on in the folder of the step before it.')} on={s.auto} change={on=>void run(()=>work({do:'auto_workspaces',project_id:p.id,on}))}/>
  <form className="dz-row" onSubmit={e=>{e.preventDefault();void run(async()=>{await work({do:'new_workspace',project_id:p.id,task});setTask('')},t('Workspace created'))}}><input className="dz-input dz-grow" name="task" aria-label={t('What is the task?')} placeholder={t('What is the task?')} value={task} maxLength={80} onChange={e=>setTask(e.target.value)}/><Button type="submit" disabled={busy||!task.trim()||!!status.blocked}>{t('New workspace')}</Button></form>
  {s.clashes.map((c,i)=><p className="dz-warned dz-clash" key={i}><Icon name="alert"/> {c.b?t('“{a}” and “{b}” change the same places:',{a:c.a,b:c.b}):t('“{a}” no longer fits this branch:',{a:c.a})} <bdi dir="ltr">{c.files.join(', ')}</bdi></p>)}
  <div className="dz-list">{s.list.map(w=><div className="dz-list-row" key={w.id}><Icon name={w.merged?'check':'branch'}/><span><strong dir="auto">{w.name}</strong><small><bdi dir="ltr">{w.branch}</bdi> · {!w.there?t('The folder is missing'):w.merged?t('Merged'):t('{n} files changed, {m} commits',{n:w.files.length,m:w.commits})}{w.uncommitted&&<> · {t('has uncommitted work')}</>}</small></span>
    {w.there&&<Button kind="ghost" onClick={()=>openProject(w.project_id)}>{t('Start a chat')}</Button>}<Button kind="ghost" disabled={busy||!!status.blocked||w.uncommitted} title={w.uncommitted?t('Commit or undo its changes first.'):undefined} onClick={()=>void confirm({title:t('Close this workspace?'),body:t('Its folder is removed. The branch {name} stays in Git with all commits.',{name:w.branch}),action:t('Close workspace')}).then(ok=>{if(ok)void run(()=>work({do:'close_workspace',id:w.id}))})}>{t('Close workspace')}</Button></div>)}</div>
  {!s.list.length&&<p className="dz-muted">{t('No workspace is open.')}</p>}
  {s.list.some(w=>w.commits>0&&!w.merged)&&<p className="dz-muted">{t('To bring finished work into this branch, open the “Merge” part.')}</p>}
 </>;
}
