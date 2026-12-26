import React,{useState} from 'react';
import {call} from './api';
import {date,explain,label,t} from './i18n';
import {Github,useGithub} from './Signins';
import {Remarks} from './Remarks';
import {work,type Tool} from './ProjectTools';
import {Button,CopyButton,Failed,Field,Icon,useAct,useApp,useLoad} from './ui';

type Facts={branch:string;head:string;base:string;commits:{sha:string;text:string}[];files:{path:string;added:number|null;removed:number|null}[];level:string;alarms:string[];reviews:{commit:string;by:string[]}[];unseen:string[];
 tests:{path:string;passed:number;count:number;failed:string[];fits:boolean}|null;open:{number:string;severity:string;name:string}[];seal:string;dirty:number;pushed:boolean;github:string|null};
type State={error:string|null;base:string;report:string;facts:Facts|null;approved:{valid:boolean;title:string;text:string;with_gaps:boolean;ms:number}|null};

/** What nobody has shown yet; it is written into the text, not hidden. */
const gaps=(f:Facts)=>[...(!f.tests?[t('No test report was read.')]:!f.tests.fits?[t('Files changed after the test report was written.')]:[]),...f.unseen.map(c=>t('No independent review: {what}',{what:c})),...f.open.map(o=>`${o.number} (${label(`finding_${o.severity}`)}): ${o.name}`)];
export function pullText(f:Facts){
 const list=(all:string[],none:string)=>all.length?all.map(l=>`- ${l}`).join('\n'):`- ${none}`,code=(p:string)=>'`'+p.replaceAll('`','')+'`';
 return [`## ${t('Changes')}`,list(f.commits.map(c=>`${c.text} (${c.sha.slice(0,10)})`),''),'',list(f.files.slice(0,60).map(x=>`${code(x.path)} +${x.added??'?'} −${x.removed??'?'}`),''),f.files.length>60?`- ${t('and {n} more files',{n:f.files.length-60})}`:'',
  '',`## ${t('Risk')}`,`- ${label(`pull_${f.level}`)}`,'',`## ${t('Tests')}`,f.tests?list([t('{n} passed, {m} failed',{n:f.tests.passed,m:f.tests.count}),...f.tests.failed],''):`- ${t('No test report was read.')}`,
  '',`## ${t('Reviews')}`,list(f.reviews.map(r=>t('{commit}: local model {by}, no person',{commit:r.commit,by:r.by.join(', ')})),t('None is recorded.')),'',`## ${t('Still open')}`,list(gaps(f),t('Nothing is recorded as open.'))].filter((l,i,a)=>l||a[i-1]).join('\n');
}
export function Pull({p}:Tool){
 const {version,status,confirm,toast}=useApp(),act=useAct(),[query,setQuery]=useState<{base:string;report:string}|null>(null),state=useLoad(()=>work<State>({do:'pull',project_id:p.id,base:query?.base??null,report:query?.report??null}),[p.id,version,query]),s=state.data;
 const [base,setBase]=useState<string|null>(null),[report,setReport]=useState<string|null>(null),[own,setOwn]=useState<{seal:string;title?:string;text?:string}|null>(null),[busy,setBusy]=useState(false),hub=useGithub(),[made,setMade]=useState<{number:number;url:string;draft:boolean}|null>(null);
 if(!s)return state.error?<Failed text={state.error} retry={state.reload}/>:<p className="dz-muted">{t('Loading…')}</p>;
 const f=s.facts,mine=own?.seal===f?.seal?own:null,title=mine?.title??f?.commits.at(-1)?.text??'',text=mine?.text??(f?pullText(f):''),open=f?gaps(f):[];
 const approve=async()=>{if(!f)return;const anyway=open.length>0;if(anyway&&!await confirm({title:t('Approve with open points?'),body:<ul>{open.slice(0,12).map(g=><li key={g}>{g}</li>)}</ul>,action:t('Approve anyway')}))return;
  setBusy(true);await act(()=>work({do:'approve_pull',project_id:p.id,base:s.base,report:s.report,seal:f.seal,title,text,anyway}));setBusy(false);setQuery(null);state.reload()};
 const go=()=>void act(async()=>{const r=await work<{url:string;with_text:boolean}>({do:'open_pull',project_id:p.id});await call('open_link',{url:r.url})});
 const create=async()=>{if(!await confirm({title:t('Create this pull request on GitHub?'),body:t('Everyone who can see the repository will read this.'),action:t('Create on GitHub')}))return;setBusy(true);await act(async()=>{const m=await work<{number:number;url:string;draft:boolean}>({do:'create_pull',project_id:p.id});setMade(m);toast(t('Pull request #{n} was created.',{n:m.number}),'success')});setBusy(false)};
 return <><p className="dz-muted">{t('Writes the pull request from what is recorded: changes, risk, tests, reviews and open points. You approve one exact state. You merge on GitHub; DAKZO never does.')}</p>
  {hub.data&&<Github user={hub.data.user} done={hub.reload}/>}
  <form className="dz-row" onSubmit={e=>{e.preventDefault();setQuery({base:base??s.base,report:report??s.report})}}><Field label={t('Goes into the branch')}><input className="dz-input" name="pull-base" dir="ltr" placeholder={f?.base??'main'} value={base??s.base} onChange={e=>setBase(e.target.value)}/></Field><Field label={t('Test report')}><input className="dz-input" name="pull-report" dir="ltr" placeholder="report.xml" value={report??s.report} onChange={e=>setReport(e.target.value)}/></Field><Button type="submit">{t('Read again')}</Button></form>
  {s.error&&<p className="dz-warn"><Icon name="alert"/><span>{explain(s.error)}</span></p>}
  {f&&<><p><bdi dir="ltr">{f.branch}</bdi> → <bdi dir="ltr">{f.base}</bdi> · {t('{n} commits, {m} files',{n:f.commits.length,m:f.files.length})} · {label(`pull_${f.level}`)}</p>
   {!!f.dirty&&<p className="dz-warn"><Icon name="alert"/><span>{explain('PULL_UNCOMMITTED')}</span></p>}{f.alarms.map(a=><p className="dz-warn" key={a}><Icon name="alert"/><span>{explain(a)}</span></p>)}
   {s.approved&&<p className={s.approved.valid?'dz-ok':'dz-warn'} data-approved={String(s.approved.valid)}><Icon name={s.approved.valid?'check':'alert'}/><span>{s.approved.valid?`${t('You approved exactly this state.')}${s.approved.with_gaps?` ${t('With open points.')}`:''}`:t('Your approval from {time} no longer counts: the change, its tests or its open points are different now.',{time:date(s.approved.ms)})}</span></p>}
   {s.approved?.valid?<><h3>{s.approved.title}</h3><pre className="dz-letter" dir="auto">{s.approved.text}</pre></>:<><Field label={t('Title')}><input className="dz-input" name="pull-title" dir="auto" maxLength={200} value={title} onChange={e=>setOwn({...mine,seal:f.seal,title:e.target.value})}/></Field>
   <Field label={t('Text')} hint={t('Everyone who can see the repository will read this.')}><textarea className="dz-input" name="pull-text" rows={16} dir="auto" value={text} onChange={e=>setOwn({...mine,seal:f.seal,text:e.target.value})}/></Field></>}
   <div className="dz-actions"><CopyButton text={s.approved?.valid?s.approved.text:text} label={t('Copy the text')}/>{s.approved?.valid&&hub.data?.user&&<Button kind="primary" disabled={busy||!!status.blocked||!f.pushed||!f.github} title={!f.github?explain('PULL_NOT_GITHUB'):!f.pushed?explain('PULL_NOT_PUSHED'):undefined} onClick={()=>void create()}>{t('Create on GitHub')}</Button>}{s.approved?.valid?<Button kind={hub.data?.user?'plain':'primary'} disabled={busy||!f.pushed||!f.github} title={!f.github?explain('PULL_NOT_GITHUB'):!f.pushed?explain('PULL_NOT_PUSHED'):undefined} onClick={go}>{t('Open on GitHub with this text')}</Button>:<Button kind="primary" disabled={busy||!!status.blocked||!!f.dirty||!!f.alarms.length||!!f.tests?.count} onClick={()=>void approve()}>{t('Approve this state')}</Button>}</div>
   {made&&<p className="dz-ok"><Icon name="check"/><span>{made.draft?t('Pull request #{n} was created as a draft.',{n:made.number}):t('Pull request #{n} was created.',{n:made.number})} <button type="button" className="dz-link" onClick={()=>void act(()=>call('open_link',{url:made.url}))}>{t('Open on GitHub')}</button></span></p>}
   {s.approved?.valid&&<p className="dz-muted">{!f.github?explain('PULL_NOT_GITHUB'):!f.pushed?explain('PULL_NOT_PUSHED'):t('Long texts do not fit into the address. Then copy the text and paste it on GitHub.')}</p>}</>}
  <Remarks p={p} user={hub.data?.user??null}/>
 </>;
}
