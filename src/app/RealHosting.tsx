import React,{useState} from 'react';
import type {Project} from './api';
import {date,explain,label,t} from './i18n';
import {bytes} from './logic';
import {useChat,work} from './ProjectTools';
import {why as reason} from './Releases';
import {Account} from './Signins';
import {Button,Failed,Field,Icon,Switch,useAct,useApp,useLoad} from './ui';

type House={id:'render'|'vercel'|'neon';name:string;who:string|null};
type Place={provider:string;id:string;team:string;name:string;kind:string};
type Look={state:string;address:string;branch:string|null;facts:{plan?:string;version?:string|number;size?:number;branches?:number;ends?:string|null;by_itself?:boolean};steps:{id:string;state:string;revision:string|null;words:string;at:string|number|null}[]};
const when=(at:string|number|null)=>{const ms=at===null?NaN:new Date(at).getTime();return Number.isNaN(ms)?'':date(ms)};

type News={ms:number;place:string;name:string;kind:string;level:string;words:string};
type Seen={up?:boolean;down_ms?:number|null;seen_ms?:number;error?:string|null;expect?:{what:string}|null};
type State={every:number;places:Record<string,Seen>|null;news:News[];allowed:string[]};
type Why={cause:{kind:string;name:string;evidence:string[]};lines:string[]};
export type RealDetail={provider:string;place:string;what:'publish'|'back'|'copy'|'restart';address:string;branch:string;live:string|null;by_itself:boolean|null;step:string;commit?:string;words?:string;moment?:string;copy?:string};
/** Exactly what is sent to the provider, and what it means. */
export function RealApproval({d}:{d:RealDetail}){
 const rows:[string,React.ReactNode][]=[[t('Application'),<bdi key="p">{d.place}</bdi>],[t('Address'),d.address?<bdi key="a" dir="ltr">{d.address}</bdi>:''],[t('Version'),d.words||d.commit?<React.Fragment key="v"><bdi>{d.words}</bdi> <bdi dir="ltr">{d.commit?.slice(0,12)}</bdi></React.Fragment>:''],[t('State of'),d.moment?when(d.moment):''],[d.what==='back'?t('The present state is kept as'):t('Name of the copy'),d.copy?<bdi key="c" dir="ltr">{d.copy}</bdi>:'']];
 return <><p className="dz-warn"><Icon name="alert"/><span>{d.what==='copy'?t('This makes a copy in your real account. With a paid plan its storage can cost money.'):d.provider==='neon'?t('This sets your real database back. Everything written since then is missing in it; the present state stays beside it under its own name.'):d.what==='restart'?t('This restarts your real application. It can be away for a short time.'):t('This changes your real application for everyone who uses it. The provider may count the building time.')}</span></p>
  <dl className="dz-facts">{rows.filter(r=>r[1]).map(([k,v])=><div key={k}><dt>{k}</dt><dd>{v}</dd></div>)}</dl>
  {d.what==='back'&&d.provider!=='neon'&&<p className="dz-muted">{t('Changes of a database are not undone by this.')}{d.by_itself&&` ${t('The next push to the branch goes online again by itself.')}`}</p>}</>;
}
/** Why a version could not go online, with the lines that show it. */
function Failure({p,x,step}:{p:Project;x:Place;step:string}){
 const chat=useChat(p),v=useLoad(()=>work<Why>({do:'real_why',project_id:p.id,provider:x.provider,id:x.id,step}),[step]),w=v.data;
 if(!w)return v.error?<Failed text={v.error} retry={v.reload}/>:<p role="status" className="dz-muted">{t('Reading the log…')}</p>;
 const name=reason(w.cause);
 return <div className="dz-cause" role="status"><strong>{name}</strong><pre dir="ltr">{w.cause.evidence.join('\n')}</pre><details><summary>{t('The last lines of the log')}</summary><pre dir="ltr">{w.lines.join('\n')}</pre></details>
  <div className="dz-row"><Button icon="spark" onClick={()=>chat(`${t('A deployment failed. Find the cause in the project and fix it:')} ${name}\n${(w.cause.kind==='unknown'?w.lines.slice(-25):w.cause.evidence).join('\n')}`)}>{t('Fix it in a chat')}</Button></div></div>;
}
/** One real place: its state now, its latest releases, and changes the owner allowed. */
function RealPlace({p,x,name,state,allowed,changed,again}:{p:Project;x:Place;name:string;state?:Seen;allowed:boolean;changed:()=>void;again:()=>void}){
 const look=useLoad(()=>work<Look>({do:'hosted_look',provider:x.provider,id:x.id,team:x.team}),[x.provider,x.id]),s=look.data,f=s?.facts,act=useAct(),{status,confirm,toast}=useApp(),[why,setWhy]=useState(''),[commit,setCommit]=useState(''),[moment,setMoment]=useState(''),[busy,setBusy]=useState(false),db=x.kind==='database';
 const run=async(g:()=>Promise<unknown>)=>{setBusy(true);await act(g);setBusy(false)};
 const plan=(what:string,more:Record<string,unknown>={})=>run(async()=>{await work({do:'real_plan',project_id:p.id,provider:x.provider,id:x.id,what,step:'',commit:'',at_ms:0,...more});toast(t('Waiting for your approval'),'success');changed()});
 const allow=(on:boolean)=>void(on?confirm({title:t('Allow changes of {name}?',{name:x.name}),body:t('DAKZO may then prepare changes of this real application. Each one still waits for your approval.'),action:t('Allow')}):Promise.resolve(true)).then(ok=>{if(ok)void run(async()=>{await work({do:'real_allow',project_id:p.id,provider:x.provider,id:x.id,on});again()})});
 const can=allowed&&!busy&&!status.blocked;
 return <article className="dz-target" data-place={x.id}><div className="dz-list-row"><Icon name="globe"/><span><strong><bdi>{x.name}</bdi></strong><small>{name}{s?.branch&&<> · <bdi dir="ltr">{s.branch}</bdi></>}</small></span><span className="dz-tag is-on">{t('Real')}</span>{s&&<small>{label(`state_${s.state}`)}</small>}<Button icon="retry" label={t('Look again')} kind="ghost" disabled={look.loading} onClick={()=>{look.reload();void run(async()=>{await work({do:'real_now',project_id:p.id,provider:x.provider,id:x.id});again()})}}/></div>
  {look.error&&<Failed text={look.error} retry={look.reload}/>}
  {state?.down_ms&&<p className="dz-warn" role="alert"><Icon name="alert"/><span>{t('Its address has not answered since {time}.',{time:date(state.down_ms)})}</span></p>}{state?.expect&&<p className="dz-ok" role="status"><Icon name="clock"/><span>{t('An approved change is on its way. DAKZO looks each minute whether it arrived.')}</span></p>}
  {f&&<p className="dz-muted">{[s!.address&&s!.address.replace('https://',''),f.plan&&t('Plan: {name}',{name:f.plan}),f.version&&t('Version {n}',{n:String(f.version)}),f.size!==undefined&&f.size!==null&&bytes(f.size),f.branches&&t('Branches: {n}',{n:f.branches}),f.by_itself&&t('Every push to this branch goes online by itself.'),f.ends&&t('Ends on {date}',{date:when(f.ends)})].filter(Boolean).join(' · ')}</p>}
  {!!s?.steps.length&&<div className="dz-list">{s.steps.map(d=><React.Fragment key={d.id}><div className="dz-list-row"><Icon name={d.state==='failed'?'alert':d.state==='building'?'clock':'check'}/><span><strong><bdi>{d.words||label(`real_${d.state}`)}</bdi></strong><small>{d.revision&&<><bdi dir="ltr">{d.revision}</bdi> · </>}{when(d.at)}</small></span><small>{label(`real_${d.state}`)}</small>
    {d.state==='failed'&&<Button onClick={()=>setWhy(w=>w===d.id?'':d.id)}>{why===d.id?t('Close'):t('Why?')}</Button>}{allowed&&!db&&d.state==='replaced'&&<Button disabled={!can} onClick={()=>void plan('back',{step:d.id})}>{t('Go back to this')}</Button>}{allowed&&x.provider==='vercel'&&d.state==='ready'&&<Button disabled={!can} onClick={()=>void plan('publish',{step:d.id})}>{t('Publish this')}</Button>}</div>{why===d.id&&<Failure p={p} x={x} step={d.id}/>}</React.Fragment>)}</div>}
  {(x.provider!=='render'||!db)&&<Switch label={t('Changes after my approval')} on={allowed} change={allow}/>}
  {allowed&&!db&&<form className="dz-row" onSubmit={e=>{e.preventDefault();void plan('publish',{commit})}}><Field label={t('Commit or branch')} hint={t('Empty means the newest commit of this project. It must already be pushed.')}><input className="dz-input" name="real-commit" dir="ltr" placeholder="HEAD" maxLength={200} value={commit} onChange={e=>setCommit(e.target.value)}/></Field><Button type="submit" disabled={!can}>{t('Prepare publishing')}</Button>{x.provider==='render'&&<Button disabled={!can} onClick={()=>void plan('restart')}>{t('Prepare a restart')}</Button>}</form>}
  {allowed&&x.provider==='neon'&&<form className="dz-row" onSubmit={e=>{e.preventDefault();void plan('back',{at_ms:new Date(moment).getTime()})}}><Button disabled={!can} onClick={()=>void plan('copy')}>{t('Prepare a copy')}</Button><Field label={t('Set the database back to')} hint={t('How far back is possible depends on your plan.')}><input className="dz-input" name="real-moment" type="datetime-local" value={moment} onChange={e=>setMoment(e.target.value)}/></Field><Button type="submit" disabled={!can||!moment}>{t('Prepare going back')}</Button></form>}
 </article>;
}
/** The owner's own accounts at Render, Vercel and Neon. */
export function RealHosting({p,changed}:{p:Project;changed:()=>void}){
 const {version,status}=useApp(),act=useAct(),seen=useLoad(()=>work<State>({do:'real_state',project_id:p.id}),[p.id,version]),w=seen.data,state=useLoad(()=>work<{accounts:House[];chosen:Place[]}>({do:'hosted',project_id:p.id}),[p.id,version]),[open,setOpen]=useState(''),s=state.data;
 const found=useLoad(()=>open?work<Omit<Place,'provider'>[]>({do:'hosted_places',provider:open}):Promise.resolve(null),[open]);
 if(!s)return state.error?<Failed text={state.error} retry={state.reload}/>:null;
 const steps:Record<House['id'],string[]>={render:[t('Open dashboard.render.com, Account Settings, API Keys, and create a key.'),t('The key can also change things. DAKZO only does that for an application you allow, and only after you approved the exact change.')],
  vercel:[t('Open vercel.com/account/tokens and create a token. Choose one team and an end date.'),t('The key can also change things. DAKZO only does that for an application you allow, and only after you approved the exact change.')],
  neon:[t('Open console.neon.tech, Account settings, API keys, and create a key.'),t('Best is a key for one organization. DAKZO changes something with it only for a database you allow, after you approved the exact change.')]};
 const choose=(list:Place[])=>work({do:'hosted_choose',project_id:p.id,list}).then(state.reload),names=Object.fromEntries(s.accounts.map(a=>[a.id,a.name]));
 return <section className="dz-real-hosting"><h2>{t('Your real hosting')}</h2><p className="dz-muted">{t('DAKZO looks at your services with your own key: whether they run and what went online last. It never reads passwords or settings and deletes nothing. Changes are off until you allow them for one application, and each waits for your approval.')}</p>
  {s.chosen.map(x=><RealPlace key={x.provider+x.id} p={p} x={x} name={names[x.provider]??x.provider} state={w?.places?.[`${x.provider}/${x.id}`]} allowed={!!w?.allowed.includes(`${x.provider}/${x.id}`)} changed={changed} again={seen.reload}/>)}
  {!!s.chosen.length&&w&&<Field label={t('Look by itself')} hint={t('DAKZO then tells you when an address stops answering or something changes there. Only while DAKZO runs.')}><select className="dz-input" name="real-every" disabled={!!status.blocked&&!w.every} value={w.every} onChange={e=>void act(async()=>{await work({do:'real_watch',project_id:p.id,every:+e.target.value});seen.reload()})}><option value={0}>{t('Never')}</option>{[5,15,60].map(n=><option key={n} value={n}>{t('Every {n} minutes',{n})}</option>)}</select></Field>}
  {!!w?.news.length&&<details className="dz-past"><summary>{t('What happened there')} ({w.news.length})</summary><div className="dz-list">{w.news.map((n,i)=><div className="dz-list-row" key={i}><Icon name={n.level==='error'?'alert':'check'}/><span><strong><bdi>{n.name}</bdi>: {label(`news_${n.kind}`)}</strong><small>{date(n.ms)}{n.words&&<> · <bdi>{n.kind==='up'?t('after {n} minutes',{n:n.words}):n.kind==='ends'?when(n.words):n.words}</bdi></>}</small></span></div>)}</div></details>}
  {s.accounts.map(a=><div key={a.id} data-house={a.id}><Account title={t('Connect {name}',{name:a.name})} prefix={a.name} who={a.who} secret={t('{name} key',{name:a.name})} steps={steps[a.id]} connect={k=>work({do:'hosted_connect',provider:a.id,key:k})} disconnect={()=>work({do:'hosted_disconnect',provider:a.id})} done={state.reload}/>
   {a.who&&(open===a.id?<div className="dz-choose">{found.loading?<p role="status">{t('Loading…')}</p>:found.error?<Failed text={found.error} retry={found.reload}/>:<><p>{t('Which of these belong to {name}?',{name:p.name})}</p>{!found.data?.length&&<p className="dz-muted">{t('This key sees nothing there.')}</p>}{found.data?.map(x=>{const on=s.chosen.some(c=>c.provider===a.id&&c.id===x.id);return <label className="dz-check" key={x.id}><input type="checkbox" checked={on} onChange={()=>void choose(on?s.chosen.filter(c=>!(c.provider===a.id&&c.id===x.id)):[...s.chosen,{provider:a.id,id:x.id,team:x.team,name:x.name,kind:x.kind}])}/> <bdi>{x.name}</bdi> <small>{label(`place_${x.kind}`)}</small></label>})}</>}<Button onClick={()=>setOpen('')}>{t('Done')}</Button></div>:<Button icon="plus" onClick={()=>setOpen(a.id)}>{t('Choose from {name}',{name:a.name})}</Button>)}</div>)}
 </section>;
}
