import React,{useState} from 'react';
import {label,t} from './i18n';
import {work,type Tool} from './ProjectTools';
import {Button,CopyButton,Failed,Field,Icon,useAct,useApp,useLoad} from './ui';

type Software={id:string;name:string;state:'open'|'approved'|'refused'|'installed';there:boolean|null;data:{why:string;winget:string|null}};

/** Adding a package to the project. */
export function AddPackage({p,online,places}:Tool&{online:boolean;places:{id:string;file:string}[]}){
 const {status,toast}=useApp(),act=useAct(),[name,setName]=useState(''),[range,setRange]=useState(''),[dev,setDev]=useState(false),[busy,setBusy]=useState(false),[chosen,setPlace]=useState(''),place=places.some(x=>x.id===chosen)?chosen:places[0]?.id??'';
 const add=async()=>{setBusy(true);await act(async()=>{const r=await work<{applied:boolean}>({do:'add_package',project_id:p.id,name,version:range,dev,place});toast(r.applied?t('Added with your standing permission.'):t('The change waits for your approval above.'),'success');setName('')});setBusy(false)};
 return <form onSubmit={e=>{e.preventDefault();void add()}}><h3>{t('Add a package')}</h3><p className="dz-muted">{t('Checked first: public registry, sealed file, nothing that runs when installed, no known weakness, common licence, also for everything it brings along. Packages you name under Standing permissions are added without asking.')}</p>
  <div className="dz-columns"><Field label={t('Package name')}><input className="dz-input" name="package" dir="ltr" value={name} onChange={e=>setName(e.target.value)}/></Field>{places.length>1&&<Field label={t('Where')}><select className="dz-input" name="place" value={place} onChange={e=>setPlace(e.target.value)}>{places.map(x=><option key={x.id} value={x.id}>{x.file}</option>)}</select></Field>}<Field label={t('Version (empty for the newest)')}><input className="dz-input" name="range" dir="ltr" value={range} onChange={e=>setRange(e.target.value)}/></Field></div>
  {!place.startsWith('pip')&&<label className="dz-inline"><input type="checkbox" checked={dev} onChange={e=>setDev(e.target.checked)}/>{t('Only for development')}</label>}
  <div className="dz-row"><Button type="submit" icon="plus" disabled={busy||!name.trim()||!online||!places.length||!!status.blocked} title={online?undefined:t('Allow looking for updates first.')}>{busy?t('Checking…'):t('Check and prepare')}</Button>{!online&&<span className="dz-muted">{t('Allow looking for updates first.')}</span>}</div></form>;
}
/** Programs for the computer itself. DAKZO never installs them. */
export function SoftwareRequests({p}:Tool){
 const {version,status}=useApp(),act=useAct(),state=useLoad(()=>work<Software[]>({do:'software',project_id:p.id}),[p.id,version]);
 const [name,setName]=useState(''),set=(id:string,to:string)=>void act(async()=>{await work({do:'decide_software',id,state:to});state.reload()});
 return <section><h3>{t('Software for this computer')}</h3><p className="dz-muted">{t('Programs change the whole computer, so DAKZO never installs them. A task can ask; you decide and install.')}</p>
  {state.error&&<Failed text={state.error} retry={state.reload}/>}
  <div className="dz-list">{state.data?.map(s=><div className="dz-list-row" key={s.id}><Icon name={s.state==='installed'?'check':s.state==='open'?'alert':'file'}/><span><strong><bdi>{s.name}</bdi></strong><small dir="auto">{s.data.why}</small>{s.there!==null&&<small>{s.there?t('Found on this computer'):t('Not found on this computer')}</small>}
   {s.state==='approved'&&(s.data.winget?<small>{t('Run this yourself in a terminal:')} <code dir="ltr">{`winget install --id ${s.data.winget} --exact`}</code> <CopyButton text={`winget install --id ${s.data.winget} --exact`} label={t('Copy')}/></small>:<small>{t('DAKZO does not know this program. Use only the publisher’s own page.')}</small>)}</span><small>{label(`software_${s.state}`)}</small>
   {s.state==='open'&&<><Button onClick={()=>set(s.id,'refused')}>{t('Reject')}</Button><Button disabled={!!status.blocked} onClick={()=>set(s.id,'approved')}>{t('Approve')}</Button></>}{s.state==='approved'&&<Button onClick={()=>set(s.id,'installed')}>{t('I installed it')}</Button>}</div>)}</div>
  <form className="dz-row" onSubmit={e=>{e.preventDefault();void act(async()=>{await work({do:'request_software',project_id:p.id,name,why:''});setName('');state.reload()})}}><input className="dz-input" name="software" aria-label={t('Program that is needed')} placeholder={t('Program that is needed')} value={name} onChange={e=>setName(e.target.value)}/><Button type="submit" disabled={!name.trim()}>{t('Note it')}</Button></form></section>;
}
