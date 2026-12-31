import React,{useLayoutEffect,useRef,useState} from 'react';
import {checkSettingsSession,readCheckSettings,checkShowsNoFindings,type CheckSettings} from './check-settings';
import {call,type Project} from './api';
import {date,explain,label,t} from './i18n';
import {drafts} from './Composer';
import {draftScope} from './composer-state';
import {work} from './ProjectTools';
import {Button,Failed,Field,Icon,Menu,Switch,useAct,useApp,useLoad} from './ui';

export type Finding={key:string;kind:string;level:'high'|'medium'|'low';path:string;line:number|null;note:string;link:string|null;count?:number;area?:string;direct?:boolean;certainty?:'confirmed'|'suspected';severity?:string;fixed?:string|null;used?:boolean;dev?:boolean;way?:string|null};
type State={every:number;online:boolean;max_lines:number;checked_ms:number|null;files:number;findings:Finding[];ignored:string[];error:string|null;online_error:string|null;next_ms:number|null;running:boolean};

/** What was found and what to do about it, in the interface language. */
export function describe(f:Finding):[string,string]{
 const n=f.count??0;
 switch(f.kind){
  case 'secret':return [t('Possible password or key in a file'),t('Move it out of the code and replace it at the service, because older copies may keep it.')];
  case 'secret_file':return [t('A file for secrets is stored in Git'),t('Remove it from Git, ignore it, and replace the secrets inside.')];
  case 'merge_marker':return [t('Unfinished merge'),t('The file still contains conflict markers.')];
  case 'vulnerable':return [t('Package with known vulnerabilities'),[f.note,f.severity&&label(`severity_${f.severity}`),f.fixed&&t('safe from version {version}',{version:f.fixed}),f.severity&&(f.used?t('your code uses it'):t('not used directly by your code')),f.dev&&t('for development'),f.direct===false&&t('came along with another package')].filter(Boolean).join(' · ')];
  case 'build_failed':return [t('Failed check on GitHub'),t('For commit {id}',{id:f.note})];
  case 'no_lockfile':return [t('Package versions are not fixed'),t('Without a lock file, every install can bring different versions.')];
  case 'large_file':return [t('Large file: {n} lines',{n}),t('Consider splitting it by responsibility.')];
  case 'complex_file':return [t('Many decisions in one file: {n}',{n}),t('Worth simplifying where it changes often.')];
  case 'duplicate_code':return [t('About {n} repeated lines',{n}),t('Also in {path}',{path:f.note})];
  case 'unused_code':return [t('Probably unused: {name}',{name:f.note}),t('Its name appears nowhere else in this project. Check before removing it.')];
  case 'unused_export':return [t('Probably unused: {name}',{name:f.note}),t('Nothing in this project uses it, but it is exported, so another project might.')];
  case 'standard':{const at=f.note.indexOf(': ');return [t('Breaks a coding standard'),`${label(`std_${f.note.slice(0,at)}`)}: ${f.note.slice(at+2)}`]}
  case 'install_scripts':return [t('Packages that run code when installed: {n}',{n}),f.note];
  case 'other_source':return [t('Packages from outside the public registry: {n}',{n}),f.note];
  default:if(f.kind.startsWith('audit_')||f.kind.startsWith('docs_'))return [label(f.kind),`${label(`${f.kind}_why`)}${f.note?` — ${f.note}`:''}`];return [t('Lock file could not be read'),''];
 }
}
function Mending({p}:{p:Project}){
 const {version,confirm,status}=useApp(),act=useAct(),state=useLoad(()=>work<{on:boolean;last:{fixed:string[];proposed:string[];failed:string[];ms:number}|null}>({do:'mending',project_id:p.id}),[p.id,version]),s=state.data;
 if(!s)return null;
 const set=async(on:boolean)=>{if(on&&!await confirm({title:t('Fix small problems by itself?'),body:t('Only broken links between documents and an outdated interface reference, and only in files you named under Standing permissions. Everything else is prepared and waits for you.'),action:t('Switch on')}))return;await act(async()=>{await work({do:'save_mending',project_id:p.id,on});state.reload()})};
 return <div><Switch label={t('Fix small problems after an automatic check')} hint={t('Within your standing permissions; larger repairs are only proposed.')} on={s.on} change={on=>void set(on)}/>
  <div className="dz-row"><Button disabled={!!status.blocked} onClick={()=>void act(async()=>{await work({do:'mend',project_id:p.id});state.reload()})}>{t('Look for fixes now')}</Button>{s.last&&<span className="dz-muted" role="status">{date(s.last.ms)} · {t('fixed: {a}, waiting for you: {b}, not possible: {c}',{a:s.last.fixed.length,b:s.last.proposed.length,c:s.last.failed.length})}</span>}</div></div>;
}
export function ProjectCheck({p}:{p:Project}){
 return <ScopedProjectCheck key={p.id} p={p}/>;
}
function ScopedProjectCheck({p}:{p:Project}){
 const {go,confirm,version}=useApp(),act=useAct(),[busy,setBusy]=useState(false),[hidden,setHidden]=useState(false),[all,setAll]=useState(false),[saving,setSaving]=useState(false);
 const sessionRef=useRef<ReturnType<typeof checkSettingsSession>|null>(null);
 useLayoutEffect(()=>{
  const session=checkSettingsSession(()=>call<State>('project_check',{id:p.id}),n=>call('save_check',{id:p.id,...n}),p.id);
  sessionRef.current=session;
  return()=>{session.close();sessionRef.current=null};
 },[p.id]);
 const state=useLoad(()=>readCheckSettings(p.id,()=>call<State>('project_check',{id:p.id})),[p.id,version]),s=state.data;
 if(!s)return <section><h2>{t('Project check')}</h2>{state.error?<Failed text={state.error} retry={state.reload}/>:<p className="dz-muted">{t('Loading…')}</p>}</section>;
 const run=async()=>{setBusy(true);await act(async()=>{await call('run_check',{id:p.id})});setBusy(false);state.reload()};
 const save=async(change:Partial<CheckSettings>,session=sessionRef.current)=>{
  if(!session||session.closed||session.busy)return;
  setSaving(true);
  try{await act(()=>session.change(change));if(!session.closed)state.reload()}
  finally{if(!session.closed)setSaving(false)}
 };
 const online=(on:boolean)=>{
  const session=sessionRef.current;if(!session||session.closed||session.busy)return;
  if(!on)void save({online:false},session);
  else void confirm({title:t('Check online?'),body:t('Names and versions of this project’s public packages are sent to osv.dev, and its GitHub address is looked up on GitHub. Code, file names and private packages are never sent.'),action:t('Allow for this project')}).then(ok=>{if(ok&&!session.closed)void save({online:true},session)})
 };
 const ask=(f:Finding)=>{
  const [what,why]=describe(f),key=draftScope(null,p.id),old=drafts.get(key).text.trimEnd();
  const text=`${t('Look into this problem in the project and suggest a fix:')} ${what}${f.path&&` — ${f.path}${f.line?`:${f.line}`:''}`}${why&&`\n${why}`}`;
  drafts.write(key,old?`${old}\n\n${text}`:text);go({view:'chat',id:null,project:p.id});
 };
 const ignore=(f:Finding,on:boolean)=>void act(async()=>{await call('ignore_finding',{id:p.id,key:f.key,on});state.reload()});
 const open=s.findings.filter(f=>!s.ignored.includes(f.key)),put=s.findings.filter(f=>s.ignored.includes(f.key)),list=hidden?put:open,working=busy||s.running;
 return <section><h2>{t('Project check')}</h2><p className="dz-muted">{t('Looks for leaked secrets, unsafe or slow code, doubtful business logic, circles between files, unfinished merges, risky packages and code that is hard to maintain. It reads files only: no AI, and no project code is run. “Confirmed” is proven by the text, “suspected” needs your look.')}</p>
  <div className="dz-row"><Button icon="shield" disabled={working} onClick={()=>void run()}>{working?t('Checking…'):t('Check now')}</Button>{s.checked_ms&&<span className="dz-muted">{t('Checked {time}, {n} files',{time:date(s.checked_ms),n:s.files})}</span>}</div>
  {state.error&&<Failed text={state.error} retry={state.reload}/>}
  {s.error&&<Failed text={explain(s.error)}/>}{s.online_error&&<p className="dz-warn"><Icon name="alert"/><span>{explain(s.online_error)}</span></p>}
  {checkShowsNoFindings(s,state,busy,hidden)&&<p className="dz-ok"><Icon name="check"/>{t('No problems found. This does not prove there are none.')}</p>}
  <div className="dz-list dz-findings">{list.slice(0,all?500:10).map(f=>{const [what,why]=describe(f);return <div className="dz-list-row" key={f.key}><Icon name={f.level==='low'?'file':'alert'}/><span><strong>{what}</strong>{f.path&&<small><bdi dir="ltr">{f.path}{f.line?`:${f.line}`:''}</bdi></small>}{f.way&&<small>{t('Comes from outside:')} <bdi dir="ltr">{f.way}</bdi></small>}{why&&<small dir="auto">{why}</small>}</span>{f.certainty&&<small className="dz-certainty">{f.certainty==='confirmed'?t('confirmed'):t('suspected')}</small>}<small className={`dz-level is-${f.level}`}>{label(`level_${f.level}`)}</small><Menu label={t('Options')} items={[{label:t('Ask DAKZO about it'),icon:'spark',run:()=>ask(f)},...(f.link?[{label:t('Open details'),icon:'globe' as const,run:()=>void act(()=>call('open_link',{url:f.link}))}]:[]),{label:hidden?t('Show again'):t('Ignore'),icon:hidden?'history':'x',run:()=>ignore(f,!hidden)}]}/></div>})}</div>
  <div className="dz-row">{list.length>10&&<Button kind="ghost" onClick={()=>setAll(!all)}>{all?t('Show fewer'):t('Show all {n}',{n:list.length})}</Button>}{(put.length>0||hidden)&&<Button kind="ghost" onClick={()=>setHidden(!hidden)}>{hidden?t('Back to open problems'):t('Ignored: {n}',{n:put.length})}</Button>}</div>
  <Mending p={p}/>
  <fieldset disabled={saving||state.loading} style={{border:0,padding:0,margin:0,minWidth:0}}>
  <div className="dz-columns"><Field label={t('Check automatically')} hint={s.next_ms&&s.every?t('Next: {time}',{time:date(s.next_ms)}):t('Tells you only about new important problems.')}><select className="dz-input" value={s.every} onChange={e=>void save({every:Number(e.target.value)})}><option value={0}>{t('Never')}</option><option value={60}>{t('Every hour')}</option><option value={1440}>{t('Once a day')}</option><option value={10080}>{t('Once a week')}</option></select></Field><Field label={t('Report files longer than')}><select className="dz-input" value={s.max_lines} onChange={e=>void save({max_lines:Number(e.target.value)})}>{[400,800,1500,3000].map(n=><option key={n} value={n}>{t('{n} lines',{n})}</option>)}</select></Field></div>
  <Switch label={t('Also check online')} hint={t('Known vulnerabilities from osv.dev, and failed builds of public GitHub projects. Free.')} on={s.online} change={online}/>
  </fieldset>
 </section>;
}
