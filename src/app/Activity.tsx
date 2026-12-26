import React,{useEffect,useState} from 'react';
import {Assumed,Question} from './Question';
import {call,type Activity,type Approval,type Json,type Run} from './api';
import {FINISHED,bytes,diffStat,duration,isActive} from './logic';
import {clock,explain,label,t,title} from './i18n';
import {Diff} from './Rich';
import {Button,CopyButton,Icon,useAct,useApp,type IconName} from './ui';
import {Research} from './Research';
import {doubted,passed} from './Reviewed';
import {missing} from './review-completeness';
import {VerdictBox} from './Criteria';
import {criterionVerdictState} from './criteria-save';
import {Settle,useSettlement} from './Settle';
import {CloudRun,Opinions} from './CloudAsk';

export function useNow(active:boolean){
 const [now,setNow]=useState(Date.now());
 useEffect(()=>{if(!active)return;setNow(Date.now());const timer=setInterval(()=>setNow(Date.now()),500);return()=>clearInterval(timer)},[active]);
 return now;
}
const ICONS:Record<string,IconName>={scope:'folder',assumption:'spark',retry:'retry',browser:'globe',site:'globe',hosting:'globe',mail:'edit',queue:'clock',research:'check',web:'globe',pause:'pause',project:'folder',understand:'spark',git:'git',generate:'spark',route:'brain',memory:'brain',search:'search',read:'file',files:'folder',edit:'edit',artifact:'file',approval:'shield',instruction:'edit',isolate:'terminal',context:'archive',tool:'gear'};
function Step({a,now,quiet}:{a:Activity;now:number;quiet?:boolean}){
 const [open,setOpen]=useState(false),act=useAct();
 const pull=a.kind==='git'&&a.status==='done'?/https:\/\/github\.com\/\S+\/pull\/new\/\S+/.exec(a.result)?.[0]:undefined;
 const more=!!(a.detail||a.result||a.error);
 const diff=/^(@@|diff --git)/m.test(a.result);
 return <li className={`dz-step is-${a.status}`}>
  <button type="button" disabled={!more} aria-expanded={more?open:undefined} onClick={()=>setOpen(!open)}>
   <Icon name={ICONS[a.kind]??'gear'} size={15}/>
   <span className="dz-step-title">{title(a.title)}</span>
   <span className="dz-step-state">{label(a.status)}</span>
   <time>{duration((a.ended_ms??now)-a.started_ms)}</time>
   {more&&<Icon name="chevron" size={14}/>}
  </button>
  {pull&&<div className="dz-row dz-step-link"><Button icon="branch" title={pull} onClick={()=>void act(()=>call('open_link',{url:pull}))}>{t('Open a pull request on GitHub')}</Button></div>}
  {a.kind==='generate'&&a.status==='running'&&now-a.started_ms>8000&&!quiet&&<p className="dz-muted dz-step-wait">{t('No word yet. The model is being loaded or is reading. Without a suitable graphics card this can take minutes, above all for the first answer. A smaller model is faster.')}</p>}
  {a.error&&!open&&<p className="dz-step-error">{explain(a.error)}</p>}
  {open&&<div className="dz-step-more">
   <dl><dt>{t('Tool')}</dt><dd>{a.tool}</dd><dt>{t('Started')}</dt><dd>{clock(a.started_ms,true)}</dd>{a.ended_ms&&<><dt>{t('Finished')}</dt><dd>{clock(a.ended_ms,true)}</dd></>}</dl>
   {a.detail&&<><h4>{t('Input')}</h4><pre dir="auto">{a.detail}</pre></>}
   {a.result&&<><h4>{t('Result')} <CopyButton text={a.result}/></h4>{diff?<Diff text={a.result}/>:<pre dir="auto">{a.result}</pre>}</>}
   {a.error&&<><h4>{t('Error')}</h4><pre dir="auto">{explain(a.error)}{explain(a.error)===a.error?'':`\n${a.error}`}</pre></>}
  </div>}
 </li>;
}
const text=(d:Json|null,key:string)=>typeof d?.[key]==='string'?d[key] as string:'';
type ReviewResult={level:'simple'|'significant'|'critical';checks:string[];reviews:{model:string;independent:boolean;part:boolean;ok:boolean|null;problems:string[];error:string|null}[];disagree?:boolean;missing?:number;off?:boolean;error?:string};
/** Advice for the owner. A review that did not happen is never shown as passed. */
function Review({r}:{r:ReviewResult}){
 const bad=r.checks.length>0||!!r.error||!passed(r.level,r)||r.reviews.some(x=>!x.ok),short=missing(r.level,r);
 return <div className={bad?'dz-review is-bad':'dz-review'}><h4>{t('Second look')}: {label(`risk_${r.level}`)}</h4><ul>
  {r.checks.map(c=><li key={c}>{explain(c)}</li>)}
  {!r.checks.length&&!r.reviews.length&&!r.error&&<li>{r.off&&r.level!=='simple'?t('Only automatic checks were made. Review by another model is turned off in Settings.'):r.level==='simple'?t('Small change: automatic checks found nothing.'):t('No second review was made.')}</li>}
  {r.error&&<li>{t('No second review was made.')} {explain(r.error)}</li>}
  {r.reviews.map((x,i)=><li key={i}><bdi>{x.model}</bdi>{!x.independent&&<> ({t('the same model in a fresh conversation, so not independent')})</>}: {x.ok===null?<>{t('No result.')} {explain(x.error??'')}</>:x.ok?t('No problems found'):t('Reported problems. Check each one, reviewers can be wrong:')}{x.part&&<> {t('Only the first part of the change was reviewed.')}</>}
   {x.problems.length>0&&<ul>{x.problems.map((p,n)=><li key={n} dir="auto">{p}</li>)}</ul>}</li>)}
  {!!short&&<li>{t('Independent reviews still missing: {n}. Install another model for that.',{n:short})}</li>}
  {r.disagree&&<li><strong>{t('The reviewers disagree. Decide after looking at the change yourself.')}</strong></li>}</ul></div>;
}
export function ApprovalCard({a,compact}:{a:Approval;compact?:boolean}){
 const act=useAct(),{reload,confirm}=useApp(),review=a.kind==='commit'?a.detail?.review as ReviewResult|undefined:undefined,settled=useSettlement(a.id,a.status==='pending'&&doubted(review)),open=a.kind!=='commit'||passed(review?.level??'critical',review,settled.data);
 const [note,setNote]=useState(''),[all,setAll]=useState(false),[busy,setBusy]=useState(false);
 const decide=async(approve:boolean)=>{const without=approve&&!open;if(without&&!await confirm({title:t('Approve without the required review?'),body:t('This change needs independent reviews that are missing or reported problems. Your decision is recorded.'),action:t('Approve without review')}))return;setBusy(true);await act(()=>call('decide',{approval_id:a.id,approve,note,allow_edits:approve&&all,without_review:without}));setBusy(false);void reload()};
 const files=Array.isArray(a.detail?.files)?a.detail.files as string[]:[],commits=text(a.detail,'commits'),rules=Array.isArray(a.detail?.rules)?a.detail.rules as {rule:string;tests:string[]}[]:[];
 const rows=[['Project','project'],['File','path'],['Address','address'],['Program','program'],['Window','window'],['Question','question'],['Suggested answer','choice'],['Reason','reason'],['Branch','branch'],['Git submodules','submodules'],['Remote','remote'],['Commit','head'],['Commit message','message'],['Goal','objective'],['Model','model'],['Limit','limit']].filter(([,k])=>text(a.detail,k)&&!(a.kind==='isolated'&&k==='path'));
 return <section className={`dz-approval is-${a.status}`} aria-label={t('Approval needed')}>
  <header><Icon name="shield"/><div><strong>{title(a.title)}</strong><p>{title(a.risk)}</p></div>{a.status!=='pending'&&<span className="dz-tag">{label(a.status)}</span>}</header>
  {!compact&&<><dl>{rows.map(([name,key])=><React.Fragment key={key}><dt>{t(name)}</dt><dd dir="auto">{text(a.detail,key)}</dd></React.Fragment>)}</dl>
  {a.kind==='commit'&&!!a.detail?.review&&<Review r={a.detail.review as ReviewResult}/>}
  {a.status==='pending'&&doubted(review)&&<Settle id={a.id} test state={settled}/>}
  {files.length>0&&<ul className={a.kind==='browser'||a.kind==='program'?'dz-files is-steps':'dz-files'}>{files.map(f=><li key={f} dir={a.kind==='criteria'||a.kind==='event'||a.kind==='site'||a.kind==='program'?'auto':'ltr'}>{f}</li>)}</ul>}
  {text(a.detail,'unsent')&&<p className="dz-warn"><Icon name="alert"/><span>{t('The versions named for these submodules are not uploaded yet, so others cannot load them: {names}',{names:text(a.detail,'unsent')})}</span></p>}
  {a.kind==='commit'&&commits&&<p className="dz-muted">{t('The project will also take in these earlier commits of the submodule:')}</p>}
  {commits&&<pre dir="ltr">{commits}</pre>}
  {rules.length>0&&<div className="dz-warn"><Icon name="shield"/><span><b>{t('Your rules for this file')}</b>{rules.map(r=><span className="dz-rule" key={r.rule} dir="auto">{r.rule}{r.tests.length>0&&<> · {t('Tests that guard it')}: <bdi dir="ltr">{r.tests.join(', ')}</bdi></>}</span>)}</span></div>}
  {text(a.detail,'rule_proof')&&<p className="dz-muted"><Icon name="shield"/><span>{t('Your rules protect this file. This change was tried on a copy: all tests passed, and another model found no broken rule. It can be wrong, so look at the change yourself.')}</span></p>}
  {text(a.detail,'diff')&&<details open={a.status==='pending'}><summary>{t('Review the exact change')}</summary><Diff text={text(a.detail,'diff')}/></details>}
  {a.status==='pending'&&!!text(a.detail,'diff')&&<Opinions id={a.id}/>}
  {a.kind==='isolated'&&<details><summary>{t('Checks and environment')}</summary><pre dir="ltr">{JSON.stringify({checks:a.detail?.checks,image:a.detail?.image},null,2)}</pre></details>}</>}
  {a.status==='pending'&&<footer>
   {a.kind==='edit'&&<label className="dz-inline"><input type="checkbox" checked={all} onChange={e=>setAll(e.target.checked)}/>{t('Allow all file edits in this task')}</label>}
   <input className="dz-input" value={note} onChange={e=>setNote(e.target.value)} placeholder={t('Reason or guidance (optional)')} aria-label={t('Reason or guidance (optional)')}/>
   <Button disabled={busy} onClick={()=>void decide(false)}>{t('Reject')}</Button><Button kind="primary" icon="check" disabled={busy} onClick={()=>void decide(true)}>{open?t('Approve'):t('Approve without review')}</Button>
  </footer>}
  {a.note&&a.status!=='pending'&&<p className="dz-muted">{title(a.note)}</p>}
 </section>;
}
export function RunControls({run}:{run:Pick<Run,'id'|'status'>}){
 const act=useAct();
 const [asked,setAsked]=useState('');
 useEffect(()=>setAsked(''),[run.status]);
 const control=(action:string)=>{setAsked(action);void act(async()=>{await call('control',{run_id:run.id,action});return true}).then(ok=>{if(!ok)setAsked('')})};
 return <div className="dz-row">
  {run.status==='paused'||run.status==='pausing'?<Button icon="play" disabled={asked==='resume'} onClick={()=>control('resume')}>{t('Resume')}</Button>:<Button icon="pause" disabled={asked==='pause'||run.status!=='running'} title={run.status==='running'?t('Pauses after the current step'):t('Only running work can be paused')} onClick={()=>control('pause')}>{t('Pause')}</Button>}
  <Button icon="stop" disabled={asked==='cancel'} onClick={()=>control('cancel')}>{asked==='cancel'?t('Cancelling…'):t('Cancel')}</Button>
 </div>;
}
/** The signal rail: only recorded operations, with their real outcome and time. */
export function Timeline({run,openFile,spoken}:{run:Run;openFile?:()=>void;spoken?:boolean}){
 const active=isActive(run.status),now=useNow(active);
 const [open,setOpen]=useState<boolean|null>(null);
 const act=useAct(),{toast}=useApp();
 const shown=open??active;
 const current=[...run.activities].reverse().find(a=>!a.ended_ms)??run.activities[run.activities.length-1];
 const failures=run.activities.filter(a=>a.status==='failed').length;
 const elapsed=run.started_ms?duration((run.ended_ms??now)-run.started_ms):'';
 const verdict=run.verdict?criterionVerdictState(run.verdict):null;
 const unproven=run.status==='completed'&&verdict!==null&&verdict!=='done',headline=active?current?title(current.title):label(run.status):unproven?label(`verdict_${verdict}`):label(run.status);
 const applied=run.edits.filter(e=>e.state==='applied'||e.state==='undone');
 if(run.cloud&&!run.approvals.length&&!run.edits.length)return <CloudRun run={run} active={active} cancel={<Button icon="stop" onClick={()=>void act(()=>call('control',{run_id:run.id,action:'cancel'}))}>{t('Cancel')}</Button>}/>;
 return <>{run.cloud&&<CloudRun run={run} active={false} cancel={null}/>}<section className={`dz-rail is-${run.status}${unproven?' is-unproven':''}`} aria-label={t('Activity')}>
  <button type="button" className="dz-rail-head" aria-expanded={shown} onClick={()=>setOpen(!shown)}>
   <i className="dz-pulse" aria-hidden="true"/><span className="dz-rail-title" aria-live={active?'polite':undefined}>{headline}</span>
   <span className="dz-muted">{t(run.activities.length===1?'{n} step':'{n} steps',{n:run.activities.length})}{failures>0&&<> · {t('{n} failed',{n:failures})}</>}{elapsed&&<> · {elapsed}</>}</span><Icon name="chevron" size={15}/>
  </button>
  {shown&&<>
   <ol>{run.activities.map(a=><Step key={a.id} a={a} now={now} quiet={spoken}/>)}</ol>
   <p className="dz-usage">{label(run.mode)}{run.model&&<> · <bdi>{run.model}</bdi></>} · {t('{a} in / {b} out tokens',{a:run.input_tokens.toLocaleString(),b:run.output_tokens.toLocaleString()})} · {run.cloud?t('The cost stands above'):t('No cost: runs on this computer')}</p>
  </>}
  {active&&<RunControls run={run}/>}
  {run.approvals.filter(a=>a.status==='pending').map(a=>a.kind==='question'?<Question key={a.id} a={a}/>:<ApprovalCard key={a.id} a={a}/>)}
  {applied.length>0&&<div className="dz-changes"><h4>{t('Changed files')}</h4>{!active&&applied.filter(e=>e.state==='applied').length>1&&<Button icon="retry" onClick={()=>void act(async()=>{const r=await call<{undone:number;left:number;error:string|null}>('undo_run',{run_id:run.id});toast(r.left?`${t('{n} undone, {m} left',{n:r.undone,m:r.left})}: ${explain(r.error!)}`:t('All changes of this task are undone'),r.left?'error':'success');openFile?.()})}>{t('Undo all changes of this task')}</Button>}{!active&&run.proof&&<p className={`dz-proof is-${run.proof}`}><Icon name={run.proof==='passed'?'check':'alert'} size={15}/>{label(`tested_${run.proof}`)}</p>}{applied.map(e=>{const s=diffStat(e.diff);return <details key={e.id}><summary><Icon name="file" size={15}/><bdi dir="ltr">{e.path}</bdi><span className="add">+{s.added}</span><span className="del">−{s.removed}</span>{e.state==='undone'&&<span className="dz-tag">{label('undone')}</span>}</summary><Diff text={e.diff}/>{e.state==='applied'&&FINISHED.has(run.status)&&<Button icon="retry" onClick={()=>void act(async()=>{await call('undo_edit',{edit_id:e.id});toast(t('Change undone'),'success');openFile?.()})}>{t('Undo this change')}</Button>}</details>})}</div>}
  {run.status==='completed'&&!applied.length&&run.activities.some(a=>a.status==='failed'&&(a.kind==='edit'||/^RULE_/.test(a.error??'')))&&<p className="dz-warn dz-unchanged"><Icon name="alert"/><span>{t('No project file was changed: the change that was tried did not succeed. This is true even if the answer says otherwise.')}</span></p>}
  {!active&&run.verdict&&<VerdictBox chat={run.conversation_id} v={run.verdict} busy={active}/>}
  <Assumed run={run}/>
  <Tried run={run}/>
  <Research run={run}/>
  {run.artifacts.length>0&&<div className="dz-changes"><h4>{t('Files created')}</h4>{run.artifacts.map(f=><ArtifactRow key={f.id} id={f.id} name={f.name} size={f.size} version={f.version}/>)}</div>}
 </section></>;
}
/** Every failed attempt with its reason, so a late answer is not a mystery. */
function Tried({run}:{run:Run}){
 const all=run.activities.filter(a=>a.kind==='retry');
 return all.length?<div className="dz-changes"><h4>{t('Attempts')}</h4><ol>{all.map(a=>{const [model,code]=a.detail.split('\n');return <li key={a.id}><bdi>{model}</bdi>: {explain(code??'')} <strong>{title(a.title)}.</strong></li>})}</ol></div>:null;
}
export function ArtifactRow({id,name,size,version}:{id:string;name:string;size:number;version:number}){
 const act=useAct(),{toast,go}=useApp();
 return <div className="dz-artifact"><Icon name="file"/><button type="button" className="dz-link" onClick={()=>go({view:'files',id})}><bdi>{name}</bdi></button><span className="dz-muted">v{version} · {bytes(size)}</span><Button kind="ghost" icon="download" label={t('Save to Downloads')} onClick={()=>void act(async()=>{const r=await call<{path:string}>('export_artifact',{id});toast(t('Saved to {path}',{path:r.path}),'success')})}/></div>;
}
