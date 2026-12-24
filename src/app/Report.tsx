import React,{useState} from 'react';
import {ArtifactRow} from './Activity';
import {call} from './api';
import {date,explain,label,t,title} from './i18n';
import {work} from './ProjectTools';
import {Diff} from './Rich';
import {Button,Dialog,Failed,Field,Icon,useAct,useApp,useLoad} from './ui';

type Test={source:'report'|'browser'|'database';name?:string;path?:string;passed:number;failed:(string|null)[];ms:number};
type Finding={source:'check'|'review'|'owner'|'project';code?:string;by?:string;text?:string;note?:string};
export type TaskReport={id:string;title:string;project:string|null;asked:string[];status:string;error:string|null;started_ms:number;ended_ms:number|null;runs:number;changed:{path:string;diffs:string[]}[];undone:number;
 commits:{text:string;ms:number}[];branch:string|null;merge:{branch:string;request:{address:string;state:string;title:string}|null;create:string|null;asked:boolean}|null;tests:Test[];findings:Finding[];open:{code:string;text:string}[];files:{id:string;name:string;version:number;size:number}[];now:number};
const finding=(f:Finding)=>f.source==='check'?explain(f.code??''):f.source==='project'?`${f.text}: ${label(f.code??'')}${f.note?` (${f.note})`:''}`:f.source==='owner'?t('You decided: {text}',{text:f.text??''}):`${f.by}: ${f.text}`;
const left=(o:{code:string;text:string})=>label(`open_${o.code}`)+(o.text?`: ${o.code==='run'?(/^[A-Z_]+$/.test(o.text)?explain(o.text):label(o.text)):title(o.text)}`:'');
const tested=(x:Test)=>`${x.path??title(x.name??'')}: ${t('{a} passed, {b} failed',{a:x.passed,b:x.failed.length})} · ${label(`test_${x.source}`)} · ${date(x.ms)}`;
/** The same facts as the dialog, as a Markdown file. */
export function written(r:TaskReport){
 const list=(all:string[],none:string)=>all.length?all.map(x=>`- ${x.replace(/\s*\n\s*/g,' ')}`).join('\n'):none,fence=(x:string)=>{const f='`'.repeat(Math.max(3,...[...x.matchAll(/`+/g)].map(m=>m[0].length+1)));return `${f}diff\n${x.trimEnd()}\n${f}`};
 return `# ${r.title}\n\n${[r.project&&`${t('Project')}: ${r.project}`,`${t('Status')}: ${label(r.status)}`,`${date(r.started_ms)}${r.ended_ms?` – ${date(r.ended_ms)}`:''}`].filter(Boolean).join('  \n')}\n\n## ${t('Still open')}\n\n${list(r.open.map(left),t('Nothing recorded is open.'))}\n\n## ${t('What was asked')}\n\n${list(r.asked,'')}\n\n## ${t('Changed files')}\n\n${list(r.changed.map(c=>`\`${c.path}\``),t('No file was changed.'))}\n\n## ${t('Commits')}\n\n${list(r.commits.map(c=>c.text),t('Nothing was committed.'))}\n\n## ${t('Pull request')}\n\n${r.merge?.request?`[${r.merge.request.title}](${r.merge.request.address}) (${label(r.merge.request.state)})`:r.merge?.create?`${t('Not created yet')}: ${r.merge.create}`:t('Nothing was pushed to GitHub.')}\n\n## ${t('Tests')}\n\n${list(r.tests.flatMap(x=>[tested(x),...x.failed.map(f=>`${t('Failed')}: ${f}`)]),t('No test result is recorded.'))}\n\n## ${t('Reported problems')}\n\n${list(r.findings.map(finding),t('None recorded.'))}\n\n## ${t('Files created')}\n\n${list(r.files.map(f=>`${f.name} (v${f.version})`),t('None recorded.'))}\n\n## ${t('Exact changes')}\n\n${r.changed.map(c=>`### ${c.path}\n\n${c.diffs.map(fence).join('\n\n')}`).join('\n\n')}\n`;
}
export function Report({id,close}:{id:string;close:()=>void}){
 const {version,toast}=useApp(),act=useAct(),[online,setOnline]=useState(false),state=useLoad(()=>work<TaskReport>({do:'task_report',id,online}),[id,online,version]),[path,setPath]=useState('report.xml'),[busy,setBusy]=useState(false),r=state.data;
 const save=()=>void act(async()=>{if(!r)return;setBusy(true);try{const a=await work<{id:string}>({do:'save_report',id,name:`${t('Report')} ${r.title}`,text:written(r)}),to=await call<{path:string}>('export_artifact',{id:a.id});toast(t('Saved to {path}',{path:to.path}),'success');state.reload()}finally{setBusy(false)}});
 return <Dialog wide title={t('Report of this task')} onClose={close}>{!r?state.error?<Failed text={state.error} retry={state.reload}/>:<p className="dz-muted">{t('Loading…')}</p>:<div className="dz-report">
  <p className="dz-muted">{t('Read from the records and from Git. No model writes this.')}</p>
  <h3>{t('Still open')}</h3>{r.open.length?<ul>{r.open.map((o,i)=><li key={i} dir="auto">{left(o)}</li>)}</ul>:<p className="dz-ok"><Icon name="check"/><span>{t('Nothing recorded is open.')}</span></p>}
  <h3>{t('Changed files')}</h3>{r.changed.map(c=><details key={c.path}><summary><bdi dir="ltr">{c.path}</bdi></summary>{c.diffs.map((d,i)=><Diff key={i} text={d}/>)}</details>)}{!r.changed.length&&<p className="dz-muted">{t('No file was changed.')}</p>}
  <h3>{t('Commits')}</h3>{r.commits.length?<ul>{r.commits.map((c,i)=><li key={i} dir="auto">{c.text}</li>)}</ul>:<p className="dz-muted">{t('Nothing was committed.')}</p>}
  <h3>{t('Pull request')}</h3>{r.merge?.request?<p><button type="button" className="dz-link" onClick={()=>void act(()=>call('open_link',{url:r.merge!.request!.address}))}><bdi>{r.merge.request.title}</bdi></button> · {label(r.merge.request.state)}</p>:r.merge?.create?<p>{r.merge.asked?t('GitHub shows no pull request for {branch}.',{branch:r.merge.branch}):t('Not created yet')} <Button icon="globe" onClick={()=>void act(()=>call('open_link',{url:r.merge!.create!}))}>{t('Open a pull request on GitHub')}</Button>{!r.merge.asked&&<> <Button onClick={()=>setOnline(true)}>{t('Ask GitHub')}</Button></>}</p>:<p className="dz-muted">{t('Nothing was pushed to GitHub.')}</p>}
  <h3>{t('Tests')}</h3>{r.tests.length?<ul>{r.tests.map((x,i)=><li key={i} dir="auto">{tested(x)}{x.failed.length>0&&<ul>{x.failed.map((f,n)=><li key={n}>{f}</li>)}</ul>}</li>)}</ul>:<p className="dz-muted">{t('No test result is recorded.')}</p>}
  {r.project&&<form className="dz-row" onSubmit={e=>{e.preventDefault();void act(async()=>{await work({do:'task_tests',id,path});state.reload()})}}><Field label={t('JUnit file written after the last change')}><input className="dz-input" name="task-tests" dir="ltr" value={path} onChange={e=>setPath(e.target.value)}/></Field><Button type="submit" disabled={!path.trim()}>{t('Read test results')}</Button></form>}
  <h3>{t('Reported problems')}</h3>{r.findings.length?<ul>{r.findings.map((f,i)=><li key={i} dir="auto">{finding(f)}</li>)}</ul>:<p className="dz-muted">{t('None recorded.')}</p>}
  <h3>{t('Files created')}</h3>{r.files.map(f=><ArtifactRow key={f.id} {...f}/>)}{!r.files.length&&<p className="dz-muted">{t('None recorded.')}</p>}
  <footer className="dz-actions"><Button kind="primary" icon="download" disabled={busy} onClick={save}>{t('Save as a file')}</Button></footer></div>}</Dialog>;
}
