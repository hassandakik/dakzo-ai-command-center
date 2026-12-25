import React,{useState} from 'react';
import {SandboxReport} from './Sandbox';
import {date,explain,label,t} from './i18n';
import {useChat,work,type Tool} from './ProjectTools';
import {Button,Failed,Field,Icon,Switch,useAct,useApp,useLoad} from './ui';

type File={path:string;state:'solvable'|'choose'|'whole'|'doubt'|'removed'|'kept';note:string;lost_ours?:string[];lost_theirs?:string[];doubled?:string[]};
type State={git:boolean;branch:string;branches:string[];merging:{files:File[];seal:string;other:string}|null;last:{commit:string;files:number;doubts:boolean;tests:{passed:number}|null;ms:number}|null};

export function Merge({p}:Tool){
 const {version,status,confirm,toast}=useApp(),act=useAct(),chat=useChat(p),state=useLoad(()=>work<State>({do:'merge',project_id:p.id}),[p.id,version]),s=state.data;
 const [busy,setBusy]=useState(false),[branch,setBranch]=useState(''),[doubts,setDoubts]=useState(false),[report,setReport]=useState('');
 if(!s)return state.error?<Failed text={state.error} retry={state.reload}/>:<p className="dz-muted">{t('Loading…')}</p>;
 if(!s.git)return <p className="dz-muted">{t('This folder is not a Git repository')}</p>;
 const run=async(request:Record<string,unknown>,done?:string)=>{setBusy(true);const ok=await act(async()=>{await work({project_id:p.id,...request});return true});setBusy(false);state.reload();if(ok&&done)toast(done,'success')};
 const m=s.merging,has=(x:File['state'])=>!!m?.files.some(f=>f.state===x),open=has('solvable')||has('choose');
 return <><p className="dz-muted">{t('Brings another branch into the current one. Where both changes can stay, DAKZO prepares that; everything else is yours to decide. Nothing is committed before you finish the merge.')}</p>
  {!m&&<><div className="dz-row"><select className="dz-input dz-grow" name="branch" aria-label={t('Branch to bring in')} value={branch} onChange={e=>setBranch(e.target.value)}><option value="">{t('Branch to bring in')}</option>{s.branches.map(b=><option key={b}>{b}</option>)}</select><Button disabled={busy||!branch||!!status.blocked} onClick={()=>void run({do:'start_merge',branch})}>{t('Start merging into {name}',{name:s.branch||t('Detached')})}</Button></div>
   {!s.branches.length&&<p className="dz-muted">{t('There is no other branch.')}</p>}
   {s.last&&<p className="dz-ok"><Icon name="check"/><span>{t('Last merge: commit {id}, {n} files changed on both sides',{id:s.last.commit.slice(0,10),n:s.last.files})} · {s.last.tests?t('{n} tests passed',{n:s.last.tests.passed}):t('without a test report')} · {date(s.last.ms)}</span></p>}</>}
  {m&&<><h4>{t('Merging {id} into {name}',{id:m.other,name:s.branch})}</h4>
   <div className="dz-list dz-merge">{m.files.map(f=><div className="dz-list-row" key={f.path}><Icon name={['whole','removed','kept'].includes(f.state)?'check':'alert'}/><span><strong dir="ltr">{f.path}</strong><small>{label(`merge_${f.state}`)}</small>
     {f.note&&(/^[A-Z_]+$/.test(f.note)?<small>{explain(f.note)}</small>:<pre className="dz-letter" dir="ltr">{f.note}</pre>)}
     {!!f.lost_ours?.length&&<small>{t('Gone from this branch:')} <bdi dir="ltr">{f.lost_ours.join(' ⏎ ')}</bdi></small>}{!!f.lost_theirs?.length&&<small>{t('Gone from the other branch:')} <bdi dir="ltr">{f.lost_theirs.join(' ⏎ ')}</bdi></small>}{!!f.doubled?.length&&<small>{t('Defined twice:')} <bdi dir="ltr">{f.doubled.join(', ')}</bdi></small>}</span></div>)}</div>
   {!m.files.length&&<p className="dz-muted">{t('No file was changed on both sides.')}</p>}
   <div className="dz-row">{has('solvable')&&<Button disabled={busy} onClick={()=>void run({do:'solve_merge'},t('The change waits for your approval above.'))}>{t('Keep both changes')}</Button>}
    {has('choose')&&<Button disabled={busy} onClick={()=>chat(`${t('Explain what each side wanted in these merge conflicts and what speaks for either. Do not change anything:')}\n${m.files.filter(f=>f.state==='choose').map(f=>`- ${f.path}`).join('\n')}`)}>{t('Explain with a chat')}</Button>}
    <Button kind="ghost" disabled={busy} onClick={state.reload}>{t('Look again')}</Button><Button kind="ghost" disabled={busy} onClick={()=>void confirm({title:t('Give up this merge?'),body:t('The files return to how they were before the merge. Solutions made since then are lost.'),action:t('Give up'),danger:true}).then(ok=>{if(ok)void run({do:'abandon_merge'})})}>{t('Give up')}</Button></div>
   {has('choose')&&<p className="dz-muted">{t('Decide these files in your editor by removing the markers, then look again.')}</p>}
   {!open&&<>{has('doubt')&&<Switch label={t('I have seen what is gone and accept it')} on={doubts} change={setDoubts}/>}
    <Field label={t('Test report (optional)')} hint={t('Run your tests now and name the JUnit file. Failed tests keep the merge open.')}><input className="dz-input" name="report" dir="ltr" value={report} onChange={e=>setReport(e.target.value)}/></Field><SandboxReport project={p.id} value={report} use={setReport}/>
    <Button kind="primary" disabled={busy||!!status.blocked||has('doubt')&&!doubts} onClick={()=>void run({do:'finish_merge',seal:m.seal,accept_doubts:doubts,report},t('Merged'))}>{t('Finish the merge')}</Button></>}</>}
 </>;
}
