import React,{useState} from 'react';
import {date,explain,t} from './i18n';
import {AddPackage,SoftwareRequests} from './Packages';
import {work,type Tool} from './ProjectTools';
import {Button,Failed,Icon,useAct,useApp,useLoad} from './ui';

type Package={name:string;wanted:string;installed:string;dev:boolean;scripts:boolean;vulnerable:boolean;compatible:string|null;newest:string|null;error?:string};
type Other={system:'cargo'|'pip';id:string;file:string;problem:string|null;packages:Package[]};
type State={packages:Package[];npm:boolean;others:Other[];online:boolean;looked_ms:number|null;lock:'ok'|'missing'|'unsupported'}|null;

/** The form below stays in place while the list above loads, so typed text is kept. */
export function Updates({p}:Tool){return <><Packages p={p}/><SoftwareRequests p={p}/></>}
function Packages({p}:Tool){
 const {confirm,toast,version}=useApp(),act=useAct(),state=useLoad(()=>work<State>({do:'updates',project_id:p.id}),[p.id,version]),[busy,setBusy]=useState(''),s=state.data;
 if(state.error)return <Failed text={state.error} retry={state.reload}/>;
 if(state.loading&&!s)return <p className="dz-muted">{t('Loading…')}</p>;
 if(!s)return <p className="dz-muted">{t('Updates work for projects with a package.json, Cargo.toml or requirements.txt. Ask in a chat for other technologies.')}</p>;
 const look=async()=>{setBusy('look');await act(()=>work({do:'look_for_updates',project_id:p.id}));setBusy('');state.reload()};
 const prepare=async(x:Package,to:string,place='')=>{setBusy(place+x.name);await act(async()=>{await work({do:'prepare_update',project_id:p.id,name:x.name,to,place});toast(t('The change waits for your approval above.'),'success')});setBusy('')};

 const list=(all:Package[],stuck:boolean,place='')=><><div className="dz-list">{all.map(x=><div className="dz-list-row" key={x.name}><Icon name={x.vulnerable?'alert':'file'}/><span><strong dir="ltr">{x.name} {x.installed||x.wanted}</strong><small>{[x.dev&&t('for development'),x.vulnerable&&t('known vulnerability'),x.scripts&&t('runs a script when installed'),x.error&&explain(x.error)].filter(Boolean).join(' · ')}</small></span>
    {x.compatible&&<Button disabled={!!busy||stuck} onClick={()=>void prepare(x,x.compatible!,place)}>{busy===place+x.name?t('Preparing…'):t('Update to {version}',{version:x.compatible})}</Button>}
    {x.newest&&x.newest!==x.compatible&&<Button kind="ghost" disabled={!!busy||stuck} title={t('A new main version may need changes in your code.')} onClick={()=>void prepare(x,x.newest!,place)}>{t('New main version {version}',{version:x.newest})}</Button>}</div>)}</div>
  {!all.length&&!stuck&&<p className="dz-muted">{t('None detected')}</p>}</>;
 return <><p className="dz-muted">{t('One package at a time. DAKZO works out the new lock file itself, so no package code runs. Packages that run scripts when installed, or have known vulnerabilities, are refused.')}</p>
  <div className="dz-row"><Button icon="search" disabled={!!busy} onClick={()=>{if(s.online)void look();else void confirm({title:t('Look for updates online?'),body:t('The names of this project’s public packages are sent to their public registry (registry.npmjs.org for npm, index.crates.io for Rust, pypi.org for Python), and before an update their versions to osv.dev. Nothing else is sent. It is free.'),action:t('Allow for this project')}).then(ok=>{if(ok)void look()})}}>{busy==='look'?t('Looking…'):t('Look for updates')}</Button>{s.looked_ms&&<span className="dz-muted">{date(s.looked_ms)}</span>}</div>
  {s.npm&&<>{s.others.length>0&&<h3>{t('Packages in {file}',{file:'package.json'})}</h3>}{s.lock!=='ok'&&<p className="dz-warn"><Icon name="alert"/><span>{s.lock==='missing'?t('There is no package-lock.json. Create one with npm first.'):explain('UPDATE_LOCK_FORMAT')}</span></p>}{list(s.packages,s.lock!=='ok')}</>}
  {s.others.map(o=><React.Fragment key={o.id}><h3>{t('Packages in {file}',{file:o.file})}</h3>{o.problem&&<p className="dz-warn"><Icon name="alert"/><span>{explain(o.problem)}</span></p>}{list(o.packages,!!o.problem,o.id)}</React.Fragment>)}
  <AddPackage p={p} online={s.online} places={[...(s.npm?[{id:'',file:'package.json'}]:[]),...s.others.filter(o=>!o.problem)]}/></>;
}
