import React,{useState} from 'react';
import {call} from './api';
import {bytes} from './logic';
import {date,t} from './i18n';
import {Button,Failed,Field,Icon,useAct,useApp,useLoad} from './ui';

type Own={chats:number;attachments:number;artifacts:number;undo:number;saves:number;free:number|null};
type Uses={own:number;known:boolean;total:number;limit:number;over:boolean;models:{name:string;size:number;last_ms:number|null}[];workspaces:{id:string;name:string;project:string;there:boolean;size:number;finished:boolean}[]};
/** What takes space, the limits the owner sets, and what can go. */
export function Storage(){
 const {settings,setSetting,confirm,toast,status}=useApp(),act=useAct(),own=useLoad(()=>call<Own>('storage'),[]),uses=useLoad(()=>call<Uses>('space'),[settings.space_gb]),[busy,setBusy]=useState(false),s=own.data,u=uses.data;
 const work=async(run:()=>Promise<void>)=>{setBusy(true);await act(run);setBusy(false);uses.reload()};
 const remove=(m:Uses['models'][number])=>void confirm({title:t('Remove this AI model?'),body:t('{model} is deleted from this computer and frees {size}. Other programs that use it lose it too. You can download it again with Ollama.',{model:m.name,size:bytes(m.size)}),action:t('Remove model'),danger:true}).then(ok=>{if(ok)void work(async()=>{await call('delete_model',{name:m.name});toast(t('Model removed'),'success')})});
 const finished=u?.workspaces.filter(w=>w.finished)??[],blocked=busy||!!status.blocked;
 return <div className="dz-space"><h3>{t('Storage')}</h3>
  <Field label={t('Space for automatic backups')} hint={t('The oldest automatic ones go first. The two newest and those you made always stay.')}><select className="dz-input dz-backup-mb" value={settings.backup_mb||'0'} onChange={e=>void setSetting('backup_mb',e.target.value)}><option value="0">{t('No limit')}</option>{['500','2000','10000'].map(m=><option key={m} value={m}>{bytes(Number(m)*1048576)}</option>)}</select></Field>
  <Field label={t('Tell me when everything together takes more than')} hint={t('Counts DAKZO’s data, AI models and workspaces. Nothing is deleted by itself.')}><select className="dz-input dz-space-gb" value={settings.space_gb||'0'} onChange={e=>void setSetting('space_gb',e.target.value)}><option value="0">{t('No limit')}</option>{['20','50','100','200'].map(g=><option key={g} value={g}>{bytes(Number(g)*1073741824)}</option>)}</select></Field>
  {s&&<dl className="dz-facts">{([['Chats, memory and settings',s.chats],['Attachments',s.attachments],['Saved files',s.artifacts],['Copies for undo',s.undo],['Backups',s.saves],...(u?[['AI models',u.models.reduce((a,m)=>a+m.size,0)],['Workspaces',u.workspaces.reduce((a,w)=>a+w.size,0)]] as const:[]),['Free on this disk',s.free]] as [string,number|null][]).map(([name,n])=>n!==null&&<div key={name}><dt>{t(name)}</dt><dd>{bytes(n)}</dd></div>)}</dl>}
  {uses.error&&<Failed text={uses.error} retry={uses.reload}/>}
  {u?.over&&<p className="dz-warn"><Icon name="alert"/><span>{t('Together this is {total}, more than your limit of {limit}.',{total:bytes(u.total),limit:bytes(u.limit)})}</span></p>}
  {u&&!u.known&&<p className="dz-muted">{t('Ollama is not running, so AI models are not counted.')}</p>}
  {!!u?.models.length&&<div className="dz-list dz-models">{u.models.map(m=><div className="dz-list-row" key={m.name}><span><strong dir="ltr">{m.name}</strong><small>{bytes(m.size)} · {m.last_ms?t('Last used {time}',{time:date(m.last_ms)}):t('Not used in DAKZO yet')}</small></span><Button kind="ghost" disabled={blocked} onClick={()=>remove(m)}>{t('Remove model')}</Button></div>)}</div>}
  {!!finished.length&&<div className="dz-row dz-finished"><span className="dz-grow">{t('{n} workspaces are finished and merged and take {size}.',{n:finished.length,size:bytes(finished.reduce((a,w)=>a+w.size,0))})} <span dir="auto">{finished.map(w=>w.name).join(', ')}</span></span><Button disabled={blocked} onClick={()=>void work(async()=>{const r=await call<{closed:number}>('close_finished');toast(t('{n} workspaces closed. Their branches stay in Git.',{n:r.closed}),'success')})}>{t('Close finished workspaces')}</Button></div>}
 </div>;
}
