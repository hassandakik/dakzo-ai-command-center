import React,{useState} from 'react';
import {label,t} from './i18n';
import {work,type Tool} from './ProjectTools';
import {Button,Failed,Icon,useAct,useApp,useLoad} from './ui';

type Level='public'|'internal'|'confidential'|'restricted';
const LEVELS:Level[]=['public','internal','confidential','restricted'];
type State={default:Level;marks:{path:string;level:Level}[];counts:Record<Level,number>;cut:boolean;files:{path:string;level:Level;why:string}[]};
/** How far the content of this project may travel. */
export function Classes({p}:Tool){
 const {version}=useApp(),act=useAct(),state=useLoad(()=>work<State>({do:'classes',project_id:p.id}),[p.id,version]),s=state.data,[path,setPath]=useState(''),[level,setLevel]=useState<Level>('confidential');
 if(!s)return state.error?<Failed text={state.error} retry={state.reload}/>:<p className="dz-muted">{t('Loading…')}</p>;
 const save=(d:Level,marks:State['marks'])=>act(async()=>{await work({do:'save_classes',project_id:p.id,classes:{default:d,marks}});state.reload();return true});
 const mark=(at:string,to:Level|'')=>save(s.default,[...s.marks.filter(m=>m.path.toLowerCase()!==at.toLowerCase()),...(to?[{path:at,level:to}]:[])]);
 const pick=(value:Level,change:(l:Level)=>void,name:string,all=LEVELS)=><select className="dz-input" name={name} aria-label={t('Level')} value={value} onChange={e=>change(e.target.value as Level)}>{all.map(l=><option key={l} value={l}>{label(`class_${l}`)}</option>)}</select>;
 return <><p className="dz-muted">{t('DAKZO reads the content and chooses the more careful level when in doubt. Restricted content never leaves through a service, and chats cannot open files you restrict. Confidential content always needs your approval.')}</p>
  <div className="dz-row"><span>{t('Everything else counts as')}</span>{pick(s.default,d=>void save(d,s.marks),'default',LEVELS.slice(1))}</div>
  <p>{LEVELS.map(l=>`${label(`class_${l}`)}: ${s.counts[l]}`).join(' · ')}{s.cut&&<> · {t('Only a part was read')}</>}</p>
  <form className="dz-row" onSubmit={e=>{e.preventDefault();void mark(path.trim(),level).then(ok=>{if(ok)setPath('')})}}><input className="dz-input dz-grow" name="class_path" dir="ltr" aria-label={t('File or pattern')} placeholder="plans/**" value={path} onChange={e=>setPath(e.target.value)}/>{pick(level,setLevel,'class_level')}<Button type="submit" disabled={!path.trim()}>{t('Set level')}</Button></form>
  {s.marks.filter(m=>m.path.includes('*')).map(m=><div className="dz-list-row" key={m.path}><Icon name="shield"/><span><strong dir="ltr">{m.path}</strong><small>{label(`class_${m.level}`)} · {t('set by you')}</small></span><Button kind="ghost" onClick={()=>void mark(m.path,'')}>{t('Remove')}</Button></div>)}
  <div className="dz-list dz-classes">{s.files.map(f=><div className="dz-list-row" key={f.path}><Icon name={f.level==='restricted'?'shield':'file'}/><span><strong dir="ltr">{f.path}</strong><small>{label(`class_why_${f.why}`)}</small></span>{pick(f.level,l=>void mark(f.path,l),'file_level')}{s.marks.some(m=>m.path.toLowerCase()===f.path.toLowerCase())&&<Button kind="ghost" onClick={()=>void mark(f.path,'')}>{t('Automatic again')}</Button>}</div>)}</div>
 </>;
}
