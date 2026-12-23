import React,{useState} from 'react';
import {explain,label,t,title} from './i18n';
import {work,type Tool} from './ProjectTools';
import {Button,Failed,Field,Icon,useAct,useApp,useLoad} from './ui';

type Unit={path:string;name:string;line:number;lines:number;decisions:number;tests:string[];reachable:boolean};
type Draft={id:string;name:string;state:string;kind:'test'|'refactor'|'probe';about:{cases?:string[];probe?:string;proven?:boolean;weak?:string[]}|null;tests:{passed:number;failed:number;names:string[]}|null};
type State={functions:number;tested:number;limits:{lines:number;decisions:number};missing:Unit[];large:Unit[];mixed:{path:string;parts:string[][]}[];drafts:Draft[];job:{running?:number;what?:string;error?:string;done?:number}|null};

export function Structure({p}:Tool){
 const {version,status,toast}=useApp(),act=useAct(),state=useLoad(()=>work<State>({do:'structure',project_id:p.id}),[p.id,version]),s=state.data;
 const [busy,setBusy]=useState(false),[report,setReport]=useState('report.xml'),[edit,setEdit]=useState<State['limits']|null>(null);
 if(!s)return state.error?<Failed text={state.error} retry={state.reload}/>:<p className="dz-muted">{t('Loading…')}</p>;
 const run=async(request:Record<string,unknown>,done?:string)=>{setBusy(true);const ok=await act(async()=>{await work(request);return true});setBusy(false);state.reload();if(ok&&done)toast(done,'success')};
 const off=busy||!!s.job?.running||!!status.blocked,limits=edit??s.limits;
 const where=(u:Unit)=><small><bdi dir="ltr">{u.path}:{u.line}</bdi> · {t('{n} lines',{n:u.lines})} · {t('{n} decisions',{n:u.decisions})}</small>;
 const probing=(d:Draft)=>s.drafts.find(x=>x.id===d.about?.probe&&x.state==='applied');
 return <><p className="dz-muted">{t('Finds functions no test names and functions that are hard to change. A local model drafts the test or the simpler version. You approve it, and your test report decides whether it counts.')}</p>
  <p>{t('{n} of {m} functions are named in a test.',{n:s.tested,m:s.functions})}</p>
  {s.job?.running&&<p role="status" className="dz-ok"><Icon name="retry"/><span>{t('Drafting: {what}. This can take minutes on a slow computer.',{what:s.job.what??''})}</span></p>}
  {s.job?.error&&<p className="dz-warn"><Icon name="alert"/><span><bdi>{s.job.what}</bdi>: {explain(s.job.error)}</span></p>}
  <Field label={t('Test report')} hint={t('Run your tests yourself, let them write a JUnit file, and name it here.')}><input className="dz-input" name="structure-report" dir="ltr" value={report} onChange={e=>setReport(e.target.value)}/></Field>
  {!!s.drafts.length&&<><h3>{t('Drafts')}</h3><div className="dz-list">{s.drafts.filter(d=>d.kind!=='probe').map(d=>{const probe=probing(d);return <div className="dz-list-row" key={d.id}><Icon name={d.kind==='test'?(d.about?.proven?'check':'alert'):d.state==='verified'?'check':'alert'}/><span><strong dir="auto">{title(d.name)}</strong>
    <small>{d.state==='open'?t('Waits for your approval above.'):d.state!=='verified'?t('Run the tests now, then read the report.'):d.kind==='refactor'?t('The same tests passed before and after.'):d.about?.proven?t('Proven: passes with the function, fails without it.'):d.about?.proven===false?t('Proves nothing yet. These still pass without the function: {names}',{names:(d.about.weak??[]).join(', ')}):probe?t('The function is switched off. Run the tests again now; reading the report switches it on again.'):t('Passed. Not yet shown that it fails without the function.')}</small>
    {!!d.tests?.failed&&<small>{t('Failed or missing: {names}',{names:d.tests.names.join(', ')})}</small>}</span>
    {d.state==='applied'&&<Button disabled={busy} onClick={()=>void run({do:'check_proposal',id:d.id,report})}>{t('Read the report')}</Button>}
    {d.kind==='test'&&d.state==='verified'&&!d.about?.proven&&(probe?<Button kind="primary" disabled={off} onClick={()=>void run({do:'prove_test',id:d.id,report})}>{t('Read the run without the function')}</Button>:<Button disabled={off} onClick={()=>void run({do:'switch_off',id:d.id},t('The change waits for your approval above.'))}>{t('Show that it fails without the function')}</Button>)}</div>})}</div></>}
  <h3>{t('Functions without a test')}</h3>{!s.missing.length&&<p className="dz-ok"><Icon name="check"/><span>{t('Every function is named in a test.')}</span></p>}
  <div className="dz-list">{s.missing.map(u=><div className="dz-list-row" key={u.path+u.name}><Icon name="file"/><span><strong dir="ltr">{u.name}</strong>{where(u)}{!u.reachable&&<small>{explain('TEST_NOT_REACHABLE')}</small>}</span><Button disabled={off||!u.reachable} title={u.reachable?undefined:explain('TEST_NOT_REACHABLE')} onClick={()=>void run({do:'draft_test',project_id:p.id,path:u.path,name:u.name})}>{t('Draft a test')}</Button></div>)}</div>
  <h3>{t('Hard to change')}</h3>{!s.large.length&&<p className="dz-muted">{t('No function is over your limits.')}</p>}
  <div className="dz-list">{s.large.map(u=><div className="dz-list-row" key={u.path+u.name}><Icon name="alert"/><span><strong dir="ltr">{u.name}</strong>{where(u)}{!u.tests.length&&<small>{explain('REFACTOR_NEEDS_TEST')}</small>}</span><Button disabled={off||!u.tests.length} title={u.tests.length?undefined:explain('REFACTOR_NEEDS_TEST')} onClick={()=>void run({do:'refactor',project_id:p.id,path:u.path,name:u.name,report})}>{t('Draft a simpler version')}</Button></div>)}</div>
  {!!s.mixed.length&&<details><summary>{t('Files with unrelated parts ({n})',{n:s.mixed.length})}</summary><ul>{s.mixed.map(m=><li key={m.path}><bdi dir="ltr">{m.path}</bdi>: <bdi dir="ltr">{m.parts.map(x=>x.join(', ')).join(' | ')}</bdi></li>)}</ul></details>}
  <details><summary>{t('Your limits')}</summary><div className="dz-row"><Field label={t('Lines of a function')}><input className="dz-input" type="number" name="most-lines" min={10} max={2000} value={limits.lines} onChange={e=>setEdit({...limits,lines:+e.target.value})}/></Field><Field label={t('Decisions in a function')}><input className="dz-input" type="number" name="most-decisions" min={3} max={200} value={limits.decisions} onChange={e=>setEdit({...limits,decisions:+e.target.value})}/></Field><Button disabled={busy||!edit} onClick={()=>void run({do:'save_structure',project_id:p.id,limits},t('Saved'))}>{t('Save')}</Button></div></details>
 </>;
}
