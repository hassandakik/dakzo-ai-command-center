import type {LockState} from './Lock';
import type {FeedGate} from './feed-watch';
import React,{createContext,useContext,useEffect,useRef,useState} from 'react';
import {errorCode,type Json,type Project,type Settings,type Status,type Summary} from './api';
import {explain,t} from './i18n';

const PATHS={
 globe:'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18',map:'M9 4L3 6v14l6-2 6 2 6-2V4l-6 2zM9 4v14M15 6v14',bookmark:'M6 4h12v16l-6-4-6 4z',
 plus:'M12 5v14M5 12h14',search:'M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM20 20l-4-4',history:'M4 12a8 8 0 1 0 2.5-5.8M4 4v4h4M12 8v4l3 2',pin:'M9 4h6l-1 6 3 3H7l3-3zM12 13v7',folder:'M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z',pulse:'M3 12h4l3-8 4 16 3-8h4',clock:'M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16zM12 8v4l3 2',file:'M7 3h7l5 5v13H7a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM14 3v5h5',plug:'M9 3v5M15 3v5M6 8h12v3a6 6 0 0 1-12 0zM12 17v4',brain:'M12 5a3 3 0 0 0-6 1 3 3 0 0 0-1 5 3 3 0 0 0 1 5 3 3 0 0 0 6 1zM12 5a3 3 0 0 1 6 1 3 3 0 0 1 1 5 3 3 0 0 1-1 5 3 3 0 0 1-6 1z',bell:'M6 16V11a6 6 0 0 1 12 0v5l2 2H4zM10 21h4',gear:'M4 7h9M17 7h3M4 17h3M11 17h9M15 5v4M9 15v4',grid:'M4 4h7v7H4zM13 4h7v4h-7zM13 11h7v9h-7zM4 14h7v6H4z',engine:'M5 8h11l3 4v5H5zM9 8V5h5M2 11v4M9 12v2M13 12v2',send:'M12 19V5M6 11l6-6 6 6',stop:'M7 7h10v10H7z',pause:'M9 6v12M15 6v12',play:'M8 5l11 7-11 7z',clip:'M20 11l-8 8a5 5 0 0 1-7-7l8-8a3.3 3.3 0 0 1 5 5l-8 8a1.7 1.7 0 0 1-2.500-2.500l7-7',mic:'M12 3a3 3 0 0 0-3 3v5a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3zM5 11a7 7 0 0 0 14 0M12 18v3',copy:'M9 9h11v11H9zM5 15H4V4h11v1',check:'M5 12l5 5L20 7',x:'M6 6l12 12M18 6L6 18',edit:'M4 20h4L19 9l-4-4L4 16zM13 7l4 4',retry:'M20 12a8 8 0 1 1-2.500-5.800M20 4v4h-4',branch:'M7 4v16M7 14c0-4 10-2 10-7M17 4a2 2 0 1 0 0 4 2 2 0 0 0 0-4z',up:'M7 11v9H4v-9zM7 11l4-8c2 0 2 2 2 3l-1 4h6a2 2 0 0 1 2 2l-1 6a2 2 0 0 1-2 2H7',down:'M17 13V4h3v9zM17 13l-4 8c-2 0-2-2-2-3l1-4H6a2 2 0 0 1-2-2l1-6a2 2 0 0 1 2-2h10',speaker:'M4 9v6h4l5 4V5L8 9zM16 9a4 4 0 0 1 0 6M18.500 6.500a8 8 0 0 1 0 11',download:'M12 4v11M7 11l5 5 5-5M5 20h14',chevron:'M9 6l6 6-6 6',menu:'M4 7h16M4 12h16M4 17h16',more:'M6 12h.01M12 12h.01M18 12h.01',trash:'M5 7h14M9 7V4h6v3M7 7l1 13h8l1-13',alert:'M12 4l9 16H3zM12 10v4M12 17h.01',shield:'M12 3l8 3v6c0 5-4 8-8 9-4-1-8-4-8-9V6z',archive:'M4 5h16v4H4zM6 9v10h12V9M10 13h4',terminal:'M4 5h16v14H4zM7 9l3 3-3 3M12 15h5',git:'M6 4v16M18 4a2 2 0 1 0 0 4 2 2 0 0 0 0-4zM18 8c0 5-12 3-12 8',spark:'M12 3l2 7 7 2-7 2-2 7-2-7-7-2 7-2z',image:'M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4M15 9h.01',
};
export type IconName=keyof typeof PATHS;
export const Icon=({name,size=18}:{name:IconName;size?:number})=><svg className={name==='chevron'?'dz-icon dz-flip':'dz-icon'} width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={name==='more'?3:1.7} strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d={PATHS[name]}/></svg>;
export const Mark=({size=26}:{size?:number})=><svg width={size} height={size} viewBox="0 0 32 32" aria-hidden="true"><path d="M8 4h7a12 12 0 0 1 0 24H8z" fill="none" stroke="currentColor" strokeWidth="3.200" strokeLinejoin="round"/><circle cx="8" cy="16" r="3.600" className="dz-mark-node"/></svg>;

