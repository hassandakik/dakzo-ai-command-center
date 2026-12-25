import React,{useState} from 'react';
import {SandboxReport} from './Sandbox';
import {explain,label,t} from './i18n';
import {work,type Tool} from './ProjectTools';
import {Button,Failed,Field,Icon,useAct,useApp,useLoad} from './ui';

type Item={id:string;name:string;state:string;text:string;points:string[];cause?:string|null;count?:number;by:string;branch?:string|null;project_id?:string|null;undo?:{branch:string;project_id:string}|null;next:string|null};
export type Improvements={own:boolean;list?:Item[];signals?:{error:string;count:number}[];job?:{running?:number;error?:string}|null};
/** DAKZO improves itself: ideas, own branches, and a way back. */
export function Improve({p}:Tool){
 const {version,go,confirm}=useApp(),act=useAct(),state=useLoad(()=>work<Improvements>({do:'improvements',project_id:p.id}),[p.id,version]),s=state.data;
 const [busy,setBusy]=useState(false),[name,setName]=useState(''),[text,setText]=useState(''),[points,setPoints]=useState(''),[report,setReport]=useState('report.xml');
 if(!s)return state.error?<Failed text={state.error} retry={state.reload}/>:<p className="dz-muted">{t('Loading…')}</p>;
 const run=async(f:()=>Promise<unknown>)=>{setBusy(true);const ok=await act(async()=>{await f();return true});setBusy(false);state.reload();return !!ok};
 const open=(id?:string|null)=>id&&go({view:'projects',id});
 const list=s.list??[],signals=s.signals??[],running=!!s.job?.running;
 return <><p className="dz-muted">{t('Each improvement gets its own folder and branch, a plan, tests and reviews. DAKZO never installs itself: the program you are using changes only when you merge, have a package built and checked, and install it yourself.')}</p>
  {!!signals.length&&<details><summary>{t('What failed more than once in the last month')}</summary><ul>{signals.map(x=><li key={x.error}>{explain(x.error)} · {t('{n} times',{n:x.count})}</li>)}</ul></details>}
  {running&&<p role="status" className="dz-ok"><Icon name="retry"/><span>{t('A local model is looking for ideas…')}</span></p>}{s.job?.error&&<p className="dz-warn"><Icon name="alert"/><span>{explain(s.job.error)}</span></p>}
  <div className="dz-actions"><Button icon="spark" disabled={busy||running||!signals.length} title={signals.length?undefined:explain('IMPROVE_NOTHING_RECORDED')} onClick={()=>void run(()=>work({do:'draft_improvements',project_id:p.id}))}>{t('Suggest improvements')}</Button></div>
  {list.map(i=><article className="dz-target dz-improvement" key={i.id}><h3 dir="auto">{i.name}</h3><p dir="auto">{i.text}</p><ul>{i.points.map((x,n)=><li key={n} dir="auto">{x}</li>)}</ul>
   <p className="dz-muted">{label(`improve_${i.state}`)}{i.by==='model'&&<> · {t('suggested by the model because of: {why}',{why:explain(i.cause??'')})}</>}{i.branch&&<> · <bdi dir="ltr">{i.branch}</bdi></>}{i.next&&i.state==='started'&&<> · {t('Next: {stage}',{stage:label(`stage_${i.next}`)})}</>}</p>
   <div className="dz-actions">
    {i.state==='idea'&&<Button kind="primary" disabled={busy} onClick={()=>void confirm({title:t('Work on this in a branch of its own?'),body:i.name,action:t('Start')}).then(ok=>{if(ok)void run(()=>work({do:'start_improvement',id:i.id,report}))})}>{t('Start in its own branch')}</Button>}
    {(i.state==='started'||i.state==='ready')&&<Button kind="primary" onClick={()=>open(i.project_id)}>{t('Open its workspace')}</Button>}
    {i.state==='ready'&&<span className="dz-muted">{t('Ready. Bring it in with "Merge" or "Pull request".')}</span>}
    {i.state==='in'&&(i.undo?<Button onClick={()=>open(i.undo?.project_id)}>{t('Open the branch that undoes it')}</Button>:<Button disabled={busy} onClick={()=>void run(()=>work({do:'undo_improvement',id:i.id}))}>{t('Prepare a branch that undoes it')}</Button>)}
    {['idea','started','ready'].includes(i.state)&&<Button kind="ghost" disabled={busy} onClick={()=>void confirm({title:t('Give up this improvement?'),body:t('Its folder is removed. The branch with its commits stays in Git.'),action:t('Give up')}).then(ok=>{if(ok)void run(()=>work({do:'drop_improvement',id:i.id}))})}>{t('Give up')}</Button>}</div></article>)}
  <details open={!list.length}><summary>{t('Your own idea')}</summary><form onSubmit={e=>{e.preventDefault();void run(()=>work({do:'save_improvement',project_id:p.id,name,text,points:points.split('\n').map(l=>l.trim()).filter(Boolean)})).then(ok=>{if(ok){setName('');setText('');setPoints('')}})}}>
   <Field label={t('Short name')}><input className="dz-input" name="improve-name" required maxLength={80} value={name} onChange={e=>setName(e.target.value)}/></Field>
   <Field label={t('What should be better?')}><textarea className="dz-input" name="improve-text" required minLength={10} maxLength={2000} rows={3} value={text} onChange={e=>setText(e.target.value)}/></Field>
   <Field label={t('How will you see that it is right?')}><textarea className="dz-input" name="improve-points" required rows={2} value={points} onChange={e=>setPoints(e.target.value)}/></Field>
   <Field label={t('Test report')}><input className="dz-input" name="improve-report" dir="ltr" value={report} onChange={e=>setReport(e.target.value)}/></Field><SandboxReport project={p.id} value={report} use={setReport}/>
   <Button type="submit" disabled={busy}>{t('Add this idea')}</Button></form></details></>;
}
