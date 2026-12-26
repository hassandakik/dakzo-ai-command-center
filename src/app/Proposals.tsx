import React,{useState} from 'react';
import {SandboxReport} from './Sandbox';
import {date,explain,label,t,title} from './i18n';
import {work,type Tool} from './ProjectTools';
import {Diff} from './Rich';
import {doubted,passed,Reviewed,type ReviewState} from './Reviewed';
import {useSettlement} from './Settle';
import {Button,Dialog,Failed,Field,Icon,useAct,useApp,useLoad} from './ui';

type Fact={fact:string;value:string;warn?:boolean};
type Proposal={id:string;name:string;state:'open'|'applying'|'applied'|'verified'|'rejected'|'undone'|'failed'|'expired';updated_ms:number;stale?:boolean;
 data:{kind:string;why:Fact[];level?:string;review?:ReviewState;changes:{path:string;before:string|null;after:string|null;diff:string}[];error?:string;tests?:{report:string;passed:number;failed:number;names:string[]}}};

const Facts=({all}:{all:Fact[]})=><dl className="dz-facts">{all.map((f,i)=><div key={i} className={f.warn?'dz-warned':undefined}><dt>{label(`fact_${f.fact}`)}</dt>{f.value&&<dd dir="auto">{f.fact==='tried_not'?explain(f.value):f.value}</dd>}</div>)}</dl>;
const Changes=({x}:{x:Proposal})=><>{x.data.changes.map(c=><details className="dz-change" key={c.path} open={x.data.changes.length<4&&c.diff.length<6000}><summary><strong dir="ltr">{c.path}</strong> <small>{c.after===null?t('is removed'):c.before===null?t('is new'):''}</small></summary><Diff text={c.diff}/></details>)}</>;

function Open({x,busy,run,again}:{x:Proposal;busy:boolean;again:()=>void;run:(request:Record<string,unknown>)=>Promise<boolean>}){
 const {status,confirm}=useApp(),settled=useSettlement(x.id,doubted(x.data.review)),ok=passed(x.data.level,x.data.review,settled.data);
 // Repairs come back from the same search that proposed them; anything else is asked for where it began.
 const renew=x.data.kind==='fix'||x.data.why.some(f=>f.fact==='update_repairs'||f.fact==='update_within');
 const approve=async()=>{if(ok||await confirm({title:t('Approve without the required review?'),body:t('This change needs independent reviews that are missing or reported problems. Your decision is recorded.'),action:t('Approve without review')}))await run({do:'decide_proposal',id:x.id,approve:true,without_review:!ok})};
 return <article className="dz-approval is-pending"><h3 dir="auto">{title(x.name)}</h3><Facts all={x.data.why}/><Reviewed id={x.id} level={x.data.level} review={x.data.review} busy={busy} settled={settled} start={()=>void run({do:'review_proposal',id:x.id})}/><Changes x={x}/>
  {x.stale&&<p className="dz-warn"><Icon name="alert"/><span>{t('Another change to the same files came first, so this one can no longer be made as shown.')}</span></p>}
  <div className="dz-actions"><Button disabled={busy} onClick={()=>void run({do:'decide_proposal',id:x.id,approve:false})}>{t('Reject')}</Button>{x.stale?renew&&<Button kind="primary" disabled={busy||!!status.blocked} onClick={again}>{t('Prepare it again')}</Button>:<Button kind="primary" disabled={busy||!!status.blocked} onClick={()=>void approve()}>{ok?t('Approve'):t('Approve without review')}</Button>}</div></article>;
}
/** Changes prepared by the project tools. Only the owner can let them happen. */
export function Proposals({p}:Tool){
 const {version,status,toast}=useApp(),act=useAct(),state=useLoad(()=>work<Proposal[]>({do:'proposals',project_id:p.id}),[p.id,version]);
 const [busy,setBusy]=useState(false),[check,setCheck]=useState<Proposal|null>(null),[path,setPath]=useState('report.xml');
 const run=async(request:Record<string,unknown>)=>{setBusy(true);const ok=await act(async()=>{await work(request);return true});setBusy(false);state.reload();return !!ok};
 const open=state.data?.filter(x=>x.state==='open')??[],past=state.data?.filter(x=>x.state!=='open')??[];
 if(state.error)return <Failed text={state.error} retry={state.reload}/>;
 return <div className="dz-proposals">{open.map(x=><Open key={x.id} x={x} busy={busy} run={run} again={()=>void run({do:'mend',project_id:p.id})}/>)}
  {past.length>0&&<details className="dz-past"><summary>{t('Earlier changes')} ({past.length})</summary>{past.map(x=><div className="dz-target" key={x.id}><div className="dz-list-row"><Icon name={x.state==='verified'?'check':x.state==='failed'||x.state==='applying'?'alert':'file'}/><span><strong dir="auto">{title(x.name)}</strong><small>{label(`proposal_${x.state}`)} · {date(x.updated_ms)}</small>{x.data.error&&<small>{explain(x.data.error)}</small>}
     {x.data.tests&&<small>{t('Tests afterwards: {passed} passed, {failed} failed',{passed:x.data.tests.passed,failed:x.data.tests.failed})}{x.data.tests.names.length>0&&<> · <bdi>{x.data.tests.names.join(', ')}</bdi></>}</small>}</span>
     {['applied','verified'].includes(x.state)&&<Button kind="ghost" disabled={busy} onClick={()=>setCheck(x)}>{t('Read test report')}</Button>}{['applied','verified','applying'].includes(x.state)&&<Button kind="ghost" disabled={busy||!!status.blocked} onClick={()=>void run({do:'undo_proposal',id:x.id})}>{t('Undo')}</Button>}</div></div>)}</details>}
  {check&&<Dialog title={t('Read test report')} onClose={()=>setCheck(null)}><form onSubmit={e=>{e.preventDefault();void act(async()=>{const r=await work<{passed:number;failed:number}>({do:'check_proposal',id:check.id,report:path});toast(t('Tests afterwards: {passed} passed, {failed} failed',{passed:r.passed,failed:r.failed}),r.failed?'error':'success');setCheck(null);state.reload()})}}>
   <p>{t('Run the tests of the project yourself, let them write a JUnit file, and name it here. It must be newer than the change.')}</p><Field label={t('File in this project')}><input className="dz-input" name="report" dir="ltr" required value={path} onChange={e=>setPath(e.target.value)}/></Field><SandboxReport project={p.id} value={path} use={setPath}/><footer className="dz-actions"><Button onClick={()=>setCheck(null)}>{t('Cancel')}</Button><Button kind="primary" type="submit">{t('Read test report')}</Button></footer></form></Dialog>}
 </div>;
}
