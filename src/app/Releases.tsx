import React,{useState} from 'react';
import {date,explain,label,t} from './i18n';
import {deploymentSettings,deploymentSubmission} from './deployment-settings';
import {drafts} from './Composer';
import {draftScope} from './composer-state';
import type {Target} from './Hosting';
import {Rollback} from './Rollback';
import {ask} from './Services';
import {Button,Dialog,Field,Icon,Menu,Switch,useAct,useApp,useLoad} from './ui';

type Cause={kind?:string;name?:string;needs?:string[];settings?:Record<string,string>;code?:boolean;evidence?:string[]};
type Release={id:string;external_id:string;revision:string;settings:Record<string,string>;status:string;health:string;cause:Cause;created_ms:number};
const FAULTS=['','missing_setting','wrong_port','out_of_memory','missing_module','failed_migration','unhealthy','broken_now'];

export function why(c:Cause):string{
 switch(c.kind){
  case 'missing_setting':return t('The setting {name} is missing.',{name:c.name??''});
  case 'wrong_port':return t('The app does not listen on the port the provider expects.');
  case 'out_of_memory':return t('The app ran out of memory.');
  case 'missing_module':return t('The package {name} is used but not installed. This needs a change in the code.',{name:c.name??''});
  case 'failed_migration':return t('A database migration failed. This needs a change in the code.');
  case 'lock_file':case 'wrong_engine':case 'code_error':case 'wrong_command':case 'no_database':case 'no_space':return label(`cause_${c.kind}`);
  default:return t('The log does not show a cause DAKZO knows.');
 }
}
/** Asks for the exact revision and settings; the result is a question for approval, not a deployment. */
function Deploy({x,start,close,done}:{x:Target;start:{revision:string;settings:Record<string,string>};close:()=>void;done:()=>void}){
 const {toast}=useApp(),act=useAct(),[revision,setRevision]=useState(start.revision),[rows,setRows]=useState<[string,string][]>(Object.entries(start.settings));
 const settings=deploymentSettings(rows),[submission]=useState(deploymentSubmission),[busy,setBusy]=useState(false);
 const edit=(i:number,at:0|1,v:string)=>setRows(rows.map((r,n)=>n===i?(at?[r[0],v]:[v,r[1]]):r));
 return <Dialog title={t('Deploy to {name}',{name:x.name})} onClose={()=>{if(!submission.busy)close()}}>
  <Field label={t('Commit or branch')} hint={t('Empty means the current commit of the project.')}><input className="dz-input" name="revision" dir="ltr" disabled={busy} value={revision} onChange={e=>setRevision(e.target.value)}/></Field>
  <h3>{t('Settings to change')}</h3><p className="dz-muted">{t('Values are kept only until you decide and are never saved by DAKZO.')}</p>
  {rows.map((r,i)=><div className="dz-row dz-setting" key={i}><input className="dz-input" dir="ltr" disabled={busy} value={r[0]} aria-label={t('Name')} onChange={e=>edit(i,0,e.target.value)}/><input className="dz-input dz-grow" dir="ltr" type={['PORT','NODE_ENV','NODE_OPTIONS','LOG_LEVEL'].includes(r[0])?'text':'password'} autoComplete="off" disabled={busy} value={r[1]} aria-label={t('Value')} onChange={e=>edit(i,1,e.target.value)}/><Button kind="ghost" icon="x" label={t('Remove')} disabled={busy} onClick={()=>setRows(rows.filter((_,n)=>n!==i))}/></div>)}
  <Button kind="ghost" icon="plus" disabled={busy} onClick={()=>setRows([...rows,['','']])}>{t('Add a setting')}</Button>
  {x.environment==='production'&&<p className="dz-muted">{t('Production accepts only a commit and settings that already ran healthy in staging.')}</p>}
  {!settings&&<p role="alert" className="dz-warn">{explain('RELEASE_SETTINGS_REJECTED')}</p>}
  <footer className="dz-actions"><Button disabled={busy} onClick={()=>{if(!submission.busy)close()}}>{t('Cancel')}</Button><Button kind="primary" disabled={!settings||busy} onClick={()=>{if(!settings)return;void act(()=>submission.run(async()=>{setBusy(true);try{const r=await ask<{action_id:string|null}>({do:'deploy',id:x.id,revision,settings});if(!r.action_id)toast(t('Deployed without asking, as you chose for this place.'));done();close()}finally{setBusy(false)}}))}}>{t('Prepare deployment')}</Button></footer>
 </Dialog>;
}
export function Releases({x,turn,changed,logs,direct}:{x:Target;turn:number;changed:()=>void;logs:(release:string)=>void;direct:boolean}){
 const {go}=useApp(),act=useAct(),[start,setStart]=useState<{revision:string;settings:Record<string,string>}|null>(null);
 const list=useLoad(()=>ask<Release[]>({do:'releases',id:x.id}),[x.id,turn]),all=list.data??[],newest=all[0];
 const inChat=(r:Release)=>{
  const key=draftScope(null,x.project_id),old=drafts.get(key).text.trimEnd(),text=`${t('A deployment failed. Find the cause in the project and fix it:')} ${why(r.cause)}\n${(r.cause.evidence??[]).join('\n')}`;
  drafts.write(key,old?`${old}\n\n${text}`:text);go({view:'chat',id:null,project:x.project_id});
 };
 const fix=(r:Release)=>setStart({revision:r.revision,settings:{...r.cause.settings,...Object.fromEntries((r.cause.needs??[]).map(n=>[n,'']))}});
 return <div className="dz-releases">
  {newest?.status==='failed'&&<div className="dz-cause" role="status"><strong>{why(newest.cause)}</strong>{!!newest.cause.evidence?.length&&<pre dir="ltr">{newest.cause.evidence.join('\n')}</pre>}<div className="dz-row">{newest.cause.settings||newest.cause.needs?<Button onClick={()=>fix(newest)}>{x.environment==='production'?t('Prepare the fix'):t('Try the fix here')}</Button>:<Button onClick={()=>inChat(newest)}>{t('Fix it in a chat')}</Button>}</div></div>}
  <div className="dz-list">{all.slice(0,5).map(r=><div className="dz-list-row" key={r.id}><span><bdi dir="ltr">{r.revision.slice(0,12)}</bdi><small>{date(r.created_ms)}{Object.keys(r.settings).length>0&&<> · <bdi dir="ltr">{Object.keys(r.settings).join(', ')}</bdi></>}</small></span><small>{label(`release_${r.status}`)}{r.health!=='unknown'&&` · ${label(`health_${r.health}`)}`}</small><Button kind="ghost" onClick={()=>logs(r.external_id)}>{t('Logs')}</Button></div>)}</div>
  <div className="dz-row"><Button onClick={()=>setStart({revision:'',settings:{}})}>{t('Deploy')}</Button><Menu label={t('Practice a failure')} text={t('Practice a failure')} items={FAULTS.map(f=>({label:f?label(`fault_${f}`):t('No failure'),run:()=>void act(async()=>{await ask({do:'practice_fault',id:x.id,fault:f});changed()})}))}/>{x.environment==='production'&&<Button kind="ghost" onClick={()=>void act(async()=>{await ask({do:'practice_auto',id:x.id,on:!direct});changed()})}>{direct?t('Provider: stop deploying pushes'):t('Provider: deploy every push')}</Button>}</div>
  {direct&&x.environment==='production'&&<p className="dz-warn"><Icon name="alert"/><span>{t('The provider itself deploys every push to this branch to production. DAKZO refuses such pushes, because they would skip your approval.')}</span></p>}
  {x.environment!=='production'&&x.branch&&<Switch label={t('Deploy confirmed pushes without asking')} hint={t('Only here, only for {branch}. Secret settings are still asked for. Production always asks.',{branch:x.branch})} on={!!x.automatic} change={on=>void act(async()=>{await ask({do:'automatic',id:x.id,on});changed()})}/>}
  {all.length>0&&<Rollback x={x} turn={turn} changed={changed}/>}
  {start&&<Deploy x={x} start={start} close={()=>setStart(null)} done={changed}/>}
 </div>;
}
