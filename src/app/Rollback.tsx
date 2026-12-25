import React,{useState} from 'react';
import {date,label,t} from './i18n';
import type {Target} from './Hosting';
import {ask} from './Services';
import {Button,Dialog,Field,useAct,useApp,useLoad} from './ui';

export type RollbackPlan={environment:string;resource:string;from_revision:string;revision:string;settings_back:string[];rehearsed_ms:number|null};
export function RollbackDetail({d}:{d:RollbackPlan}){
 return <><dl className="dz-facts"><div><dt>{t('Used for')}</dt><dd>{label(`env_${d.environment}`)}</dd></div><div><dt>{t('Address at the provider')}</dt><dd dir="ltr">{d.resource}</dd></div><div><dt>{t('From')}</dt><dd dir="ltr">{d.from_revision}</dd></div><div><dt>{t('Back to')}</dt><dd dir="ltr">{d.revision}</dd></div><div><dt>{t('Settings that go back too')}</dt><dd dir="ltr">{d.settings_back.join(', ')||'—'}</dd></div><div><dt>{t('Rehearsed in staging')}</dt><dd>{d.rehearsed_ms?date(d.rehearsed_ms):t('Not yet')}</dd></div></dl>
  <p className="dz-muted">{t('The earlier release answered correctly and the provider still has it. Changes to the database are not undone.')}</p></>;
}
type Grant={id:string;kind:string;scope:{target_id?:string};uses:number;used:number;until_ms:number};
export function Rollback({x,turn,changed}:{x:Target;turn:number;changed:()=>void}){
 const {toast}=useApp(),act=useAct(),[open,setOpen]=useState(false),[uses,setUses]=useState(1),[days,setDays]=useState(7);
 const grants=useLoad(()=>ask<Grant[]>({do:'grants',project_id:x.project_id}),[x.project_id,turn]),mine=grants.data?.find(g=>g.kind==='rollback'&&g.scope.target_id===x.id&&g.used<g.uses);
 const plan=(what:'rollback'|'rehearse')=>void act(async()=>{const r=await ask<{action_id:string|null}>({do:what,id:x.id});if(!r.action_id)toast(t('Rehearsal passed'),'success');changed()});
 return <><div className="dz-row"><Button onClick={()=>void act(async()=>{await ask({do:'check_health'});changed()})}>{t('Check health now')}</Button><Button onClick={()=>plan('rollback')}>{t('Go back')}</Button>{x.environment!=='production'?<Button onClick={()=>plan('rehearse')}>{t('Rehearse going back')}</Button>:!mine&&<Button onClick={()=>setOpen(true)}>{t('Allow emergency rollback')}</Button>}</div>
  {mine&&<p className="dz-grant"><span>{t('DAKZO may go back by itself if this release stops answering: {n} more, until {time}.',{n:mine.uses-mine.used,time:date(mine.until_ms)})}</span><Button onClick={()=>void act(async()=>{await ask({do:'revoke',id:mine.id});changed()})}>{t('Withdraw')}</Button></p>}
  {open&&<Dialog title={t('Allow emergency rollback')} onClose={()=>setOpen(false)}><p>{t('Only for {name}, only back to the last release that answered correctly, and only while the current one does not. Everything else still asks you.',{name:x.name})}</p>
   <Field label={t('How often')}><select className="dz-input" value={uses} onChange={e=>setUses(Number(e.target.value))}>{[1,2,3].map(n=><option key={n}>{n}</option>)}</select></Field><Field label={t('For how many days')}><select className="dz-input" value={days} onChange={e=>setDays(Number(e.target.value))}>{[1,7,30].map(n=><option key={n}>{n}</option>)}</select></Field>
   <footer className="dz-actions"><Button onClick={()=>setOpen(false)}>{t('Cancel')}</Button><Button kind="primary" onClick={()=>void act(async()=>{await ask({do:'grant_rollback',id:x.id,uses,days});setOpen(false);changed()})}>{t('Allow')}</Button></footer></Dialog>}
 </>;
}
