import React,{useState} from 'react';
import {call} from './api';
import {bytes} from './logic';
import {date,label,t} from './i18n';
import {Button,Dialog,Failed,Field,Icon,useAct,useApp,useLoad} from './ui';

type File={name:string;size:number;modified_ms:number};
type Chat={key:string;source:string;title:string;messages:number;updated_ms:number;redacted:boolean;state:'new'|'same'|'changed'|'files';files:number;missing:number};

function Choose({name,back,done}:{name:string;back:()=>void;done:()=>void}){
 const {projects,reload,toast}=useApp(),act=useAct();
 const found=useLoad(()=>call<{chats:Chat[];empty:number}>('import_preview',{name}),[name]);
 // Everything that is not here yet is selected until the owner changes it.
 const [changed,setChanged]=useState<Set<string>|null>(null),[query,setQuery]=useState(''),[project,setProject]=useState(''),[busy,setBusy]=useState(false);
 const open=(found.data?.chats??[]).filter(c=>c.state!=='same'),picked=changed??new Set(open.map(c=>c.key));
 const words=query.trim().toLowerCase(),shown=(found.data?.chats??[]).filter(c=>c.title.toLowerCase().includes(words)),usable=shown.filter(c=>c.state!=='same');
 const all=usable.length>0&&usable.every(c=>picked.has(c.key));
 const set=(keys:string[],on:boolean)=>{const next=new Set(picked);for(const k of keys)if(on)next.add(k);else next.delete(k);setChanged(next)};
 const run=async()=>{
  setBusy(true);
  await act(async()=>{const r=await call<{added:number;files:number}>('import_chats',{name,keys:[...picked],project_id:project||null});await reload();toast(r.files?t('Chats imported: {n}, with {files} files',{n:r.added,files:r.files}):t('Chats imported: {n}',{n:r.added}),'success');done()});
  setBusy(false);
 };
 if(found.error)return <><Failed text={found.error} retry={found.reload}/><footer className="dz-actions"><Button onClick={back}>{t('Back')}</Button></footer></>;
 if(!found.data)return <p role="status">{t('Reading the export…')}</p>;
 return <>
  <input className="dz-input dz-search" type="search" value={query} onChange={e=>setQuery(e.target.value)} placeholder={t('Search chats')} aria-label={t('Search chats')}/>
  <label className="dz-inline"><input type="checkbox" checked={all} disabled={!usable.length} onChange={()=>set(usable.map(c=>c.key),!all)}/>{t('Select all')} · {t('{n} selected',{n:picked.size})}</label>
  <div className="dz-list dz-import">{shown.slice(0,300).map(c=><label className="dz-list-row" key={c.source+c.key}><input type="checkbox" checked={picked.has(c.key)} disabled={c.state==='same'} onChange={e=>set([c.key],e.target.checked)}/><span><strong dir="auto">{c.title||t('Untitled chat')}</strong><small>{c.source} · {t('Messages: {n}',{n:c.messages})}{c.updated_ms>0&&<> · {date(c.updated_ms)}</>}{c.state!=='new'&&<> · {label(`import_${c.state}`)}</>}{c.files>0&&<> · {t('Files that come along: {n}',{n:c.files})}</>}{c.missing>0&&<> · {t('Files that are not in the export: {n}',{n:c.missing})}</>}{c.redacted&&<> · {t('Secrets will be hidden')}</>}</small></span></label>)}</div>
  {shown.length>300&&<p className="dz-muted">{t('Showing 300 of {n}. Search to find others.',{n:shown.length})}</p>}
  {projects.length>0&&<Field label={t('Add to project')}><select className="dz-input" value={project} onChange={e=>setProject(e.target.value)}><option value="">{t('No project')}</option>{projects.map(p=><option key={p.id} value={p.id}>{p.name}</option>)}</select></Field>}
  <footer className="dz-actions"><Button disabled={busy} onClick={back}>{t('Back')}</Button><Button kind="primary" disabled={busy||!picked.size} onClick={()=>void run()}>{busy?t('Working…'):t('Import')}</Button></footer>
 </>;
}
export function ImportChats({close}:{close:()=>void}){
 const [name,setName]=useState<string|null>(null),files=useLoad(()=>call<File[]>('import_files'),[]);
 return <Dialog wide title={t('Import chats')} onClose={close}>{name?<Choose name={name} back={()=>setName(null)} done={close}/>:<>
  <p>{t('Export your data in ChatGPT or Claude, save the file in Downloads, then choose it here. It is read on this computer and is not changed.')}</p>
  {files.error&&<Failed text={files.error} retry={files.reload}/>}
  {files.data?.length===0&&<p className="dz-muted">{t('No ZIP or JSON files in Downloads')}</p>}
  <div className="dz-list">{files.data?.map(f=><button type="button" className="dz-list-row" key={f.name} onClick={()=>setName(f.name)}><Icon name="file"/><span><strong dir="auto">{f.name}</strong><small>{bytes(f.size)} · {date(f.modified_ms)}</small></span></button>)}</div>
  <footer className="dz-actions"><Button icon="retry" onClick={files.reload}>{t('Check again')}</Button></footer></>}</Dialog>;
}
