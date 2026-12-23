import React,{useState} from 'react';
import {SandboxReport} from './Sandbox';
import {describe,type Finding as FromCheck} from './Check';
import {date,explain,label,t} from './i18n';
import {useChatIn,work,type Tool} from './ProjectTools';
import {Button,Dialog,Failed,Field,Icon,useAct,useApp,useLoad} from './ui';

type Data={number:string;severity:string;detail:string;steps:string;requirements:string[];key:string|null;report?:string;evidence:{ms:number;text:string;path?:string;by:string}[];dispute?:{reason:string;answer?:string};failed_first?:number|null;passed?:number|null;no_test?:string;recheck?:{by:string;ok:boolean;text:string}|null;history:{ms:number;what:string;note:string}[]};
type Finding={id:string;name:string;state:'open'|'disputed'|'repairing'|'repaired'|'closed'|'dismissed';conversation_id:string|null;data:Data;tests:string[]};
type State={findings:Finding[];from_check:FromCheck[];job:{running?:number;error?:string}|null};
const LEVELS=['critical','high','medium','low'];

/** One question with a written answer; the reason stays in the history. */
function Ask({title,hint,action,send,close}:{title:string;hint?:string;action:string;send:(text:string)=>Promise<boolean>;close:()=>void}){
 const [text,setText]=useState(''),[busy,setBusy]=useState(false);
 return <Dialog title={title} onClose={close}><form onSubmit={e=>{e.preventDefault();setBusy(true);void send(text).then(ok=>{setBusy(false);if(ok)close()})}}><Field label={t('Reason')} hint={hint}><textarea className="dz-input" name="reason" required rows={3} dir="auto" value={text} onChange={e=>setText(e.target.value)}/></Field><footer className="dz-actions"><Button onClick={close}>{t('Cancel')}</Button><Button kind="primary" type="submit" disabled={busy}>{action}</Button></footer></form></Dialog>;
}
function Case({p,f,busy,job,run}:Tool&{f:Finding;busy:boolean;job:boolean;run:(r:Record<string,unknown>)=>Promise<boolean>}){
 const chat=useChatIn(p),act=useAct(),[ask,setAsk]=useState<'dispute'|'stands'|'dismiss'|'no_test'|'evidence'|null>(null),[report,setReport]=useState(f.data.report??'report.xml'),[file,setFile]=useState(''),d=f.data;
 const first=t('First write a test whose name starts with {id} and that fails because of this problem. Change nothing else yet:',{id:d.number}),then=t('Now repair the problem of {id} so that its test passes. Do not change the test:',{id:d.number}),what=`\n${f.name}\n${d.detail}\n${d.steps}`.trimEnd();
 const repair=()=>void act(async()=>{const r=await work<{conversation_id:string}>({do:'repair_finding',id:f.id,report});chat(r.conversation_id,first+what)});
 return <article className="dz-target dz-finding" data-state={f.state}><h3><bdi>{d.number}</bdi> <span dir="auto">{f.name}</span></h3>
  <p><span className={`dz-tag is-${d.severity}`}>{label(`finding_${d.severity}`)}</span> <span className="dz-tag">{label(`case_${f.state}`)}</span>{d.requirements.map(r=><span className="dz-tag" key={r}>{r}</span>)}</p>
  {d.detail&&<p dir="auto">{d.detail}</p>}{d.steps&&<p dir="auto"><strong>{t('How to see it')}:</strong> {d.steps}</p>}
  {d.dispute&&<p dir="auto"><strong>{t('Disputed')}:</strong> {d.dispute.reason}{d.dispute.answer&&<> — <strong>{t('Answer')}:</strong> {d.dispute.answer}</>}</p>}
  {f.state==='repairing'&&<ul><li>{d.failed_first?t('A test showed the problem.'):f.tests.length?t('A test with this number exists. Run it and read the report; it should fail now.'):t('There is no test with this number yet.')}</li></ul>}
  {d.no_test&&<p dir="auto"><strong>{t('Repaired without a test')}:</strong> {d.no_test}</p>}
  {d.recheck&&<p className={d.recheck.ok?'dz-ok':'dz-warn'}><Icon name={d.recheck.ok?'check':'alert'}/><span>{d.recheck.by==='check'?t('Checked again by the project check'):t('Checked again by {model}',{model:d.recheck.by})}: {d.recheck.ok?t('repaired'):t('not repaired')}{d.recheck.text&&<> · <bdi>{d.recheck.text}</bdi></>}</span></p>}
  {!!d.evidence.length&&<details><summary>{t('Evidence ({n})',{n:d.evidence.length})}</summary><ul>{d.evidence.map((e,i)=><li key={i}><span dir="auto">{e.text}</span> {e.path&&<bdi dir="ltr">{e.path}</bdi>} · {date(e.ms)}</li>)}</ul></details>}
  <details><summary>{t('History')}</summary><ol>{d.history.map((h,i)=><li key={i}>{date(h.ms)} · {label(`did_${h.what}`)}{h.note&&<> · <bdi>{h.note}</bdi></>}</li>)}</ol></details>
  <div className="dz-actions">
   {f.state==='open'&&<><Button disabled={busy} onClick={()=>setAsk('dispute')}>{t('Dispute')}</Button><input className="dz-input" name="finding-report" dir="ltr" aria-label={t('Test report')} value={report} onChange={e=>setReport(e.target.value)}/><SandboxReport project={p.id} value={report} use={setReport}/><Button kind="primary" disabled={busy||!report} onClick={repair}>{t('Repair in a chat')}</Button></>}
   {f.state==='disputed'&&<><Button disabled={busy} onClick={()=>setAsk('dismiss')}>{t('It is no problem')}</Button><Button kind="primary" disabled={busy} onClick={()=>setAsk('stands')}>{t('It stays a problem')}</Button></>}
   {f.state==='repairing'&&<><Button disabled={busy} onClick={()=>setAsk('no_test')}>{t('No test is possible')}</Button><Button disabled={busy} onClick={()=>void run({do:'finding_tests',id:f.id})}>{t('Read the report')}</Button>{f.conversation_id&&<Button kind="primary" onClick={()=>chat(f.conversation_id!,(d.failed_first?then:first)+what)}>{t('Continue in the chat')}</Button>}</>}
   {f.state==='repaired'&&<Button kind="primary" disabled={busy||job} onClick={()=>void run({do:'recheck_finding',id:f.id})}>{d.key?t('Check the project again'):t('Let another model check it')}</Button>}
   {!['closed','dismissed'].includes(f.state)&&<Button kind="ghost" disabled={busy} onClick={()=>setAsk('evidence')}>{t('Add evidence')}</Button>}</div>
  {ask==='evidence'?<Dialog title={t('Add evidence')} onClose={()=>setAsk(null)}><EvidenceForm file={file} setFile={setFile} close={()=>setAsk(null)} send={text=>run({do:'add_evidence',id:f.id,text,path:file})}/></Dialog>
   :ask&&<Ask title={ask==='dispute'?t('Why is this no problem?'):ask==='no_test'?t('Why can no test show it?'):t('Answer the dispute')} hint={t('This stays readable in the history.')} action={t('Save')} close={()=>setAsk(null)} send={text=>run(ask==='dispute'?{do:'dispute',id:f.id,reason:text}:ask==='no_test'?{do:'repaired_without_test',id:f.id,reason:text}:{do:'answer_dispute',id:f.id,stands:ask==='stands',answer:text})}/>}
 </article>;
}
function EvidenceForm({file,setFile,send,close}:{file:string;setFile:(v:string)=>void;send:(text:string)=>Promise<boolean>;close:()=>void}){
 const [text,setText]=useState('');
 return <form onSubmit={e=>{e.preventDefault();void send(text).then(ok=>{if(ok){setFile('');close()}})}}><Field label={t('What does it show?')}><textarea className="dz-input" name="evidence" rows={3} dir="auto" required={!file} value={text} onChange={e=>setText(e.target.value)}/></Field><Field label={t('File in this project (optional)')}><input className="dz-input" name="evidence-file" dir="ltr" value={file} onChange={e=>setFile(e.target.value)}/></Field><footer className="dz-actions"><Button onClick={close}>{t('Cancel')}</Button><Button kind="primary" type="submit">{t('Save')}</Button></footer></form>;
}
export function Findings({p}:Tool){
 const {version}=useApp(),act=useAct(),state=useLoad(()=>work<State>({do:'findings',project_id:p.id}),[p.id,version]),s=state.data;
 const [busy,setBusy]=useState(false),[name,setName]=useState(''),[detail,setDetail]=useState(''),[steps,setSteps]=useState(''),[level,setLevel]=useState('medium'),[needs,setNeeds]=useState('');
 if(!s)return state.error?<Failed text={state.error} retry={state.reload}/>:<p className="dz-muted">{t('Loading…')}</p>;
 const run=async(r:Record<string,unknown>)=>{setBusy(true);const ok=await act(async()=>{await work(r);return true});setBusy(false);state.reload();return !!ok};
 const live=s.findings.filter(f=>!['closed','dismissed'].includes(f.state)),past=s.findings.filter(f=>['closed','dismissed'].includes(f.state)),row=(f:Finding)=><Case key={f.id+f.state} p={p} f={f} busy={busy} job={!!s.job?.running} run={run}/>;
 return <><p className="dz-muted">{t('Every problem keeps its number, evidence, disputes and repair. It closes only after a test failed before and passed after the repair, and someone other than the repairing model checked it.')}</p>
  {s.job?.running&&<p role="status" className="dz-ok"><Icon name="retry"/><span>{t('Checking the repair again…')}</span></p>}{s.job?.error&&<p className="dz-warn"><Icon name="alert"/><span>{explain(s.job.error)}</span></p>}
  {!live.length&&<p className="dz-ok"><Icon name="check"/><span>{t('No open finding.')}</span></p>}{live.map(row)}
  {!!s.from_check.length&&<details><summary>{t('From the project check ({n})',{n:s.from_check.length})}</summary><div className="dz-list">{s.from_check.map(f=><div className="dz-list-row" key={f.key}><Icon name="alert"/><span><strong>{describe(f)[0]}</strong><small><bdi dir="ltr">{f.path}{f.line?`:${f.line}`:''}</bdi></small></span><Button disabled={busy} onClick={()=>void run({do:'save_finding',project_id:p.id,name:`${describe(f)[0]}: ${f.path}`.slice(0,300),severity:f.severity==='critical'?'critical':f.level,detail:f.note,steps:'',requirements:[],key:f.key})}>{t('Track it')}</Button></div>)}</div></details>}
  <details><summary>{t('Note a problem')}</summary><form onSubmit={e=>{e.preventDefault();void run({do:'save_finding',project_id:p.id,name,severity:level,detail,steps,requirements:needs.split(/[\s,]+/).filter(Boolean),key:null}).then(ok=>{if(ok){setName('');setDetail('');setSteps('');setNeeds('')}})}}>
   <Field label={t('What is wrong?')}><input className="dz-input" name="finding-name" required maxLength={150} dir="auto" value={name} onChange={e=>setName(e.target.value)}/></Field>
   <Field label={t('Severity')}><select className="dz-input" name="finding-level" value={level} onChange={e=>setLevel(e.target.value)}>{LEVELS.map(l=><option key={l} value={l}>{label(`finding_${l}`)}</option>)}</select></Field>
   <Field label={t('Details')}><textarea className="dz-input" name="finding-detail" rows={2} dir="auto" value={detail} onChange={e=>setDetail(e.target.value)}/></Field><Field label={t('How to see it')}><textarea className="dz-input" name="finding-steps" rows={2} dir="auto" value={steps} onChange={e=>setSteps(e.target.value)}/></Field>
   <Field label={t('Affected requirements (optional)')} hint={t('Numbers such as REQ-001, from Requirements and acceptance.')}><input className="dz-input" name="finding-needs" dir="ltr" value={needs} onChange={e=>setNeeds(e.target.value)}/></Field><Button kind="primary" type="submit" disabled={busy}>{t('Save')}</Button></form></details>
  {!!past.length&&<details><summary>{t('Closed ({n})',{n:past.length})}</summary>{past.map(row)}</details>}
 </>;
}
