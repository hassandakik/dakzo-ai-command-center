import React,{useState} from 'react';
import {date,t} from './i18n';
import {work} from './ProjectTools';
import {Button,Icon,useAct,useApp,useLoad} from './ui';

type State={on:boolean;browser:string|null;busy:boolean;kept:boolean;sites:{id:string;name:string;used:number;last_ms:number;blocked:string[]}[]};
/** The websites on which a chat may use the separate browser. */
export function Sites(){
 const {version,confirm}=useApp(),act=useAct(),state=useLoad(()=>work<State>({do:'sites'}),[version]),s=state.data,[name,setName]=useState('');
 if(!s?.on)return null;
 const run=(r:Record<string,unknown>)=>act(async()=>{await work(r);state.reload()});
 const add=async(site:string)=>{if(site.trim()&&await confirm({title:t('Allow this website?'),body:t('{site}: chats may open its pages and prepare clicks and entries there. You still approve everything that is sent.',{site:site.trim()}),action:t('Allow')})){await run({do:'add_site',name:site});setName('')}};
 return <section className="dz-sites"><h3>{t('Websites for the browser')}</h3>
  <p className="dz-muted">{s.browser?t('{browser} opens them with a profile of its own. It has none of your cookies or passwords and reaches only the sites below.',{browser:s.browser}):t('No Edge or Chrome was found on this computer.')}</p>
  <div className="dz-list">{s.sites.map(x=><div className="dz-list-row" key={x.id}><Icon name="globe"/><span><strong dir="ltr">{x.name}</strong><small>{x.used?t('Last used {time}',{time:date(x.last_ms)}):t('Never used')}</small>{x.blocked.filter(b=>!s.sites.some(o=>o.name===b)).slice(0,6).map(b=><small key={b}>{t('Its page also asked for {site}, which was not loaded.',{site:b})} <button type="button" className="dz-link" onClick={()=>void add(b)}>{t('Allow it too')}</button></small>)}</span>
   <Button disabled={s.busy||!s.browser} title={s.busy?t('The browser is in use. Close its window first.'):undefined} onClick={()=>void run({do:'open_site',id:x.id})}>{t('Open to sign in')}</Button><Button onClick={()=>void run({do:'remove_site',id:x.id})}>{t('Remove')}</Button></div>)}</div>
  <form className="dz-row" onSubmit={e=>{e.preventDefault();void add(name)}}><input className="dz-input" name="site" dir="ltr" required maxLength={250} placeholder="example.com" aria-label={t('Name of the website')} value={name} onChange={e=>setName(e.target.value)}/><Button type="submit" icon="plus">{t('Allow a website')}</Button></form>
  {s.kept&&<div className="dz-actions"><Button disabled={s.busy} title={s.busy?t('The browser is in use. Close its window first.'):undefined} onClick={()=>void confirm({title:t('Forget all sign-ins of this browser?'),body:t('Its separate profile is deleted. Your own browser is not touched.'),action:t('Forget them'),danger:true}).then(ok=>{if(ok)void run({do:'forget_sites'})})}>{t('Forget all sign-ins of this browser')}</Button></div>}
 </section>;
}
