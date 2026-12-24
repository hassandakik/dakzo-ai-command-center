import React,{useState} from 'react';
import {call,type Artifact} from './api';
import {date,explain,t} from './i18n';
import {work,type Tool} from './ProjectTools';
import {suiteIssue,suiteRunState,type SuiteIssue} from './suite-validation';
import {Button,Dialog,Failed,Field,Icon,Menu,useAct,useApp,useLoad} from './ui';

type Role={name:string;steps:string};
type Case={name:string;role:string;path:string;steps:string};
type Suite={name:string;url:string;roles:Role[];cases:Case[]};
type Result={name:string;role:string;passed:boolean;text:string;screenshot:string|null};
type Saved={id:string;data:Suite;history:('passed'|'failed')[];last:{data:{browser:string;cases:Result[];failed:number};created_ms:number;definition_matches?:boolean}|null};
const EMPTY:Suite={name:'',url:'http://localhost:3000',roles:[],cases:[{name:'',role:'',path:'',steps:''}]};

const issueText=(issue:SuiteIssue)=>issue==='steps'?explain('SUITE_STEP_REJECTED'):issue==='bounds'?explain('SUITE_REJECTED'):issue==='address'?explain('BROWSER_ADDRESS_REJECTED'):t(issue==='names'?'Give each role and case a distinct name.':issue==='role'?'Choose a valid role for every case.':'Every case must check something with expect or absent.');

