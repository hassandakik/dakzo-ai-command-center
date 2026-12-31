import React,{useLayoutEffect,useState} from 'react';
import {cleanupKey as key,cleanupConfirmed,cleanupSession,type CleanupFinding as Found,type CleanupScan} from './cleanup-session';
import {label,t} from './i18n';
import {work,type Tool} from './ProjectTools';
import {Button,Field,Icon,useAct,useApp} from './ui';

export function Cleanup({p}:Tool){return <ScopedCleanup key={p.id} p={p}/>;}
function ScopedCleanup({p}:Tool){
 const {status,toast}=useApp(),act=useAct(),[report,setReport]=useState(''),[scan,setScan]=useState<CleanupScan|null>(null),[chosen,setChosen]=useState<string[]>([]),[busy,setBusy]=useState(false),[session]=useState(cleanupSession);
 useLayoutEffect(()=>session.mount(),[session]);
 const found=scan?.findings??null,sure=cleanupConfirmed(found??[]),rest=(found??[]).filter(f=>!sure.includes(f));
 const clear=()=>{setScan(null);setChosen([])};
 const look=async()=>{
  if(session.busy)return;
  clear();setBusy(true);
  try{setScan(await session.scan(report,()=>act(()=>work<Found[]>({do:'cleanup',project_id:p.id,report}))))}
  finally{setBusy(false)}
 };
 const remove=async()=>{
  if(session.busy||status.blocked||!scan||scan.report!==report||!chosen.length)return;
  setBusy(true);clear();
  try{if(await session.prepare(scan,chosen,(used,selection)=>act(()=>work({do:'remove_unused',project_id:p.id,report:used,chosen:selection}))))toast(t('The change waits for your approval above.'),'success')}
  finally{setBusy(false)}
 };
 const row=(f:Found,pick?:boolean)=><label className="dz-list-row" key={`${key(f)}:${f.line}`}>{pick?<input type="checkbox" name="unused" disabled={busy} checked={chosen.includes(key(f))} onChange={e=>setChosen(e.target.checked?[...chosen,key(f)]:chosen.filter(k=>k!==key(f)))}/>:<Icon name="shield"/>}<span><strong dir="ltr">{f.name}</strong><small><bdi dir="ltr">{f.path}:{f.line}</bdi> · {t('{n} lines',{n:f.lines})} · {label(`unused_${!pick&&f.state==='confirmed'?'unclear':f.state}`)}</small></span></label>;
 return <><p className="dz-muted">{t('Finds functions and values nobody uses. Only what is certain can be removed, and only after your approval. A coverage report shows what really ran.')}</p>
  <Field label={t('Coverage report (optional)')} hint={t('An lcov or Cobertura file inside the project, made after the last change.')}><input className="dz-input" name="coverage" dir="ltr" value={report} onChange={e=>{session.invalidate();clear();setReport(e.target.value)}} placeholder="coverage/lcov.info"/></Field>
  <Button disabled={busy} onClick={()=>void look()}>{busy?t('Working…'):t('Look for unused code')}</Button>
  {found&&<>{!found.length&&<p className="dz-ok"><Icon name="check"/><span>{t('Nothing unused was found.')}</span></p>}
   {!!sure.length&&<><h4>{t('Can be removed')}</h4><div className="dz-list">{sure.map(f=>row(f,true))}</div><Button kind="primary" disabled={busy||!chosen.length||!!status.blocked} onClick={()=>void remove()}>{t('Prepare the removal')}</Button></>}
   {!!rest.length&&<details><summary>{t('Stays ({n})',{n:rest.length})}</summary><div className="dz-list">{rest.map(f=>row(f))}</div></details>}</>}
 </>;
}
