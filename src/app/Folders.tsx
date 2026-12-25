import React,{useEffect,useRef,useState} from 'react';
import {call} from './api';
import {t} from './i18n';
import {Button,Dialog,Failed,Icon,useAct,useLoad} from './ui';

type Listing={path:string;parent:string|null;git:boolean;dirs:{name:string;path:string;git:boolean}[];roots:string[]};
/** Lets the owner choose one folder of this computer. */
export function Folders({title,intro,git,children,pick,close}:{title:string;intro:string;git?:boolean;children?:React.ReactNode;pick:(path:string)=>Promise<void>|void;close:()=>void}){
 const [path,setPath]=useState<string|null>(null),[typed,setTyped]=useState(''),[busy,setBusy]=useState(false),act=useAct();
 const list=useLoad(()=>call<Listing>('browse',{path}),[path]);
 const shown=useRef('');
 // A listing that arrives late must not replace a path the owner is typing.
 useEffect(()=>{if(!list.data)return;const next=list.data.path,before=shown.current;shown.current=next;setTyped(old=>old===before||old===path?next:old)},[list.data]);
 return <Dialog wide title={title} onClose={close}>
  <p>{intro}</p>
  <form className="dz-row" onSubmit={e=>{e.preventDefault();setPath(typed)}}><input className="dz-input dz-grow" dir="ltr" value={typed} onChange={e=>setTyped(e.target.value)} aria-label={t('Folder path')}/><Button type="submit">{t('Open')}</Button></form>
  {list.error&&<Failed text={list.error}/>}
  <div className="dz-browser" role="list">
   {list.data?.roots.map(r=><button type="button" role="listitem" key={r} onClick={()=>setPath(r)}><Icon name="folder"/><bdi dir="ltr">{r}</bdi></button>)}
   {list.data?.parent&&<button type="button" role="listitem" onClick={()=>setPath(list.data!.parent)}><Icon name="up"/>{t('Parent folder')}</button>}
   {list.data?.dirs.map(d=><button type="button" role="listitem" key={d.path} onClick={()=>setPath(d.path)}><Icon name="folder"/><bdi>{d.name}</bdi>{git&&d.git&&<span className="dz-tag">Git</span>}</button>)}
   {list.data&&!list.data.dirs.length&&<p className="dz-muted">{t('No subfolders here')}</p>}
  </div>
  {children}
  <footer className="dz-actions">{git&&list.data?.git&&<span className="dz-muted">{t('Git repository found')}</span>}<Button onClick={close}>{t('Cancel')}</Button><Button kind="primary" disabled={!list.data||busy} onClick={()=>{setBusy(true);void act(async()=>pick(list.data!.path)).then(()=>setBusy(false))}}>{t('Use this folder')}</Button></footer>
 </Dialog>;
}
