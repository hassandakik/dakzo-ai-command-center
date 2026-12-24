import React,{useLayoutEffect,useRef,useState} from 'react';
import {SandboxReport} from './Sandbox';
import {architectureNotes,architectureReviewSession,sameReviewSnapshot} from './architecture-review';
import type {Project} from './api';
import {drafts} from './Composer';
import {draftScope} from './composer-state';
import {date,explain,label,t} from './i18n';
import {ask} from './Services';
import {Button,Dialog,Failed,Field,Icon,Menu,Switch,useAct,useApp,useLoad} from './ui';
import './services.css';

type Requirement={id:string;text:string;rule:boolean;retired:boolean;result:'passed'|'failed'|'untested';refused:boolean;tests:{name:string;outcome:string}[]};
type Gate={id:'requirements'|'architecture'|'tests'|'security'|'rules';state:'ok'|'missing'|'stale'|'failed';unknown?:string[];open?:number};
type State={requirements:Requirement[];gates:Gate[];ready:boolean;seal:string;commit:string|null;problem:string|null;accepted:{commit:string;ms:number;current:boolean}|null;no_rules:boolean;review:{notes:Record<string,string>;sound:boolean}|null;report:{path:string;passed:number;failed:number;skipped:number;ms:number}|null};
const POINTS=['structure','data','failures','services'];