export type Route={view:'chat';id:string|null;project?:string|null}|{view:'history'|'quality'|'projects'|'tasks'|'roadmaps'|'schedules'|'files'|'connections'|'memory'|'notifications'|'settings'|'dashboard'|'engine'|'services'|'security';id?:string|null};
export type AppState={
 settings:Settings;setSetting:(key:string,value:string)=>Promise<void>;
 conversations:Summary[];projects:Project[];status:Status;reload:()=>Promise<void>;feedGate:FeedGate;
 go:(route:Route)=>void;toast:(text:string,kind?:'info'|'error'|'success',action?:{label:string;run:()=>void})=>void;
 confirm:(options:{title:string;body:React.ReactNode;action:string;danger?:boolean})=>Promise<boolean>;
 version:number;
 lock:LockState|null;refreshLock:()=>Promise<void>;lockNow:()=>Promise<void>;
};
export const AppContext=createContext<AppState>(null as unknown as AppState);
export const useApp=()=>useContext(AppContext);
/** Runs an action, showing a plain explanation if it fails. */
export function useAct(){
 const {toast}=useApp();
 return async<T,>(work:()=>Promise<T>):Promise<T|undefined>=>{try{return await work()}catch(error){toast(explain(errorCode(error)),'error');return undefined}};
}
/** Loads data now and whenever a dependency changes; keeps old data during reloads. */
export function useLoad<T>(load:()=>Promise<T>,deps:unknown[]):{data:T|null;error:string;loading:boolean;reload:()=>void}{
 const [state,setState]=useState<{data:T|null;error:string;loading:boolean}>({data:null,error:'',loading:true});
 const [turn,setTurn]=useState(0);
 useEffect(()=>{
  let live=true;setState(s=>({...s,loading:true}));
  load().then(data=>{if(live)setState({data,error:'',loading:false})},e=>{if(live)setState(s=>({...s,error:explain(errorCode(e)),loading:false}))});
  return()=>{live=false};
 },[...deps,turn]);
 return {...state,reload:()=>setTurn(n=>n+1)};
}
export function Button({icon,label,children,kind='plain',...rest}:React.ButtonHTMLAttributes<HTMLButtonElement>&{icon?:IconName;label?:string;kind?:'plain'|'primary'|'danger'|'ghost'}){
 return <button type="button" {...rest} className={`dz-btn dz-${kind} ${children?'':'dz-square'} ${rest.className??''}`} aria-label={label} title={rest.title??label}>{icon&&<Icon name={icon}/>}{children}</button>;
}
export function CopyButton({text,label}:{text:string|(()=>string);label?:string}){
 const [state,setState]=useState<'idle'|'done'|'failed'>('idle');
 useEffect(()=>{if(state==='idle')return;const timer=setTimeout(()=>setState('idle'),1600);return()=>clearTimeout(timer)},[state]);
 const copy=async()=>{
  const value=typeof text==='function'?text():text;
  try{await navigator.clipboard.writeText(value);setState('done')}
  catch{
   const area=document.createElement('textarea');area.value=value;area.style.position='fixed';area.style.opacity='0';document.body.append(area);area.select();
   const ok=document.execCommand('copy');area.remove();setState(ok?'done':'failed');
  }
 };
 return <Button kind="ghost" icon={state==='done'?'check':state==='failed'?'alert':'copy'} label={state==='done'?t('Copied'):state==='failed'?t('Copy failed'):label??t('Copy')} onClick={()=>void copy()}/>;
}
export function Dialog({title,onClose,children,wide}:{title:string;onClose:()=>void;children:React.ReactNode;wide?:boolean}){
 const ref=useRef<HTMLDialogElement>(null);
 useEffect(()=>{const d=ref.current!;const before=document.activeElement as HTMLElement|null;d.showModal();
  // A window that opens late must not end up above the lock.
  const lock=document.querySelector<HTMLDialogElement>('dialog.dz-lock');if(lock){lock.close();lock.showModal()}
  // The browser would focus the Close button; start where the owner acts.
  (d.querySelector<HTMLElement>('[data-focus]')??d.querySelector<HTMLElement>('input:not([type=checkbox],[type=radio]),textarea')??d.querySelector<HTMLElement>('footer .dz-primary'))?.focus();
  return()=>{d.close();before?.focus?.()}},[]);
 return <dialog ref={ref} className={wide?'dz-dialog dz-wide':'dz-dialog'} aria-label={title} onCancel={e=>{e.preventDefault();onClose()}} onMouseDown={e=>{if(e.target===e.currentTarget)onClose()}}>
  <div className="dz-dialog-body"><header><h2>{title}</h2><Button kind="ghost" icon="x" label={t('Close')} onClick={onClose}/></header>{children}</div>
 </dialog>;
}
export function Menu({label,icon='more',items,text}:{label:string;icon?:IconName;text?:React.ReactNode;items:({label:string;icon?:IconName;run:()=>void;danger?:boolean;disabled?:boolean;checked?:boolean}|null)[]}){
 const [open,setOpen]=useState(false),ref=useRef<HTMLDivElement>(null);
 useEffect(()=>{
  if(!open)return;
  const close=(e:Event)=>{if(!ref.current?.contains(e.target as Node))setOpen(false)};
  document.addEventListener('mousedown',close);
  ref.current?.querySelector<HTMLElement>('[role^=menuitem]:not(:disabled)')?.focus();
  return()=>document.removeEventListener('mousedown',close);
 },[open]);
 const keys=(e:React.KeyboardEvent)=>{
  if(!open)return;
  if(e.key==='Escape'){e.stopPropagation();setOpen(false);ref.current?.querySelector<HTMLElement>('button')?.focus();return}
  if(e.key!=='ArrowDown'&&e.key!=='ArrowUp')return;
  e.preventDefault();
  const all=[...ref.current!.querySelectorAll<HTMLElement>('[role^=menuitem]:not(:disabled)')],at=all.indexOf(document.activeElement as HTMLElement);
  all[(at+(e.key==='ArrowDown'?1:-1)+all.length)%all.length]?.focus();
 };
 return <div className="dz-menu" ref={ref} onKeyDown={keys}>
  <button type="button" className={text?'dz-btn dz-ghost dz-menu-text':'dz-btn dz-ghost dz-square'} aria-haspopup="menu" aria-expanded={open} aria-label={label} title={label} onClick={()=>setOpen(!open)}>{text?<>{text}<span className="dz-caret"/></>:<Icon name={icon}/>}</button>
  {open&&<div role="menu" className="dz-menu-list">{items.map((item,i)=>item===null?<hr key={i}/>:<button type="button" key={i} role={item.checked===undefined?'menuitem':'menuitemradio'} aria-checked={item.checked} disabled={item.disabled} className={item.danger?'dz-danger-text':''} onClick={()=>{setOpen(false);item.run()}}>{item.icon&&<Icon name={item.icon} size={16}/>}<span>{item.label}</span>{item.checked&&<Icon name="check" size={16}/>}</button>)}</div>}
 </div>;
}
export const Empty=({icon,title,children}:{icon:IconName;title:string;children?:React.ReactNode})=><div className="dz-empty"><Icon name={icon} size={28}/><h2>{title}</h2>{children}</div>;
export const Failed=({text,retry}:{text:string;retry?:()=>void})=><div className="dz-failed" role="alert"><Icon name="alert"/><span>{text}</span>{retry&&<Button onClick={retry}>{t('Try again')}</Button>}</div>;
export const Page=({title,intro,actions,children}:{title:string;intro?:string;actions?:React.ReactNode;children:React.ReactNode})=><div className="dz-page"><header className="dz-page-head"><div><h1>{title}</h1>{intro&&<p>{intro}</p>}</div>{actions&&<div className="dz-row">{actions}</div>}</header>{children}</div>;
export const Field=({label,hint,children}:{label:string;hint?:string;children:React.ReactNode})=><label className="dz-field"><span>{label}</span>{children}{hint&&<small>{hint}</small>}</label>;
export const Switch=({label,hint,on,change}:{label:string;hint?:string;on:boolean;change:(on:boolean)=>void})=><div className="dz-switch"><div><span>{label}</span>{hint&&<small>{hint}</small>}</div><button type="button" role="switch" aria-checked={on} aria-label={label} onClick={()=>change(!on)}><i/></button></div>;
export type {Json};
