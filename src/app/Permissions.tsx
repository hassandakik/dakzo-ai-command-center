import React from 'react';
import {ask} from './Services';
import {date,label,t} from './i18n';
import {work} from './ProjectTools';
import {Sites} from './Sites';
import {Programs} from './Programs';
import {Button,Failed,Icon,Switch,useAct,useApp,useLoad} from './ui';

type State={personal:{key:string;on:boolean;last_ms:number|null;count:number}[];projects:{key:string;project_id:string;name:string;last_ms:number|null}[];services:{id:string;name:string;provider:string;project:string;last_ms:number|null}[];grants:{id:string;kind:string;uses:number;used:number;until_ms:number;project:string|null}[]};
/** Each permission on its own, with its last use. */
export function Permissions(){
 const {version,confirm,go,setSetting,reload}=useApp(),act=useAct(),state=useLoad(()=>work<State>({do:'permissions'}),[version]),s=state.data;
 if(!s)return state.error?<Failed text={state.error} retry={state.reload}/>:<p className="dz-muted">{t('Loading…')}</p>;
 const last=(ms:number|null)=>ms?t('Last used {time}',{time:date(ms)}):t('Never used');
 const set=async(key:string,on:boolean,project_id:string|null=null)=>{if(on&&!await confirm({title:label(`perm_${key}`),body:label(`perm_${key}_why`),action:t('Switch on')}))return;await act(()=>key==='web'?setSetting('web',on?'1':'0'):work({do:'set_permission',key,project_id,on}));state.reload();void reload()};
 const off=(run:()=>void)=><Button onClick={run}>{t('Switch off')}</Button>;
 return <><p className="dz-muted">{t('Personal services start switched off. Switched on, sending and changing still ask you each time. Switching off works at once, also for approvals already given.')}</p>
  <div className="dz-perms">{s.personal.map(p=><div className="dz-perm" key={p.key}><Switch label={label(`perm_${p.key}`)} hint={label(`perm_${p.key}_why`)} on={p.on} change={on=>void set(p.key,on)}/><small className="dz-muted">{last(p.last_ms)}{p.count>0&&<> · {t('{n} times',{n:p.count})}</>}</small></div>)}</div>
  {s.personal.some(p=>p.key==='browser'&&p.on)&&<Sites/>}
  {s.personal.some(p=>p.key==='programs'&&p.on)&&<Programs/>}
  {!!s.projects.length&&<><h3>{t('Projects that may look something up online')}</h3><div className="dz-list">{s.projects.map(p=><div className="dz-list-row" key={p.key+p.project_id}><Icon name="globe"/><span><strong><bdi>{p.name}</bdi></strong><small>{label(`perm_${p.key}`)} · {last(p.last_ms)}</small></span>{off(()=>void set(p.key,false,p.project_id))}</div>)}</div></>}
  {!!s.services.length&&<><h3>{t('Connected services')}</h3><div className="dz-list">{s.services.map(x=><div className="dz-list-row" key={x.id}><Icon name="plug"/><span><strong><bdi>{x.project}</bdi>: <bdi>{x.name}</bdi></strong><small><bdi>{x.provider}</bdi> · {t('simulated')} · {last(x.last_ms)}</small></span><Button onClick={()=>go({view:'services'})}>{t('Open')}</Button></div>)}</div></>}
  {!!s.grants.length&&<><h3>{t('Allowed in advance for online services')}</h3><div className="dz-list">{s.grants.map(g=><div className="dz-list-row" key={g.id}><Icon name="clock"/><span><strong><bdi>{g.project??''}</bdi>: {label(`perm_grant_${g.kind}`)}</strong><small>{t('used {used} of {uses}, until {time}',{used:g.used,uses:g.uses,time:date(g.until_ms)})}</small></span>{off(()=>void act(async()=>{await ask({do:'revoke',id:g.id});state.reload()}))}</div>)}</div></>}
 </>;
}
