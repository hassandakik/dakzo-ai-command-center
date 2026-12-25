import React,{useState} from 'react';
import type {Project} from './api';
import {date,explain,label,t} from './i18n';
import {bytes} from './logic';
import {work} from './ProjectTools';
import {Account} from './Signins';
import {Button,Failed,Icon,useApp,useLoad} from './ui';

type House={id:'render'|'vercel'|'neon';name:string;who:string|null};
type Place={provider:string;id:string;team:string;name:string;kind:string};
type Look={state:string;address:string;branch:string|null;facts:{plan?:string;version?:string|number;size?:number;branches?:number;ends?:string|null;by_itself?:boolean};steps:{id:string;state:string;revision:string|null;words:string;at:string|number|null}[]};
const when=(at:string|number|null)=>{const ms=at===null?NaN:new Date(at).getTime();return Number.isNaN(ms)?'':date(ms)};

/** One real place: its state now and its latest releases. Nothing here can change it. */
function RealPlace({x,name}:{x:Place;name:string}){
 const look=useLoad(()=>work<Look>({do:'hosted_look',provider:x.provider,id:x.id,team:x.team}),[x.provider,x.id]),s=look.data,f=s?.facts;
 return <article className="dz-target" data-place={x.id}><div className="dz-list-row"><Icon name="globe"/><span><strong><bdi>{x.name}</bdi></strong><small>{name}{s?.branch&&<> · <bdi dir="ltr">{s.branch}</bdi></>}</small></span><span className="dz-tag is-on">{t('Real')}</span>{s&&<small>{label(`state_${s.state}`)}</small>}<Button icon="retry" label={t('Look again')} kind="ghost" disabled={look.loading} onClick={look.reload}/></div>
  {look.error&&<Failed text={look.error} retry={look.reload}/>}
  {f&&<p className="dz-muted">{[s!.address&&s!.address.replace('https://',''),f.plan&&t('Plan: {name}',{name:f.plan}),f.version&&t('Version {n}',{n:String(f.version)}),f.size!==undefined&&f.size!==null&&bytes(f.size),f.branches&&t('Branches: {n}',{n:f.branches}),f.by_itself&&t('Every push to this branch goes online by itself.'),f.ends&&t('Ends on {date}',{date:when(f.ends)})].filter(Boolean).join(' · ')}</p>}
  {!!s?.steps.length&&<div className="dz-list">{s.steps.map(d=><div className="dz-list-row" key={d.id}><Icon name={d.state==='failed'?'alert':d.state==='building'?'clock':'check'}/><span><strong dir="auto">{d.words||label(`real_${d.state}`)}</strong><small>{d.revision&&<><bdi dir="ltr">{d.revision}</bdi> · </>}{when(d.at)}</small></span><small>{label(`real_${d.state}`)}</small></div>)}</div>}
 </article>;
}
/** The owner's own accounts at Render, Vercel and Neon, for looking only. */
export function RealHosting({p}:{p:Project}){
 const {version}=useApp(),state=useLoad(()=>work<{accounts:House[];chosen:Place[]}>({do:'hosted',project_id:p.id}),[p.id,version]),[open,setOpen]=useState(''),s=state.data;
 const found=useLoad(()=>open?work<Omit<Place,'provider'>[]>({do:'hosted_places',provider:open}):Promise.resolve(null),[open]);
 if(!s)return state.error?<Failed text={state.error} retry={state.reload}/>:null;
 const steps:Record<House['id'],string[]>={render:[t('Open dashboard.render.com, Account Settings, API Keys, and create a key.'),t('The key itself can do more. DAKZO only ever reads with it.')],
  vercel:[t('Open vercel.com/account/tokens and create a token. Choose one team and an end date.'),t('The key itself can do more. DAKZO only ever reads with it.')],
  neon:[t('Open console.neon.tech, Account settings, API keys, and create a key.'),t('Best is a key for one organization. The key itself can do more; DAKZO only ever reads with it.')]};
 const choose=(list:Place[])=>work({do:'hosted_choose',project_id:p.id,list}).then(state.reload),names=Object.fromEntries(s.accounts.map(a=>[a.id,a.name]));
 return <section className="dz-real-hosting"><h2>{t('Your real hosting')}</h2><p className="dz-muted">{t('DAKZO looks at your services with your own key: whether they run and what went online last. It cannot start, change or delete anything there, and it never reads passwords or settings.')}</p>
  {s.chosen.map(x=><RealPlace key={x.provider+x.id} x={x} name={names[x.provider]??x.provider}/>)}
  {s.accounts.map(a=><div key={a.id} data-house={a.id}><Account title={t('Connect {name}',{name:a.name})} prefix={a.name} who={a.who} secret={t('{name} key',{name:a.name})} steps={steps[a.id]} connect={k=>work({do:'hosted_connect',provider:a.id,key:k})} disconnect={()=>work({do:'hosted_disconnect',provider:a.id})} done={state.reload}/>
   {a.who&&(open===a.id?<div className="dz-choose">{found.loading?<p role="status">{t('Loading…')}</p>:found.error?<Failed text={found.error} retry={found.reload}/>:<><p>{t('Which of these belong to {name}?',{name:p.name})}</p>{!found.data?.length&&<p className="dz-muted">{t('This key sees nothing there.')}</p>}{found.data?.map(x=>{const on=s.chosen.some(c=>c.provider===a.id&&c.id===x.id);return <label className="dz-check" key={x.id}><input type="checkbox" checked={on} onChange={()=>void choose(on?s.chosen.filter(c=>!(c.provider===a.id&&c.id===x.id)):[...s.chosen,{provider:a.id,id:x.id,team:x.team,name:x.name,kind:x.kind}])}/> <bdi>{x.name}</bdi> <small>{label(`place_${x.kind}`)}</small></label>})}</>}<Button onClick={()=>setOpen('')}>{t('Done')}</Button></div>:<Button icon="plus" onClick={()=>setOpen(a.id)}>{t('Choose from {name}',{name:a.name})}</Button>)}</div>)}
 </section>;
}
