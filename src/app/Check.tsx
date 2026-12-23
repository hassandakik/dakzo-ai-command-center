import React,{useState} from 'react';
import {call,type Project} from './api';
import {date,explain,label,t} from './i18n';
import {drafts} from './Composer';
import {draftScope} from './composer-state';
import {Button,Failed,Field,Icon,Menu,Switch,useAct,useApp,useLoad} from './ui';

type Finding={key:string;kind:string;level:'high'|'medium'|'low';path:string;line:number|null;note:string;link:string|null;count?:number};
type State={every:number;online:boolean;max_lines:number;checked_ms:number|null;files:number;findings:Finding[];ignored:string[];error:string|null;online_error:string|null;next_ms:number|null;running:boolean};

/** What was found and what to do about it, in the interface language. */
function describe(f:Finding):[string,string]{
 const n=f.count??0;
 switch(f.kind){
  case 'secret':return [t('Possible password or key in a file'),t('Move it out of the code and replace it at the service, because older copies may keep it.')];
  case 'secret_file':return [t('A file for secrets is stored in Git'),t('Remove it from Git, ignore it, and replace the secrets inside.')];
  case 'merge_marker':return [t('Unfinished merge'),t('The file still contains conflict markers.')];
  case 'vulnerable':return [t('Package with known vulnerabilities'),f.note];
  case 'build_failed':return [t('Failed check on GitHub'),t('For commit {id}',{id:f.note})];
  case 'no_lockfile':return [t('Package versions are not fixed'),t('Without a lock file, every install can bring different versions.')];
  case 'large_file':return [t('Large file: {n} lines',{n}),t('Consider splitting it by responsibility.')];
  case 'complex_file':return [t('Many decisions in one file: {n}',{n}),t('Worth simplifying where it changes often.')];
  case 'duplicate_code':return [t('About {n} repeated lines',{n}),t('Also in {path}',{path:f.note})];
  case 'unused_code':return [t('Probably unused: {name}',{name:f.note}),t('Its name appears nowhere else in this project. Check before removing it.')];
  case 'unused_export':return [t('Probably unused: {name}',{name:f.note}),t('Nothing in this project uses it, but it is exported, so another project might.')];
  case 'install_scripts':return [t('Packages that run code when installed: {n}',{n}),f.note];
  case 'other_source':return [t('Packages from outside the public registry: {n}',{n}),f.note];
  default:return [t('Lock file could not be read'),''];
 }
}
export function ProjectCheck({p}:{p:Project}){
 const {go,confirm,version}=useApp(),act=useAct(),[busy,setBusy]=useState(false),[hidden,setHidden]=useState(false),[all,setAll]=useState(false);
 const state=useLoad(()=>call<State>('project_check',{id:p.id}),[p.id,version]),s=state.data;
 if(!s)return <section><h2>{t('Project check')}</h2>{state.error?<Failed text={state.error} retry={state.reload}/>:<p className="dz-muted">{t('Loading…')}</p>}</section>;
 const run=async()=>{setBusy(true);await act(async()=>{await call('run_check',{id:p.id})});setBusy(false);state.reload()};
 const save=(change:Partial<State>)=>act(async()=>{const n={...s,...change};await call('save_check',{id:p.id,every:n.every,online:n.online,max_lines:n.max_lines});state.reload()});
 const online=(on:boolean)=>{if(!on)void save({online:false});else void confirm({title:t('Check online?'),body:t('Names and versions of this project’s public packages are sent to osv.dev, and its GitHub address is looked up on GitHub. Code, file names and private packages are never sent.'),action:t('Allow for this project')}).then(ok=>{if(ok)void save({online:true})})};
 const ask=(f:Finding)=>{
  const [what,why]=describe(f),key=draftScope(null,p.id),old=drafts.get(key).text.trimEnd();
  const text=`${t('Look into this problem in the project and suggest a fix:')} ${what}${f.path&&` — ${f.path}${f.line?`:${f.line}`:''}`}${why&&`\n${why}`}`;
  drafts.write(key,old?`${old}\n\n${text}`:text);go({view:'chat',id:null,project:p.id});
 };
 const ignore=(f:Finding,on:boolean)=>void act(async()=>{await call('ignore_finding',{id:p.id,key:f.key,on});state.reload()});
 const open=s.findings.filter(f=>!s.ignored.includes(f.key)),put=s.findings.filter(f=>s.ignored.includes(f.key)),list=hidden?put:open,working=busy||s.running;
 return <section><h2>{t('Project check')}</h2><p className="dz-muted">{t('Looks for leaked secrets, unfinished merges, risky packages and code that is hard to maintain. It reads files only: no AI, and no project code is run.')}</p>
  <div className="dz-row"><Button icon="shield" disabled={working} onClick={()=>void run()}>{working?t('Checking…'):t('Check now')}</Button>{s.checked_ms&&<span className="dz-muted">{t('Checked {time}, {n} files',{time:date(s.checked_ms),n:s.files})}</span>}</div>
  {s.error&&<Failed text={explain(s.error)}/>}{s.online_error&&<p className="dz-warn"><Icon name="alert"/><span>{explain(s.online_error)}</span></p>}
  {s.checked_ms&&!open.length&&!hidden&&<p className="dz-ok"><Icon name="check"/>{t('No problems found. This does not prove there are none.')}</p>}
  <div className="dz-list dz-findings">{list.slice(0,all?500:10).map(f=>{const [what,why]=describe(f);return <div className="dz-list-row" key={f.key}><Icon name={f.level==='low'?'file':'alert'}/><span><strong>{what}</strong>{f.path&&<small><bdi dir="ltr">{f.path}{f.line?`:${f.line}`:''}</bdi></small>}{why&&<small dir="auto">{why}</small>}</span><small className={`dz-level is-${f.level}`}>{label(`level_${f.level}`)}</small><Menu label={t('Options')} items={[{label:t('Ask DAKZO about it'),icon:'spark',run:()=>ask(f)},...(f.link?[{label:t('Open details'),icon:'globe' as const,run:()=>void act(()=>call('open_link',{url:f.link}))}]:[]),{label:hidden?t('Show again'):t('Ignore'),icon:hidden?'history':'x',run:()=>ignore(f,!hidden)}]}/></div>})}</div>
  <div className="dz-row">{list.length>10&&<Button kind="ghost" onClick={()=>setAll(!all)}>{all?t('Show fewer'):t('Show all {n}',{n:list.length})}</Button>}{(put.length>0||hidden)&&<Button kind="ghost" onClick={()=>setHidden(!hidden)}>{hidden?t('Back to open problems'):t('Ignored: {n}',{n:put.length})}</Button>}</div>
  <div className="dz-columns"><Field label={t('Check automatically')} hint={s.next_ms&&s.every?t('Next: {time}',{time:date(s.next_ms)}):t('Tells you only about new important problems.')}><select className="dz-input" value={s.every} onChange={e=>void save({every:Number(e.target.value)})}><option value={0}>{t('Never')}</option><option value={60}>{t('Every hour')}</option><option value={1440}>{t('Once a day')}</option><option value={10080}>{t('Once a week')}</option></select></Field><Field label={t('Report files longer than')}><select className="dz-input" value={s.max_lines} onChange={e=>void save({max_lines:Number(e.target.value)})}>{[400,800,1500,3000].map(n=><option key={n} value={n}>{t('{n} lines',{n})}</option>)}</select></Field></div>
  <Switch label={t('Also check online')} hint={t('Known vulnerabilities from osv.dev, and failed builds of public GitHub projects. Free.')} on={s.online} change={online}/>
 </section>;
}