function Edit({first,save,close}:{first:Suite;save:(s:Suite)=>Promise<boolean>;close:()=>void}){
 const [s,setS]=useState(first),issue=suiteIssue(s);
 const put=<K extends 'roles'|'cases'>(key:K,at:number,change:Partial<Suite[K][number]>)=>setS({...s,[key]:s[key].map((x,i)=>i===at?{...x,...change}:x)});
 const drop=(key:'roles'|'cases',at:number)=>setS({...s,[key]:(s[key] as unknown[]).filter((_,i)=>i!==at)});
 const steps=(value:string,change:(v:string)=>void,name:string)=><Field label={t('Steps, one per line')}><textarea className="dz-input" name={name} rows={4} dir="ltr" value={value} onChange={e=>change(e.target.value)} placeholder={'fill Email = {{email}}\nclick Sign in\nexpect Welcome\nabsent Delete'}/></Field>;
 return <Dialog wide title={t('Browser tests')} onClose={close}><form className="dz-suite" onSubmit={e=>{e.preventDefault();if(suiteIssue(s))return;void save(s).then(ok=>{if(ok)close()})}}>
  <div className="dz-columns"><Field label={t('Name')}><input className="dz-input" name="name" required value={s.name} onChange={e=>setS({...s,name:e.target.value})}/></Field><Field label={t('Address on this computer')}><input className="dz-input" name="url" dir="ltr" required value={s.url} onChange={e=>setS({...s,url:e.target.value})}/></Field></div>
  <p className="dz-muted">{t('Steps begin with fill, click, expect or absent. Made-up values:')} <bdi dir="ltr">{'{{name}} {{email}} {{phone}} {{number}} {{date}} {{text}} {{password}} {{id}}'}</bdi></p>
  <h3>{t('Roles and how they sign in')}</h3>{s.roles.map((r,i)=><fieldset key={i}><Field label={t('Role')}><input className="dz-input" name={`role${i}`} required value={r.name} onChange={e=>put('roles',i,{name:e.target.value})}/></Field>{steps(r.steps,v=>put('roles',i,{steps:v}),`role_steps${i}`)}<Button kind="ghost" onClick={()=>drop('roles',i)}>{t('Remove')}</Button></fieldset>)}
  <Button icon="plus" onClick={()=>setS({...s,roles:[...s.roles,{name:'',steps:''}]})}>{t('Add a role')}</Button>
  <h3>{t('Cases')}</h3>{s.cases.map((c,i)=><fieldset key={i}><div className="dz-columns"><Field label={t('What is tested')}><input className="dz-input" name={`case${i}`} required value={c.name} onChange={e=>put('cases',i,{name:e.target.value})}/></Field><Field label={t('Role')}><select className="dz-input" name={`case_role${i}`} value={c.role} onChange={e=>put('cases',i,{role:e.target.value})}><option value="">{t('Without signing in')}</option>{c.role&&!s.roles.some(r=>r.name===c.role)&&<option value={c.role} disabled>{c.role} — {t('Choose a valid role for every case.')}</option>}{[...new Set(s.roles.map(r=>r.name).filter(Boolean))].map(name=><option key={name} value={name}>{name}</option>)}</select></Field><Field label={t('Page')}><input className="dz-input" name={`path${i}`} dir="ltr" placeholder="/" value={c.path} onChange={e=>put('cases',i,{path:e.target.value})}/></Field></div>{steps(c.steps,v=>put('cases',i,{steps:v}),`case_steps${i}`)}{s.cases.length>1&&<Button kind="ghost" onClick={()=>drop('cases',i)}>{t('Remove')}</Button>}</fieldset>)}
  <Button icon="plus" onClick={()=>setS({...s,cases:[...s.cases,{name:'',role:'',path:'',steps:''}]})}>{t('Add a case')}</Button>
  {issue&&<p role="status" className="dz-warn">{issueText(issue)}</p>}
  <footer className="dz-actions"><Button onClick={close}>{t('Cancel')}</Button><Button kind="primary" type="submit" disabled={!!issue}>{t('Save')}</Button></footer></form></Dialog>;
}
type Job={running?:number;what?:string;error?:string;result?:{suite:Suite;model:string}}|null;
export function BrowserTests({p}:Tool){
 const {confirm,version,status}=useApp(),act=useAct(),state=useLoad(()=>work<{suites:Saved[];browser:string|null;job:Job}>({do:'suites',project_id:p.id}),[p.id,version]),[draft,setDraft]=useState<{url:string;goal:string}|null>(null);
 const [edit,setEdit]=useState<{id:string|null;suite:Suite}|null>(null),[busy,setBusy]=useState(''),[shown,setShown]=useState<{r:Result;image:string|null}|null>(null),s=state.data;
 const run=async(x:Saved)=>{if(suiteIssue(x.data))return;setBusy(x.id);await act(()=>work({do:'run_suite',project_id:p.id,id:x.id}));setBusy('');state.reload()};
 const save=async(suite:Suite)=>!suiteIssue(suite)&&!!await act(async()=>{await work({do:'save_suite',project_id:p.id,id:edit?.id??null,suite});state.reload();return true});
 const open=(r:Result)=>void act(async()=>setShown({r,image:r.screenshot?(await call<Artifact>('artifact',{id:r.screenshot})).data_url??null:null}));
 return <><p className="dz-muted">{t('Tests an app that already runs on this computer in an empty browser, as each role and with made-up data. Other websites cannot be reached.')}</p>
  {state.error&&<Failed text={state.error} retry={state.reload}/>}{s&&!s.browser&&<p className="dz-warn"><Icon name="alert"/><span>{t('Edge or Chrome was not found, so tests cannot run.')}</span></p>}
  <div className="dz-row"><Button icon="plus" onClick={()=>setEdit({id:null,suite:EMPTY})}>{t('New browser tests')}</Button><Button icon="spark" disabled={!s?.browser||!!s.job?.running||!!status.blocked} onClick={()=>setDraft({url:s?.suites[0]?.data.url??'http://localhost:3000',goal:''})}>{t('Let the local model draft them')}</Button></div>
  {s?.job?.running&&<p role="status" className="dz-ok"><Icon name="retry"/><span>{t('Drafting: {what}. This can take minutes on a slow computer.',{what:s.job.what??''})}</span></p>}
  {s?.job?.error&&<p className="dz-warn"><Icon name="alert"/><span><bdi>{s.job.what}</bdi>: {explain(s.job.error)}</span></p>}
  {s?.job?.result&&!s.suites.some(x=>x.data.name===s.job!.result!.suite.name)&&<p className="dz-ok"><Icon name="check"/><span>{t('A draft with {n} cases is ready. It is not saved until you looked at it.',{n:s.job.result.suite.cases.length})}</span><Button onClick={()=>setEdit({id:null,suite:s.job!.result!.suite})}>{t('Look at the draft')}</Button></p>}
  {draft&&<Dialog title={t('Let the local model draft them')} onClose={()=>setDraft(null)}><form onSubmit={e=>{e.preventDefault();void act(async()=>{await work({do:'draft_suite',project_id:p.id,...draft});setDraft(null);state.reload()})}}><p className="dz-muted">{t('DAKZO opens this page once in an empty browser and shows its text, fields and buttons to the local model.')}</p>
   <Field label={t('Address on this computer')}><input className="dz-input" name="draft-url" dir="ltr" required value={draft.url} onChange={e=>setDraft({...draft,url:e.target.value})}/></Field><Field label={t('What is tested')}><input className="dz-input" name="draft-goal" required maxLength={200} value={draft.goal} onChange={e=>setDraft({...draft,goal:e.target.value})}/></Field>
   <footer className="dz-actions"><Button onClick={()=>setDraft(null)}>{t('Cancel')}</Button><Button kind="primary" type="submit">{t('Draft')}</Button></footer></form></Dialog>}
  {s?.suites.map(x=><div className="dz-target" key={x.id}><div className="dz-list-row"><Icon name={suiteIssue(x.data)||suiteRunState(x.last,x.data)==='failed'?'alert':suiteRunState(x.last,x.data)==='passed'?'check':'globe'}/><span><strong dir="auto">{x.data.name}</strong><small><bdi dir="ltr">{x.data.url}</bdi>{x.last&&<> · {date(x.last.created_ms)} · {x.last.data?.browser}</>}</small></span>
    <Button disabled={!!busy||!s.browser||!!suiteIssue(x.data)} onClick={()=>void run(x)}>{busy===x.id?t('Testing…'):t('Run tests')}</Button><Menu label={t('Options')} items={[{label:t('Edit'),run:()=>setEdit({id:x.id,suite:x.data})},{label:t('Delete'),danger:true,run:()=>void confirm({title:t('Delete these browser tests?'),body:x.data.name,action:t('Delete'),danger:true}).then(ok=>{if(ok)void act(async()=>{await work({do:'delete_suite',project_id:p.id,id:x.id});state.reload()})})}]}/></div>
   {suiteIssue(x.data)&&<p role="status" className="dz-warn">{issueText(suiteIssue(x.data)!)}</p>}
   {suiteRunState(x.last,x.data)==='historical'&&<p role="status" className="dz-warn">{t('Recorded results: the saved test definition was not verified.')}</p>}
   {Array.isArray(x.last?.data?.cases)&&x.last.data.cases.filter(r=>r&&typeof r.name==='string'&&typeof r.role==='string'&&typeof r.passed==='boolean'&&typeof r.text==='string'&&(r.screenshot===null||typeof r.screenshot==='string')).map((r,i)=><button type="button" className="dz-list-row" key={i} onClick={()=>open(r)}><Icon name={r.passed?'check':'alert'}/><span><strong dir="auto">{r.name}</strong><small>{r.role||t('Without signing in')}</small></span><small className={`dz-level is-${r.passed?'low':'high'}`}>{r.passed?t('Passed'):t('Failed')}</small></button>)}</div>)}
  {edit&&<Edit first={edit.suite} save={save} close={()=>setEdit(null)}/>}
  {shown&&<Dialog wide title={shown.r.name} onClose={()=>setShown(null)}>{shown.image&&<img className="dz-page-shot" src={shown.image} alt={t('The page at the end of this test')}/>}<pre className="dz-letter" dir="ltr">{/^[A-Z_]+$/.test(shown.r.text)?explain(shown.r.text):shown.r.text}</pre></Dialog>}
 </>;
}
