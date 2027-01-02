import React,{useLayoutEffect,useState} from 'react';
import {criteriaWriter} from './criteria-save';
import {SandboxReport} from './Sandbox';
import {explain,label,t} from './i18n';
import {useChatIn,work,type Tool} from './ProjectTools';
import {Button,Failed,Field,Icon,Switch,useAct,useApp,useLoad} from './ui';

type Stage='requirement'|'plan'|'tests'|'code'|'documents'|'review';
type Feature={id:string;name:string;number:string;text:string;conversation_id:string|null;plan:string|null;approved_ms:number|null;report:string;stages:{id:Stage;met:boolean;why:string}[];next:Stage|null;tests:string[];documents:string[];failed_first:{tests:string[]}|null;points:{id:string;text:string;state:string}[];done:boolean};
type State={features:Feature[];job:{running?:number;what?:string;error?:string}|null};
type Run=(r:Record<string,unknown>,saved?:()=>void)=>Promise<boolean>;

/** What the chat is asked to do at each stage; the owner reads and sends it. */
const request=(f:Feature)=>({
 tests:t('Write only the tests for {id}, no other code yet. Each test name starts with {id}. Follow this approved plan:',{id:f.number})+`\n${f.plan??''}`,
 code:t('Write the code for {id} so that its tests pass. Keep to the approved plan and the architecture. Do not change the tests:',{id:f.number})+`\n${f.plan??''}`,
 documents:t('Describe {id} in the documents of the project and in the changelog. Name {id} there. Change no code.',{id:f.number}),
 review:t('Commit the finished work for {id}. Name {id} in the commit message.',{id:f.number}),
}) as Partial<Record<Stage,string>>;

