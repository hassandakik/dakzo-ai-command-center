import React,{useState} from 'react';
import type {Project} from './api';
import {date,explain,label,t} from './i18n';
import {useChat,work,type Tool} from './ProjectTools';
import {Adapters} from './Adapters';
import {Button,Dialog,Failed,Field,Icon,useAct,useLoad} from './ui';

type Rule={id:string;path:string;line:number;how:'written'|'checked';text:string};
type Call={name:string;path:string;line:number};
type Table={name:string;path:string;line:number;used:string[];columns:{name:string;type:string;key:boolean;required:boolean;to:string|null}[]};
type State={tables?:Table[];calls?:(Call&{count:number;by:Call[]})[];revision:string|null;cut:boolean;lines:number;made_ms:number;outdated:boolean;frameworks:string[];entries:string[];rules:Rule[];confirmed:Rule[];
 stacks:{name:string;folder:string;build:string;test:string;run:string}[];parts:{name:string;files:number;lines:number}[];uses:{from:string;to:string;count:number}[];
 packages:{file:string;count:number;direct:string[]}[];tests:{count:number;files:string[]};risks:{kind:string;level:string;path:string;line:number|null;note:string}[]};

/** Folders of a project, and an arrow from each to the ones it uses. */
function Map({parts,uses}:{parts:State['parts'];uses:State['uses']}){
 return <div className="dz-list">{parts.map(p=>{const to=uses.filter(u=>u.from===p.name);return <div className="dz-list-row" key={p.name}><Icon name="folder"/><span><strong dir="ltr">{p.name}</strong><small>{t('{n} files, {lines} lines',{n:p.files,lines:p.lines})}{to.length>0&&<> · {t('uses')} <bdi dir="ltr">{to.map(u=>u.to).join(', ')}</bdi></>}</small></span></div>})}</div>;
}
export function Profile({p}:Tool){
 const act=useAct(),chat=useChat(p),[busy,setBusy]=useState(false),state=useLoad(()=>work<State|null>({do:'profile',project_id:p.id}),[p.id]),s=state.data;
 const make=async()=>{setBusy(true);await act(()=>work({do:'make_profile',project_id:p.id}));setBusy(false);state.reload()};
 const judge=(id:string,real:boolean|null)=>void act(async()=>{await work({do:'judge_rule',project_id:p.id,id,real});state.reload()});
 const list=(all:string[])=>all.length?<bdi dir="ltr">{all.join(', ')}</bdi>:t('None detected');
 return <><p className="dz-muted">{t('Made by reading the files: nothing is run and no AI is used. Chats in this project know it.')}</p>
  {state.error&&<Failed text={state.error} retry={state.reload}/>}
  <div className="dz-row"><Button icon="search" disabled={busy} onClick={()=>void make()}>{busy?t('Reading the project…'):s?t('Make it again'):t('Make a project profile')}</Button>{s&&<span className="dz-muted">{date(s.made_ms)}{s.revision&&<> · <bdi dir="ltr">{s.revision.slice(0,10)}</bdi></>}</span>}</div>
  {s?.outdated&&<p className="dz-warn"><Icon name="alert"/><span>{t('The project has new commits since this profile was made.')}</span></p>}
  <Adapters changed={()=>{if(s)void make()}}/>
  {s?.cut&&<p className="dz-warn"><Icon name="alert"/><span>{t('The project is very large. Only a part of it was read.')}</span></p>}
  {s&&<><h3>{t('Technologies')}</h3><div className="dz-list">{s.stacks.map((x,i)=><div className="dz-list-row" key={i}><Icon name="file"/><span><strong>{x.name}</strong><small dir="ltr">{[x.folder||'.',x.build,x.test,x.run].filter(Boolean).join(' · ')}</small></span></div>)}</div><p>{t('Frameworks')}: {list(s.frameworks)}</p>
   <h4>{t('Parts and how they use each other')}</h4><Map parts={s.parts} uses={s.uses}/><p>{t('Starts in')}: {list(s.entries)}</p>
   {!!s.tables?.length&&<><h4>{t('Database tables')}</h4>{s.tables.map(x=><details className="dz-schema" key={x.name}><summary><bdi dir="ltr">{x.name}</bdi> ({x.columns.length})</summary><p className="dz-muted"><bdi dir="ltr">{x.path}:{x.line}</bdi>{x.used.length>0&&<> · {t('used in')} <bdi dir="ltr">{x.used.join(', ')}</bdi></>}</p><ul>{x.columns.map(c=><li key={c.name}><bdi dir="ltr">{c.name} {c.type}</bdi>{c.key&&<> · {t('key')}</>}{c.required&&!c.key&&<> · {t('required')}</>}{c.to&&<> → <bdi dir="ltr">{c.to}</bdi></>}</li>)}</ul></details>)}</>}
   {!!s.calls?.length&&<details className="dz-calls"><summary>{t('Functions others build on ({n})',{n:s.calls.length})}</summary><ul>{s.calls.slice(0,30).map(c=><li key={c.path+c.name}><bdi dir="ltr">{c.name} · {c.path}:{c.line}</bdi> — {t('called by {n}',{n:c.count})}: <bdi dir="ltr">{c.by.map(b=>b.name).join(', ')}</bdi></li>)}</ul></details>}
   <h4>{t('Packages')}</h4>{s.packages.length?s.packages.map(x=><details key={x.file}><summary><bdi dir="ltr">{x.file}</bdi> ({x.count})</summary><p dir="ltr">{x.direct.join(', ')}</p></details>):<p className="dz-muted">{t('None detected')}</p>}
   <h4>{t('Tests')}</h4><p>{s.tests.count?<>{t('Files with tests: {n}',{n:s.tests.count})}<br/><bdi dir="ltr">{s.tests.files.slice(0,8).join(', ')}</bdi></>:t('None detected')}</p>
   <h4>{t('Risks')}</h4><div className="dz-list">{s.risks.map((r,i)=><div className="dz-list-row" key={i}><Icon name={r.level==='low'?'file':'alert'}/><span><strong>{label(`risk_${r.kind}`)}</strong>{r.path&&<small dir="ltr">{r.path}{r.line?`:${r.line}`:''}</small>}</span><small className={`dz-level is-${r.level}`}>{label(`level_${r.level}`)}</small></div>)}</div>
   {s.confirmed.length>0&&<><h4>{t('Business rules you confirmed')}</h4><div className="dz-list">{s.confirmed.map(r=><div className="dz-list-row" key={r.id}><Icon name="check"/><span><strong dir="auto">{r.text}</strong><small dir="ltr">{r.path}:{r.line}</small></span><Button kind="ghost" onClick={()=>judge(r.id,null)}>{t('Undo')}</Button></div>)}</div></>}
   <h4>{t('Suspected business rules')}</h4><p className="dz-muted">{t('Found in comments, documents and checks. Say which are real: chats then keep them.')}</p>
   <div className="dz-list dz-suspected">{s.rules.slice(0,20).map(r=><div className="dz-list-row" key={r.id}><Icon name="search"/><span><strong dir="auto">{r.text}</strong><small><bdi dir="ltr">{r.path}:{r.line}</bdi> · {r.how==='written'?t('written down'):t('checked in the code')}</small></span><Button kind="ghost" onClick={()=>judge(r.id,true)}>{t('Real rule')}</Button><Button kind="ghost" onClick={()=>judge(r.id,false)}>{t('No rule')}</Button></div>)}</div>{!s.rules.length&&<p className="dz-muted">{t('None left to judge.')}</p>}
   <Button onClick={()=>chat(t('Explain how this project works, from where it starts to where it keeps its data. Read the real files and name them.'))}>{t('Explain with a chat')}</Button></>}
 </>;
}
export function CloneDialog({close,done}:{close:()=>void;done:(p:Project)=>void}){
 const [from,setFrom]=useState(''),[into,setInto]=useState(''),[user,setUser]=useState(''),[busy,setBusy]=useState(false),[error,setError]=useState('');
 const run=async()=>{setBusy(true);setError('');try{done(await work<Project>({do:'clone',from,into,user:user.trim()||null}))}catch(e){setError(explain((e as {code?:string}).code??''));setBusy(false)}};
 return <Dialog title={t('Clone a repository')} onClose={()=>{if(!busy)close()}}><form onSubmit={e=>{e.preventDefault();void run()}}>
  <p>{t('Copies a repository into a new folder and makes a project profile. Your Git sign-in is used for private repositories. Hooks and submodules are left out, and no project code is run.')}</p>
  <Field label={t('Address')} hint={t('An https address, or the folder of a repository on this computer.')}><input className="dz-input" name="from" dir="ltr" required value={from} onChange={e=>setFrom(e.target.value)}/></Field>
  <Field label={t('Create the new folder in')}><input className="dz-input" name="into" dir="ltr" required value={into} onChange={e=>setInto(e.target.value)}/></Field>
  {from.trim().startsWith('https://')&&<Field label={t('Git account (optional)')} hint={t('The user name of a sign-in Git already saved for this site. Never a password or key.')}><input className="dz-input" name="clone-user" dir="ltr" maxLength={100} value={user} onChange={e=>setUser(e.target.value)}/></Field>}
  {error&&<Failed text={error}/>}
  <footer className="dz-actions"><Button disabled={busy} onClick={close}>{t('Cancel')}</Button><Button kind="primary" type="submit" disabled={busy}>{busy?t('Cloning…'):t('Clone')}</Button></footer></form></Dialog>;
}
