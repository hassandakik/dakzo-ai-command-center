import React,{useState} from 'react';
import {t} from './i18n';
import {work} from './ProjectTools';
import {Button,Dialog,Failed,Field,Icon,useAct,useLoad} from './ui';

type Adapter={name:string;files:string[];build:string;test:string;run:string;packages:string[];tests:string[]};
const EMPTY={name:'',files:'',build:'',test:'',run:'',packages:'',tests:''};
const words=(s:string)=>s.split(/[\s,]+/).filter(Boolean);
/** Technologies DAKZO recognises: the built-in ones and those of the owner. */
export function Adapters({changed}:{changed:()=>void}){
 const act=useAct(),state=useLoad(()=>work<{own:Adapter[];built_in:Adapter[]}>({do:'adapters'}),[]),s=state.data;
 const [edit,setEdit]=useState<{at:number;v:typeof EMPTY}|null>(null);
 if(!s)return state.error?<Failed text={state.error} retry={state.reload}/>:null;
 const save=(adapters:Adapter[])=>act(async()=>{await work({do:'save_adapters',adapters});state.reload();changed();return true});
 const open=(a:Adapter,at:number)=>setEdit({at,v:{...a,files:a.files.join(' '),packages:a.packages.join(' '),tests:a.tests.join(' ')}});
 const line=(a:Adapter)=><><strong>{a.name}</strong><small dir="ltr">{[a.files.join(' '),a.build,a.test,a.run].filter(Boolean).join(' · ')}</small></>;
 return <details className="dz-adapters"><summary>{t('Technologies DAKZO recognises')} ({s.own.length+s.built_in.length})</summary><p className="dz-muted">{t('Add your own with the files that give it away and its commands. One with the name of a built-in technology replaces it. DAKZO runs these commands only in the verified isolated sandbox.')}</p>
  {s.own.map((a,i)=><div className="dz-list-row" key={a.name}><Icon name="file"/><span>{line(a)}</span><Button kind="ghost" onClick={()=>open(a,i)}>{t('Edit')}</Button><Button kind="ghost" onClick={()=>void save(s.own.filter((_,n)=>n!==i))}>{t('Delete')}</Button></div>)}
  <Button onClick={()=>setEdit({at:-1,v:EMPTY})}>{t('Add a technology')}</Button>
  <details><summary>{t('Built in')}</summary>{s.built_in.map(a=><div className="dz-list-row" key={a.name}><Icon name="file"/><span>{line(a)}</span></div>)}</details>
  {edit&&<Dialog title={t('Add a technology')} onClose={()=>setEdit(null)}><form onSubmit={e=>{e.preventDefault();const a:Adapter={...edit.v,name:edit.v.name.trim(),files:words(edit.v.files),packages:words(edit.v.packages),tests:words(edit.v.tests)};void save(edit.at<0?[...s.own,a]:s.own.map((x,n)=>n===edit.at?a:x)).then(ok=>{if(ok)setEdit(null)})}}>
   {([['name',t('Name'),''],['files',t('Files that give it away'),t('File names or endings such as *.csproj, separated by spaces.')],['packages',t('Only with these packages'),t('For frameworks: one of these must be named in the file. May stay empty.')],['build',t('Build command'),''],['test',t('Test command'),''],['run',t('Start command'),''],['tests',t('Test files'),t('Patterns such as **/*_check.zig')]] as const).map(([k,name,hint])=><Field label={name} hint={hint||undefined} key={k}><input className="dz-input" name={k} dir={k==='name'?'auto':'ltr'} required={k==='name'||k==='files'} value={edit.v[k]} onChange={e=>setEdit({...edit,v:{...edit.v,[k]:e.target.value}})}/></Field>)}
   <footer className="dz-actions"><Button onClick={()=>setEdit(null)}>{t('Cancel')}</Button><Button kind="primary" type="submit">{t('Save')}</Button></footer></form></Dialog>}
 </details>;
}