function Path({p,f,busy,job,run}:Tool&{f:Feature;busy:boolean;job:boolean;run:Run}){
 const {confirm}=useApp(),chat=useChatIn(p),[plan,setPlan]=useState<string|null>(null),text=plan??f.plan??'',ask=f.next?request(f)[f.next]:undefined;
 const open=()=>{if(!f.conversation_id)return;chat(f.conversation_id,ask)};
 return <article className="dz-target dz-feature"><h3><bdi>{f.number}</bdi> {f.name}</h3><p dir="auto">{f.text}</p>
  <ol className="dz-stages">{f.stages.map(s=><li key={s.id} data-stage={s.id} className={s.met?'is-met':s.id===f.next?'is-next':undefined} aria-current={s.id===f.next?'step':undefined}><Icon name={s.met?'check':'file'}/><span><strong>{label(`stage_${s.id}`)}</strong>{!s.met&&<small>{explain(s.why)}</small>}
   {s.id==='tests'&&!!f.tests.length&&<small dir="auto">{f.tests.join(', ')}{f.failed_first?` · ${t('failed before the code existed')}`:''}</small>}{s.id==='documents'&&!!f.documents.length&&<small dir="ltr">{f.documents.join(', ')}</small>}</span></li>)}</ol>
  {f.next==='plan'&&<><Field label={t('Plan')} hint={t('Change it as you like. The work follows the text you approve.')}><textarea className="dz-input" name="plan" disabled={busy} rows={10} dir="auto" value={text} onChange={e=>setPlan(e.target.value)}/></Field>
   <div className="dz-actions"><Button disabled={busy||job} onClick={()=>void run({do:'draft_plan',id:f.id},()=>setPlan(null))}>{t('Draft a plan')}</Button><Button kind="primary" disabled={busy||text.trim().length<20} onClick={()=>void run({do:'approve_plan',id:f.id,text})}>{t('Approve this plan')}</Button></div></>}
  {f.next&&f.next!=='plan'&&<div className="dz-actions">{f.next==='code'&&!f.failed_first&&<Button disabled={busy} onClick={()=>void run({do:'tests_failed_first',id:f.id})}>{t('Record that the tests fail now')}</Button>}<Button kind="primary" disabled={!f.conversation_id} title={f.conversation_id?undefined:explain('NOT_FOUND')} onClick={open}>{t('Continue in the chat')}</Button></div>}
  {!f.next&&<p className={f.done?'dz-ok':'dz-warn'}><Icon name={f.done?'check':'alert'}/><span>{f.done?t('Every stage and every point has its evidence.'):t('All stages are done. Confirm your points in the chat.')}</span></p>}
  {!!f.points.length&&<details><summary>{t('Your points ({n} of {m} confirmed)',{n:f.points.filter(p=>p.state==='met').length,m:f.points.length})}</summary><ul>{f.points.map(p=><li key={p.id} dir="auto">{p.text}</li>)}</ul></details>}
  {f.plan&&f.next!=='plan'&&<details><summary>{t('Approved plan')}</summary><pre className="dz-letter" dir="auto">{f.plan}</pre></details>}
  <div className="dz-actions">{f.conversation_id&&<Button kind="ghost" onClick={()=>chat(f.conversation_id!)}>{t('Open the chat')}</Button>}<Button kind="ghost" disabled={busy} onClick={()=>void confirm({title:t('Remove this path?'),body:t('The chat, the files and the requirement stay.'),action:t('Remove')}).then(ok=>{if(ok)void run({do:'close_feature',id:f.id})})}>{t('Remove this path')}</Button></div></article>;
}
export function Features({p}:Tool){return <FeatureEditor key={p.id} p={p}/>;}
function FeatureEditor({p}:Tool){
 const {version}=useApp(),act=useAct(),state=useLoad(()=>work<State>({do:'features',project_id:p.id}),[p.id,version]),s=state.data,first=useLoad(()=>work<{on:boolean}>({do:'points_first',project_id:p.id}),[p.id]);
 const [busy,setBusy]=useState(false),[name,setName]=useState(''),[text,setText]=useState(''),[points,setPoints]=useState(''),[report,setReport]=useState('report.xml');
 const [writer]=useState(criteriaWriter);
 useLayoutEffect(()=>writer.mount(setBusy),[writer]);
 if(!s)return state.error?<Failed text={state.error} retry={state.reload}/>:<p className="dz-muted">{t('Loading…')}</p>;
 const run:Run=(r,saved)=>writer.run(async()=>!!await act(async()=>{await work(r);return true}),()=>saved?.(),state.reload);
 return <><p className="dz-muted">{t('Leads one requirement through plan, tests, code, documents and review. A stage counts only with its evidence, and the page shows what comes next.')}</p>
  {first.data&&<Switch label={t('Every task that changes files first agrees with me on when it is done')} hint={t('The AI suggests points and changes nothing before you agree. This costs one more answer per task.')} on={first.data.on} change={on=>void run({do:'save_points_first',project_id:p.id,on},first.reload)}/>}
  {s.job?.running&&<p role="status" className="dz-ok"><Icon name="retry"/><span>{t('Drafting: {what}. This can take minutes on a slow computer.',{what:s.job.what??''})}</span></p>}{s.job?.error&&<p className="dz-warn"><Icon name="alert"/><span>{explain(s.job.error)}</span></p>}
  {s.features.map(f=><Path key={f.id} p={p} f={f} busy={busy} job={!!s.job?.running} run={run}/>)}
  <details open={!s.features.length}><summary>{t('New feature')}</summary><form onSubmit={e=>{e.preventDefault();void run({do:'start_feature',project_id:p.id,name,text,points:points.split('\n').map(l=>l.trim()).filter(Boolean),report},()=>{setName('');setText('');setPoints('')})}}>
   <Field label={t('Short name')}><input className="dz-input" name="feature-name" disabled={busy} required maxLength={120} value={name} onChange={e=>setName(e.target.value)}/></Field>
   <Field label={t('What must be possible afterwards?')}><textarea className="dz-input" name="feature-text" disabled={busy} required minLength={5} rows={3} value={text} onChange={e=>setText(e.target.value)}/></Field>
   <Field label={t('How will you see that it is right?')} hint={t('One point per line, up to eight. They are recorded before the work starts.')}><textarea className="dz-input" name="feature-points" disabled={busy} required rows={3} value={points} onChange={e=>setPoints(e.target.value)}/></Field>
   <Field label={t('Test report')} hint={t('Run your tests yourself, let them write a JUnit file, and name it here.')}><input className="dz-input" name="feature-report" disabled={busy} dir="ltr" required value={report} onChange={e=>setReport(e.target.value)}/></Field><SandboxReport project={p.id} value={report} use={path=>{if(!writer.busy)setReport(path)}}/>
   <Button kind="primary" type="submit" disabled={busy}>{t('Record and start')}</Button></form></details>
 </>;
}
