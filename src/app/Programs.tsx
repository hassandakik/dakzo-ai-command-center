import React from 'react';
import {date,explain,t} from './i18n';
import {work} from './ProjectTools';
import {Button,Icon,useAct,useApp,useLoad} from './ui';

type State={on:boolean;why:string|null;programs:{id:string;name:string;path:string;used:number;last_ms:number;open:boolean}[];open:{path:string;name:string;title:string;never:string|null}[]};
/** The other desktop programs in which a chat may do approved steps. */
export function Programs(){
 const {version,confirm}=useApp(),act=useAct(),state=useLoad(()=>work<State>({do:'programs'}),[version]),s=state.data;
 if(!s?.on)return null;
 const run=(r:Record<string,unknown>)=>act(async()=>{await work(r);state.reload()});
 const add=async(p:{path:string;name:string})=>{if(await confirm({title:t('Allow this program?'),body:t('{program}: chats may read its open windows and prepare steps there. You still approve every list of steps.',{program:p.name}),action:t('Allow')}))await run({do:'add_program',path:p.path})};
 return <section className="dz-sites dz-programs"><h3>{t('Desktop programs')}</h3>
  <p className="dz-muted">{s.why?explain(s.why):t('DAKZO uses them the way a screen reader does. Your mouse and keyboard stay yours. Password fields are neither read nor filled.')}</p>
  {!!s.programs.length&&<div className="dz-list">{s.programs.map(p=><div className="dz-list-row" key={p.id}><Icon name="plug"/><span><strong dir="ltr">{p.name}</strong><small dir="ltr">{p.path}</small><small>{p.open?t('Open now'):t('Not open now')} · {p.used?t('Last used {time}',{time:date(p.last_ms)}):t('Never used')}</small></span><Button onClick={()=>void run({do:'remove_program',id:p.id})}>{t('Remove')}</Button></div>)}</div>}
  {!s.why&&<><div className="dz-row"><h4>{t('Open programs')}</h4><Button onClick={()=>state.reload()}>{t('Look again')}</Button></div>
   {s.open.length?<div className="dz-list">{s.open.map(p=><div className="dz-list-row" key={p.path}><Icon name="plug"/><span><strong dir="ltr">{p.name}</strong><small><bdi>{p.title}</bdi></small>{p.never&&<small>{explain(p.never)}</small>}</span><Button disabled={!!p.never} title={p.never?explain(p.never):undefined} onClick={()=>void add(p)}>{t('Allow')}</Button></div>)}</div>:<p className="dz-muted">{t('No other program has a window open. Open the program first.')}</p>}</>}
 </section>;
}
