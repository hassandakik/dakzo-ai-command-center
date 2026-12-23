import React,{useState} from 'react';
import {label,t} from './i18n';
import {work,type Tool} from './ProjectTools';
import {Button,Field,Icon,useAct,useApp} from './ui';

type Found={path:string;line:number;name:string;state:'confirmed'|'looked_up'|'exported'|'framework'|'ran'|'unclear';lines:number};

export function Cleanup({p}:Tool){
 const {status,toast}=useApp(),act=useAct(),[report,setReport]=useState(''),[used,setUsed]=useState(''),[found,setFound]=useState<Found[]|null>(null),[chosen,setChosen]=useState<string[]>([]),[busy,setBusy]=useState(false);
 const key=(f:Found)=>`${f.path}:${f.name}`,sure=(found??[]).filter(f=>f.state==='confirmed'),rest=(found??[]).filter(f=>f.state!=='confirmed');
 const look=async()=>{setBusy(true);const r=await act(()=>work<Found[]>({do:'cleanup',project_id:p.id,report}));setBusy(false);if(r){setFound(r);setUsed(report);setChosen([])}};
 const remove=async()=>{setBusy(true);const r=await act(()=>work({do:'remove_unused',project_id:p.id,report:used,chosen}));setBusy(false);if(r){toast(t('The change waits for your approval above.'),'success');setChosen([])}};
 const row=(f:Found,pick?:boolean)=><label className="dz-list-row" key={key(f)}>{pick?<input type="checkbox" name="unused" checked={chosen.includes(key(f))} onChange={e=>setChosen(e.target.checked?[...chosen,key(f)]:chosen.filter(k=>k!==key(f)))}/>:<Icon name="shield"/>}<span><strong dir="ltr">{f.name}</strong><small><bdi dir="ltr">{f.path}:{f.line}</bdi> · {t('{n} lines',{n:f.lines})} · {label(`unused_${f.state}`)}</small></span></label>;
 return <><p className="dz-muted">{t('Finds functions and values nobody uses. Only what is certain can be removed, and only after your approval. A coverage report shows what really ran.')}</p>
  <Field label={t('Coverage report (optional)')} hint={t('An lcov or Cobertura file inside the project, made after the last change.')}><input className="dz-input" name="coverage" dir="ltr" value={report} onChange={e=>setReport(e.target.value)} placeholder="coverage/lcov.info"/></Field>
  <Button disabled={busy} onClick={()=>void look()}>{busy?t('Working…'):t('Look for unused code')}</Button>
  {found&&<>{!found.length&&<p className="dz-ok"><Icon name="check"/><span>{t('Nothing unused was found.')}</span></p>}
   {!!sure.length&&<><h4>{t('Can be removed')}</h4><div className="dz-list">{sure.map(f=>row(f,true))}</div><Button kind="primary" disabled={busy||!chosen.length||!!status.blocked} onClick={()=>void remove()}>{t('Prepare the removal')}</Button></>}
   {!!rest.length&&<details><summary>{t('Stays ({n})',{n:rest.length})}</summary><div className="dz-list">{rest.map(f=>row(f))}</div></details>}</>}
 </>;
}
