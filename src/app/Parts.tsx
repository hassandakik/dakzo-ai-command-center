import React,{useEffect,useState} from 'react';
import {label,t} from './i18n';
import {HOMES,PARTS,boardsOf,isOff,offParts,type Part} from './modules';
import {ACTIONS,combination,keysOf,refused,shown,type Action} from './shortcuts';
import {Button,Icon,Page,Switch,useApp} from './ui';

const FIXED:[string,string][]=[['Enter','Send message or add instruction'],['Shift+Enter','New line'],['Ctrl+Enter','Redirect the running task'],['Esc','Close a window or menu']];
export const Shortcuts=()=>{const {settings}=useApp(),keys=keysOf(settings.shortcuts);return <dl className="dz-keys">{[...ACTIONS.filter(([id])=>keys[id]).map(([id,,name])=>[shown(keys[id]),name]),...FIXED].map(([k,name])=><React.Fragment key={k}><dt><kbd dir="ltr">{k}</kbd></dt><dd>{t(name)}</dd></React.Fragment>)}</dl>};
/** Press the new keys; keys that are needed or taken are refused with a reason. */
export function ShortcutEditor(){
 const {settings,setSetting}=useApp(),keys=keysOf(settings.shortcuts),[waiting,setWaiting]=useState<Action|null>(null),[problem,setProblem]=useState('');
 const save=(id:Action,k:string)=>void setSetting('shortcuts',JSON.stringify({...keys,[id]:k}));
 useEffect(()=>{
  if(!waiting)return;
  const press=(e:KeyboardEvent)=>{
   if(['Control','Shift','Alt','Meta'].includes(e.key))return;
   e.preventDefault();e.stopImmediatePropagation();
   if(e.key==='Escape'){setWaiting(null);return}
   const k=combination(e);
   if(!k){setProblem(t('Hold Ctrl and press one letter, digit or sign.'));return}
   const no=refused(keys,waiting,k);
   if(no){setProblem(no.why==='reserved'?t('{keys} is needed for editing text or zooming.',{keys:shown(k)}):t('{keys} already belongs to “{name}”.',{keys:shown(k),name:t(ACTIONS.find(a=>a[0]===no.by)![2])}));return}
   setProblem('');setWaiting(null);save(waiting,k);
  };
  window.addEventListener('keydown',press,true);return()=>window.removeEventListener('keydown',press,true);
 },[waiting,settings.shortcuts]);// eslint-disable-line react-hooks/exhaustive-deps
 return <div className="dz-shortcuts"><div className="dz-list">{ACTIONS.map(([id,,name])=><div className="dz-list-row" key={id}><span><strong>{t(name)}</strong><small role={waiting===id?'status':undefined}>{waiting===id?t('Press the new keys, or Esc to keep the old ones.'):keys[id]?<kbd dir="ltr">{shown(keys[id])}</kbd>:t('No keys')}</small></span>
   <Button aria-pressed={waiting===id} label={t('Change the keys for “{name}”',{name:t(name)})} icon="edit" kind="ghost" onClick={()=>{setProblem('');setWaiting(waiting===id?null:id)}}/><Button icon="x" kind="ghost" disabled={!keys[id]} label={t('Remove the keys for “{name}”',{name:t(name)})} onClick={()=>save(id,'')}/></div>)}</div>
  {problem&&<p className="dz-warn" role="alert"><Icon name="alert"/><span>{problem}</span></p>}
  <dl className="dz-keys">{FIXED.map(([k,name])=><React.Fragment key={k}><dt><kbd dir="ltr">{k}</kbd></dt><dd>{t(name)}</dd></React.Fragment>)}</dl><p className="dz-muted">{t('These four stay as they are.')}</p>
  <Button disabled={!settings.shortcuts} onClick={()=>{setProblem('');void setSetting('shortcuts','{}')}}>{t('Use the usual keys again')}</Button></div>;
}
const pageName=(p:string)=>t(({chat:'New chat',dashboard:'Dashboard',projects:'Projects',tasks:'Active tasks',history:'History',roadmaps:'Roadmaps',services:'Online services',schedules:'Scheduled tasks',files:'Files & artifacts',connections:'Connected applications',memory:'Memory',notifications:'Notifications',security:'Security'} as Record<string,string>)[p]??p);
export function HomeChoice(){
 const {settings,setSetting}=useApp();
 return <label className="dz-field"><span>{t('Open DAKZO on')}</span><select className="dz-input" value={HOMES.find(h=>h===settings.home)??'chat'} onChange={e=>void setSetting('home',e.target.value)}>{HOMES.map(h=><option key={h} value={h} disabled={isOff(settings,h)}>{pageName(h)}{isOff(settings,h)?` (${t('switched off')})`:''}</option>)}</select></label>;
}
/** Which parts exist for the owner and for the AI. */
export function PartsSettings(){
 const {settings,setSetting,confirm}=useApp(),off=offParts(settings);
 const flip=async(p:Part,on:boolean)=>{if(!on&&!await confirm({title:t('Switch off “{name}”?',{name:pageName(p)}),body:label(`part_${p}`),action:t('Switch off')}))return;void setSetting('modules_off',(on?off.filter(x=>x!==p):[...off,p]).join(','))};
 return <section className="dz-settings dz-parts"><h2>{t('Parts of DAKZO')}</h2>
  <fieldset className="dz-choice"><legend>{t('View')}</legend>{(['simple','full'] as const).map(v=><label key={v}><input type="radio" name="view" checked={(settings.view||'full')===v} onChange={()=>void setSetting('view',v)}/><span>{v==='simple'?t('Simple'):t('Advanced')}</span></label>)}</fieldset>
  <p className="dz-muted">{t('The simple view only hides pages. Everything keeps working and still asks you first.')}</p>
  {PARTS.map(p=><Switch key={p} label={pageName(p)} hint={label(`part_${p}`)} on={!off.includes(p)} change={on=>void flip(p,on)}/>)}
  <p className="dz-muted">{t('Chat, projects, active tasks, notifications, security, settings and the emergency stop cannot be switched off: you need them to stay in control. Your data is kept when a part is off.')}</p></section>;
}
export function PartOff({part}:{part:string}){
 const {settings,setSetting}=useApp();
 return <Page title={pageName(part)}><div className="dz-off"><p>{t('This part is switched off. Its data is kept.')}</p><Button kind="primary" onClick={()=>void setSetting('modules_off',offParts(settings).filter(p=>p!==part).join(','))}>{t('Switch it on')}</Button></div></Page>;
}
/** Named dashboards, for example one for each kind of day. */
export function BoardChoice({cards}:{cards:string[]}){
 const {settings,setSetting,confirm}=useApp(),b=boardsOf(settings),[name,setName]=useState(''),write=(active:string,list:Record<string,string>)=>void setSetting('dashboards',JSON.stringify({active,list})),wanted=name.trim(),many=Object.keys(b.list).length>=12;
 return <div className="dz-row dz-boards"><label className="dz-field"><span>{t('Dashboard profile')}</span><select className="dz-input" value={b.active} onChange={e=>write(e.target.value,b.list)}><option value="">{t('Standard')}</option>{Object.keys(b.list).map(n=><option key={n}>{n}</option>)}</select></label>
  <label className="dz-field"><span>{t('New profile')}</span><input className="dz-input" dir="auto" maxLength={40} value={name} onChange={e=>setName(e.target.value)}/></label><Button disabled={!wanted||wanted in b.list||many} title={many?t('Twelve profiles are the limit'):wanted in b.list?t('This name exists already'):wanted?undefined:t('Enter a name first')} onClick={()=>{write(wanted,{...b.list,[wanted]:cards.join(',')});setName('')}}>{t('Save as profile')}</Button>
  {b.active&&<Button icon="trash" kind="ghost" label={t('Delete profile {name}',{name:b.active})} onClick={()=>void confirm({title:t('Delete profile {name}',{name:b.active}),body:t('Only this arrangement of cards is deleted.'),action:t('Delete')}).then(ok=>{if(ok){const list={...b.list};delete list[b.active];write('',list)}})}/>}</div>;
}
