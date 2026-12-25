import React,{useState} from 'react';
import {SandboxReport} from './Sandbox';
import {explain,label,t,title} from './i18n';
import {work,type Tool} from './ProjectTools';
import {Button,Failed,Field,Icon,useAct,useApp,useLoad} from './ui';

type Unit={path:string;name:string;line:number;lines:number;decisions:number;tests:string[];rules?:string[];reachable:boolean};
type Draft={id:string;name:string;state:string;kind:'test'|'refactor'|'probe';about:{cases?:string[];probe?:string;proven?:boolean;weak?:string[]}|null;tests:{passed:number;failed:number;names:string[]}|null};
type Place={path:string;name:string;line:number};
type Twin={keep:Place;copy:Place;lines:number;problem:string|null;tests:string[]};
type State={functions:number;tested:number;limits:{lines:number;decisions:number};missing:Unit[];large:Unit[];mixed:{path:string;parts:string[][]}[];twins:Twin[];drafts:Draft[];job:{running?:number;what?:string;error?:string;done?:number}|null};

type Suite={kind:'unit'|'integration'|'browser';folder:string;command:string;saved?:string;count:number;files:string[];applies:string[]};
type Joint={path:string;name:string;line:number;with_path:string;with:string};
type Coverage={suites:Suite[];changed:string[];changes:number;since:'none'|'open'|'commit';joints:Joint[]};
function Suites({c}:{c:Coverage}){
 return <><h3>{t('Tests this project already has')}</h3>
  <p className="dz-muted">{c.since==='none'?t('Without Git DAKZO cannot tell what changed, so all of them apply.'):c.since==='open'?t('{n} files changed since the last commit.',{n:c.changes}):t('Nothing is open; the last commit changed {n} files.',{n:c.changes})}</p>
  {!c.suites.length&&<p className="dz-muted">{t('No tests were found.')}</p>}
  <div className="dz-list">{c.suites.map(s=><details className="dz-list-row dz-suite-row" key={s.folder+s.kind+(s.saved??'')}><summary><strong>{label(`suite_${s.kind}`)}{s.saved?<>: <bdi>{s.saved}</bdi></>:s.folder&&<> · <bdi dir="ltr">{s.folder}</bdi></>}</strong> <small>{s.saved?t('{n} cases',{n:s.count}):t('{n} files',{n:s.count})} · {c.since==='none'?t('applies'):s.applies.length?s.saved?t('applies'):t('{n} apply to the change',{n:s.applies.length}):t('not touched by the change')} · {s.command?<code dir="ltr">{s.command}</code>:s.saved?t('Run it under Browser tests'):t('no command of its own')}</small></summary>
   <ul>{(s.applies.length&&!s.saved?s.applies:s.files).map(f=><li key={f}><bdi dir="ltr">{f}</bdi></li>)}</ul></details>)}</div></>;
}
export function Structure({p}:Tool){
 const {version,status,toast}=useApp(),act=useAct(),state=useLoad(()=>work<State>({do:'structure',project_id:p.id}),[p.id,version]),s=state.data,suites=useLoad(()=>work<Coverage>({do:'coverage',project_id:p.id}),[p.id,version]),c=suites.data;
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
  <Field label={t('Test report')} hint={t('Run your tests yourself, let them write a JUnit file, and name it here.')}><input className="dz-input" name="structure-report" dir="ltr" value={report} onChange={e=>setReport(e.target.value)}/></Field><SandboxReport project={p.id} value={report} use={setReport}/>
  {suites.error&&<Failed text={suites.error} retry={suites.reload}/>}{c&&<Suites c={c}/>}
  {!!s.drafts.length&&<><h3>{t('Drafts')}</h3><div className="dz-list">{s.drafts.filter(d=>d.kind!=='probe').map(d=>{const probe=probing(d);return <div className="dz-list-row" key={d.id}><Icon name={d.kind==='test'?(d.about?.proven?'check':'alert'):d.state==='verified'?'check':'alert'}/><span><strong dir="auto">{title(d.name)}</strong>
    <small>{d.state==='open'?t('Waits for your approval above.'):d.state!=='verified'?t('Run the tests now, then read the report.'):d.kind==='refactor'?t('The same tests passed before and after.'):d.about?.proven?t('Proven: passes with the function, fails without it.'):d.about?.proven===false?t('Proves nothing yet. These still pass without the function: {names}',{names:(d.about.weak??[]).join(', ')}):probe?t('The function is switched off. Run the tests again now; reading the report switches it on again.'):t('Passed. Not yet shown that it fails without the function.')}</small>
    {!!d.tests?.failed&&<small>{t('Failed or missing: {names}',{names:d.tests.names.join(', ')})}</small>}</span>
    {d.state==='applied'&&<Button disabled={busy} onClick={()=>void run({do:'check_proposal',id:d.id,report})}>{t('Read the report')}</Button>}
    {d.kind==='test'&&d.state==='verified'&&!d.about?.proven&&(probe?<Button kind="primary" disabled={off} onClick={()=>void run({do:'prove_test',id:d.id,report})}>{t('Read the run without the function')}</Button>:<Button disabled={off} onClick={()=>void run({do:'switch_off',id:d.id},t('The change waits for your approval above.'))}>{t('Show that it fails without the function')}</Button>)}</div>})}</div></>}
  <h3>{t('Functions without a test')}</h3>{!s.missing.length&&<p className="dz-ok"><Icon name="check"/><span>{t('Every function is named in a test.')}</span></p>}
  <div className="dz-list">{s.missing.map(u=><div className="dz-list-row" key={u.path+u.name}><Icon name="file"/><span><strong dir="ltr">{u.name}</strong>{where(u)}{u.rules?.map(r=><small key={r}>{t('Protected rule:')} <bdi>{r}</bdi></small>)}{!u.reachable&&<small>{explain('TEST_NOT_REACHABLE')}</small>}</span><Button disabled={off||!u.reachable} title={u.reachable?undefined:explain('TEST_NOT_REACHABLE')} onClick={()=>void run({do:'draft_test',project_id:p.id,path:u.path,name:u.name})}>{t('Draft a test')}</Button></div>)}</div>
  {!!c?.joints.length&&<><h3>{t('Functions that work together without a test')}</h3><div className="dz-list">{c.joints.map(j=><div className="dz-list-row" key={j.path+j.name+j.with_path+j.with}><Icon name="file"/><span><strong dir="ltr">{j.name} → {j.with}</strong><small><bdi dir="ltr">{j.path}:{j.line} · {j.with_path}</bdi></small></span><Button disabled={off} onClick={()=>void run({do:'draft_test',project_id:p.id,path:j.path,name:j.name,other:[j.with_path,j.with]})}>{t('Draft an integration test')}</Button></div>)}</div></>}
  <h3>{t('Hard to change')}</h3>{!s.large.length&&<p className="dz-muted">{t('No function is over your limits.')}</p>}
  <div className="dz-list">{s.large.map(u=><div className="dz-list-row" key={u.path+u.name}><Icon name="alert"/><span><strong dir="ltr">{u.name}</strong>{where(u)}{!u.tests.length&&<small>{explain('REFACTOR_NEEDS_TEST')}</small>}</span><Button disabled={off||!u.tests.length} title={u.tests.length?undefined:explain('REFACTOR_NEEDS_TEST')} onClick={()=>void run({do:'refactor',project_id:p.id,path:u.path,name:u.name,report})}>{t('Draft a simpler version')}</Button></div>)}</div>
  {!!s.twins.length&&<><h3>{t('Functions that exist twice')}</h3><p className="dz-muted">{t('Word for word the same. DAKZO joins one pair at a time, after your approval. The same tests must pass before and after.')}</p>
   <div className="dz-list dz-twins">{s.twins.map(x=><div className="dz-list-row" key={x.copy.path+x.copy.name}><Icon name={x.problem?'alert':'file'}/><span><strong dir="ltr">{x.copy.name}</strong><small><bdi dir="ltr">{x.copy.path}:{x.copy.line}</bdi> · {t('{n} lines',{n:x.lines})}</small><small><bdi dir="ltr">{x.keep.name} · {x.keep.path}:{x.keep.line}</bdi> {t('stays')}</small>{x.problem&&<small>{explain(x.problem)}</small>}</span><Button disabled={off||!!x.problem} title={x.problem?explain(x.problem):undefined} onClick={()=>void run({do:'join_twins',project_id:p.id,path:x.copy.path,name:x.copy.name,report},t('The change waits for your approval above.'))}>{t('Join them')}</Button></div>)}</div></>}
  {!!s.mixed.length&&<details><summary>{t('Files with unrelated parts ({n})',{n:s.mixed.length})}</summary><ul>{s.mixed.map(m=><li key={m.path}><bdi dir="ltr">{m.path}</bdi>: <bdi dir="ltr">{m.parts.map(x=>x.join(', ')).join(' | ')}</bdi></li>)}</ul></details>}
  <details><summary>{t('Your limits')}</summary><div className="dz-row"><Field label={t('Lines of a function')}><input className="dz-input" type="number" name="most-lines" min={10} max={2000} value={limits.lines} onChange={e=>setEdit({...limits,lines:+e.target.value})}/></Field><Field label={t('Decisions in a function')}><input className="dz-input" type="number" name="most-decisions" min={3} max={200} value={limits.decisions} onChange={e=>setEdit({...limits,decisions:+e.target.value})}/></Field><Button disabled={busy||!edit} onClick={()=>void run({do:'save_structure',project_id:p.id,limits},t('Saved'))}>{t('Save')}</Button></div></details>
 </>;
}
