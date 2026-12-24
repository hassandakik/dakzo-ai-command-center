import React,{useState} from 'react';
import {date,explain,t} from './i18n';
import {work} from './ProjectTools';
import {Button,Dialog,Icon,useAct,useApp,useLoad} from './ui';

type State={on:boolean;here:boolean;programs:{id:string;name:string;path:string;used:number;last_ms:number}[]};
type Open={path:string;name:string;titles:string[];closed:boolean;known:boolean};
/** The other programs on this computer that a chat may use. */
export function Programs(){
 const {version,confirm}=useApp(),act=useAct(),state=useLoad(()=>work<State>({do:'programs'}),[version]),s=state.data,[open,setOpen]=useState<Open[]|null>(null);
 if(!s?.on)return null;
 const choose=()=>void act(async()=>setOpen(await work<Open[]>({do:'open_programs'})));
 const add=async(p:Open)=>{setOpen(null);if(await confirm({title:t('Allow this program?'),body:t('{name}: chats may read what its window shows, except passwords. You still approve every click and entry.',{name:p.name}),action:t('Allow')}))await act(async()=>{await work({do:'add_program',path:p.path});state.reload()})};
 return <section className="dz-sites dz-programs"><h3>{t('Programs chats may use')}</h3>
  <p className="dz-muted">{s.here?t('DAKZO finds buttons and fields by their names, as a screen reader does. It cannot see programs that run as administrator.'):explain('PROGRAMS_UNAVAILABLE')}</p>
  <div className="dz-list">{s.programs.map(x=><div className="dz-list-row" key={x.id}><Icon name="grid"/><span><strong dir="auto">{x.name}</strong><small dir="ltr">{x.path}</small><small>{x.used?t('Last used {time}',{time:date(x.last_ms)}):t('Never used')}</small></span>
   <Button onClick={()=>void act(async()=>{await work({do:'remove_program',id:x.id});state.reload()})}>{t('Remove')}</Button></div>)}</div>
  <div className="dz-actions"><Button icon="plus" disabled={!s.here} title={s.here?undefined:explain('PROGRAMS_UNAVAILABLE')} onClick={choose}>{t('Allow a program')}</Button></div>
  {open&&<Dialog title={t('Which program?')} onClose={()=>setOpen(null)}><p className="dz-muted">{t('Open the program first if it is missing here.')}</p>
   {open.length?<div className="dz-list">{open.map(p=><button type="button" className="dz-list-row" key={p.path} disabled={p.closed||p.known} onClick={()=>void add(p)}><Icon name="grid"/><span><strong dir="auto">{p.name}</strong><small dir="auto">{p.closed?explain('PROGRAM_CLOSED'):p.known?explain('PROGRAM_ALREADY_THERE'):p.titles.join(' · ')}</small></span></button>)}</div>:<p className="dz-muted">{t('No open program was found.')}</p>}
   <footer className="dz-actions"><Button onClick={choose}>{t('Look again')}</Button><Button onClick={()=>setOpen(null)}>{t('Cancel')}</Button></footer></Dialog>}
 </section>;
}