/** Why a gate is closed and what opens it. */
function reason(g:Gate,s:State):string{
 if(g.state==='ok')return '';
 if(g.state==='stale')return t('Belongs to an earlier commit or requirement. Do it again.');
 switch(g.id){
  case 'requirements':return g.unknown?.length?t('Tests name unknown requirements: {names}',{names:g.unknown.join(', ')}):g.state==='missing'?(s.requirements.some(r=>!r.retired)?t('Read a test report first.'):t('Write down at least one requirement.')):t('Every requirement needs a passing test with its number in the name.');
  case 'architecture':return g.state==='missing'?t('Not reviewed yet.'):t('The review found problems.');
  case 'tests':return g.state==='missing'?t('Read a test report first.'):t('Tests failed, or none passed.');
  case 'security':return g.state==='missing'?t('Not checked yet.'):t('The project check found important problems or could not finish. See above.');
  case 'rules':return g.state==='missing'?t('Mark the business rules, or state that there are none, and read a test report.'):t('Every business rule needs two passing tests: one for the allowed case and one named {text} for the forbidden case.',{text:'REQ-001-REFUSED'});
 }
}
export function Delivery({p}:{p:Project}){
 const {go,confirm,version,status}=useApp(),act=useAct(),[busy,setBusy]=useState(false),[edit,setEdit]=useState<Requirement|'new'|null>(null),[review,setReview]=useState<State|null>(null),[path,setPath]=useState<string|null>(null);
 const state=useLoad(()=>ask<State>({do:'delivery',project_id:p.id,work:{step:'look'}}),[p.id,version]),s=state.data;
 const step=async(work:Record<string,unknown>)=>{setBusy(true);const ok=await act(async()=>{await ask({do:'delivery',project_id:p.id,work});return true});setBusy(false);state.reload();return !!ok};
 if(!s)return <section><h2>{t('Acceptance')}</h2>{state.error?<Failed text={state.error} retry={state.reload}/>:<p className="dz-muted">{t('Loading…')}</p>}</section>;
 const live=s.requirements.filter(r=>!r.retired),old=s.requirements.filter(r=>r.retired),report=path??s.report?.path??'';
 const chat=(text:string)=>{const key=draftScope(null,p.id),before=drafts.get(key).text.trimEnd();drafts.write(key,before?`${before}\n\n${text}`:text);go({view:'chat',id:null,project:p.id})};
 const list=live.map(r=>`${r.id}${r.rule?` (${t('business rule')})`:''}: ${r.text}`).join('\n');
 return <section className="dz-delivery"><h2>{t('Acceptance')}</h2><p className="dz-muted">{t('For systems built with DAKZO. Each requirement keeps its number for good. Everything below belongs to one commit. Once there are requirements, only the commit you accepted can go to production.')}</p>
  {s.problem&&<p className="dz-warn"><Icon name="alert"/><span>{explain(s.problem)}</span></p>}
  <div className="dz-list dz-requirements">{live.map(r=><div className="dz-list-row" key={r.id}><Icon name={r.result==='passed'?'check':r.result==='failed'?'alert':'clock'}/><span><strong><bdi dir="ltr">{r.id}</bdi> <bdi>{r.text}</bdi></strong><small>{r.rule&&`${t('business rule')} · `}{r.tests.length?r.tests.map(x=>x.name).join(', '):t('No test names it yet')}</small></span><small>{label(`proof_${r.result}`)}</small><Menu label={t('Options')} items={[{label:t('Edit'),icon:'edit',run:()=>setEdit(r)},{label:t('Retire'),icon:'x',danger:true,run:()=>void confirm({title:t('Retire this requirement?'),body:t('Its number stays taken and is never used again.'),action:t('Retire')}).then(ok=>{if(ok)void step({step:'retire',id:r.id})})}]}/></div>)}</div>
  <div className="dz-row"><Button icon="plus" onClick={()=>setEdit('new')}>{t('Add a requirement')}</Button>{live.length>0&&<Button icon="spark" onClick={()=>chat(`${t('Build these requirements in this project. Write at least one automated test for each, with its number in the test name, for example REQ-001. For every business rule also test the forbidden case and name that test like REQ-001-REFUSED. Let the tests write a JUnit XML report.')}\n${list}`)}>{t('Build them in a chat')}</Button>}</div>
  {old.length>0&&<details className="dz-past"><summary>{t('Retired: {n}',{n:old.length})}</summary>{old.map(r=><p key={r.id} className="dz-muted"><bdi dir="ltr">{r.id}</bdi> <bdi>{r.text}</bdi></p>)}</details>}
  {live.length>0&&<>
   {!live.some(r=>r.rule)&&<Switch label={t('This system has no business rules')} hint={t('Rules decide what is allowed, for example who may see or change something.')} on={s.no_rules} change={on=>void step({step:'no_rules',on})}/>}
   <div className="dz-list dz-gates">{s.gates.map(g=><div className="dz-list-row" key={g.id} data-gate={g.id}><Icon name={g.state==='ok'?'check':g.state==='failed'?'alert':'clock'}/><span><strong>{label(`gate_${g.id}`)}</strong><small>{reason(g,s)}{g.id==='tests'&&s.report&&` ${t('{n} passed, {f} failed, {k} skipped, read {time}',{n:s.report.passed,f:s.report.failed,k:s.report.skipped,time:date(s.report.ms)})}`}</small></span><small>{label(`gate_${g.state}`)}</small>
     {g.id==='architecture'&&<Button disabled={busy||!!s.problem} onClick={()=>setReview(s)}>{t('Review')}</Button>}{g.id==='security'&&<Button disabled={busy||!!s.problem||!!status.blocked} onClick={()=>void step({step:'security'})}>{t('Check now')}</Button>}</div>)}</div>
   <div className="dz-row"><input className="dz-input" name="report" dir="ltr" aria-label={t('Test report (JUnit XML) in this project')} placeholder={t('Test report (JUnit XML) in this project')} value={report} onChange={e=>setPath(e.target.value)}/><Button disabled={busy||!!s.problem||!report.trim()} onClick={()=>void step({step:'report',path:report})}>{t('Read test report')}</Button><SandboxReport project={p.id} value={report} use={setPath}/></div>
   <p className="dz-muted">{t('DAKZO reads the report your test tool wrote and does not run the tests here. It must be newer than the code.')}</p>
   {s.accepted&&<p className={s.accepted.current?'dz-ok':'dz-warn'}><Icon name={s.accepted.current?'check':'alert'}/><span>{s.accepted.current?t('You accepted commit {id} on {time}.',{id:s.accepted.commit.slice(0,12),time:date(s.accepted.ms)}):t('Your acceptance of {id} no longer covers the current state.',{id:s.accepted.commit.slice(0,12)})}</span></p>}
   {!s.accepted?.current&&<Button kind="primary" disabled={busy||!s.ready||!!status.blocked} onClick={()=>void confirm({title:t('Accept this system?'),body:t('You confirm that you tried commit {id} and that it does what the {n} requirements say.',{id:(s.commit??'').slice(0,12),n:live.length}),action:t('Accept')}).then(ok=>{if(ok)void step({step:'accept',seal:s.seal})})}>{t('Accept')}</Button>}
  </>}
  {edit&&<Requirement r={edit==='new'?null:edit} close={()=>setEdit(null)} save={step}/>}
  {review&&<Review s={review} current={s} close={()=>setReview(null)} save={step} read={()=>ask<State>({do:'delivery',project_id:p.id,work:{step:'look'}})} refresh={state.reload} help={()=>chat(`${t('Review the architecture of this project. Do not change anything. Answer in four short parts: structure; data and who may see it; what happens on failures; outside services and packages. Name real problems with file and reason.')}\n${list}`)}/>}
 </section>;
}
type Save=(work:Record<string,unknown>)=>Promise<boolean>;
function Requirement({r,close,save}:{r:Requirement|null;close:()=>void;save:Save}){
 const [text,setText]=useState(r?.text??''),[rule,setRule]=useState(r?.rule??false);
 return <Dialog title={r?r.id:t('Add a requirement')} onClose={close}><Field label={t('What must be true')} hint={t('One sentence that a test can prove.')}><textarea className="dz-input" name="requirement" dir="auto" rows={3} value={text} onChange={e=>setText(e.target.value)}/></Field>
  <Switch label={t('This is a business rule')} hint={t('Rules decide what is allowed, for example who may see or change something.')} on={rule} change={setRule}/>
  <footer className="dz-actions"><Button onClick={close}>{t('Cancel')}</Button><Button kind="primary" disabled={text.trim().length<5} onClick={()=>void save({step:'require',id:r?.id??null,text,rule}).then(ok=>{if(ok)close()})}>{t('Save')}</Button></footer></Dialog>;
}
function Review({s,current,close,save,help,read,refresh}:{s:State;current:State;close:()=>void;save:Save;help:()=>void;read:()=>Promise<State>;refresh:()=>void}){
 const act=useAct(),[notes,setNotes]=useState<Record<string,string>>(()=>architectureNotes(s)),[busy,setBusy]=useState(false),sessionRef=useRef<ReturnType<typeof architectureReviewSession>|null>(null);
 useLayoutEffect(()=>{const session=architectureReviewSession(s);sessionRef.current=session;return()=>{session.close();sessionRef.current=null}},[s]);
 const stale=!sameReviewSnapshot(s,current),done=!stale&&POINTS.every(k=>(notes[k]??'').trim().length>=10);
 const finish=async(sound:boolean)=>{
  const session=sessionRef.current;if(!session||busy||!done)return;
  setBusy(true);
  const ok=await act(()=>session.submit(read,()=>save({step:'review',notes,sound})));
  if(sessionRef.current!==session)return;
  setBusy(false);if(ok)close();else refresh();
 };
 return <Dialog wide title={t('Architecture review')} onClose={close}><p className="dz-muted">{t('Your own conclusion about commit {id}. A chat can prepare it, but it does not count as a review by someone independent.',{id:(s.commit??'').slice(0,12)})}</p>{stale&&<Failed text={explain('DELIVERY_CHANGED')}/>}<Button icon="spark" disabled={stale||busy} onClick={help}>{t('Prepare it in a chat')}</Button>
  {POINTS.map(k=><Field key={k} label={label(`review_${k}`)}><textarea className="dz-input" name={k} dir="auto" rows={2} disabled={stale||busy} value={notes[k]??''} onChange={e=>setNotes({...notes,[k]:e.target.value})}/></Field>)}
  <footer className="dz-actions"><Button disabled={!done||busy} onClick={()=>void finish(false)}>{t('It has problems')}</Button><Button kind="primary" disabled={!done||busy} onClick={()=>void finish(true)}>{t('It is sound')}</Button></footer></Dialog>;
}
