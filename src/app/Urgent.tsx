import React,{useState} from 'react';
import {describe,type Finding} from './Check';
import {t} from './i18n';
import {work} from './ProjectTools';
import {Button,Failed,Icon,useAct,useApp,useLoad} from './ui';

type Row={project_id:string;project:string;finding:Finding;passed:boolean;conversation_id:string|null};
const say=(f:Finding)=>f.kind==='case'?[f.note,'']:describe(f);
/** Serious security problems, above all other work. */
export function Urgent(){
 const {version,status,go}=useApp(),act=useAct(),all=useLoad(()=>work<Row[]>({do:'urgent'}),[version]),[busy,setBusy]=useState(false);
 const run=async(f:()=>Promise<unknown>)=>{setBusy(true);await act(f);setBusy(false);all.reload()};
 if(all.error)return <Failed text={all.error} retry={all.reload}/>;
 if(!all.data?.length)return null;
 const repair=(r:Row)=>run(async()=>{const [what,why]=say(r.finding),where=r.finding.path?`${r.finding.path}${r.finding.line?`:${r.finding.line}`:''}`:'';const s=await work<{conversation_id:string}>({do:'repair_first',project_id:r.project_id,key:r.finding.key,text:`${t('Repair this security problem first. Never repeat the secret itself.')}\n\n${[what,where,why].filter(Boolean).join('\n')}`});go({view:'chat',id:s.conversation_id})});
 return <section className="dz-urgent"><h2>{t('Security first')}</h2><p className="dz-muted">{t('A repair takes the next free place. Tasks that would change the project by themselves wait until you decide. Your own chats go on.')}</p>
  <div className="dz-list">{all.data.map(r=>{const [what,why]=say(r.finding);return <div className="dz-list-row" key={r.project_id+r.finding.key}><Icon name="shield"/><span><strong dir="auto">{what}</strong><small><bdi>{r.project}</bdi>{r.finding.path&&<> · <bdi dir="ltr">{r.finding.path}{r.finding.line?`:${r.finding.line}`:''}</bdi></>}{why&&<> · {why}</>}{r.passed&&<> · {t('other work goes on')}</>}</small></span>
   {r.conversation_id&&<Button onClick={()=>go({view:'chat',id:r.conversation_id!})}>{t('Open the repair')}</Button>}<Button kind={r.conversation_id?undefined:'primary'} disabled={busy||!!status.blocked} onClick={()=>void repair(r)}>{r.conversation_id?t('Repair again'):t('Repair first')}</Button><Button disabled={busy} onClick={()=>void run(()=>work({do:'pass_urgent',project_id:r.project_id,key:r.finding.key,on:!r.passed}))}>{r.passed?t('Hold other work again'):t('Let other work go on')}</Button></div>})}</div></section>;
}
