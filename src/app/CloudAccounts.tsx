import React,{useState} from 'react';
import {t} from './i18n';
import {dollars} from './money';
import {useAccounts} from './CloudAsk';
import {work} from './ProjectTools';
import {Account,Spend} from './Cloud';
import {Failed,Icon,Switch,useAct,useApp} from './ui';

/** All cloud AIs in one place: keys, models, limit, and what each service and project cost. */
export function CloudAccounts(){
 const {status,projects,go}=useApp(),act=useAct(),state=useAccounts(),[busy,setBusy]=useState(false),a=state.data;
 if(!a)return state.error?<Failed text={state.error} retry={state.reload}/>:null;
 const run=async(f:()=>Promise<unknown>)=>{setBusy(true);const ok=await act(async()=>{await f();return true});setBusy(false);state.reload();return !!ok};
 const names=a.online.services.filter(s=>s.connected).map(s=>s.name).join(', ');
 return <section className="dz-connection dz-cloud-accounts"><Icon name="spark" size={22}/><div><h2>{t('Cloud AI')}<span className={`dz-tag is-${a.connected?'on':'off'}`}>{a.connected?t('Connected'):t('With your own key')}</span></h2>
  <p>{a.connected?t('Connected: {names}. You can choose them in a chat under the AI model. Each text is shown and sent only after you approve it.',{names}):t('Claude, ChatGPT, Grok, DeepSeek, Gemini and Groq can be connected with a key of your own. Then you can choose them in a chat under the AI model. Each text is shown and sent only after you approve it.')}</p>
  {!a.on&&<p className="dz-warn"><Icon name="alert"/><span>{t('Questions for a cloud AI are switched off.')} <button type="button" className="dz-link" onClick={()=>go({view:'security'})}>{t('Open the permissions')}</button></span></p>}
  {a.near&&<p className="dz-warn" role="status"><Icon name="alert"/><span>{t('Four fifths of your monthly limit or more are used: {spent} of {limit}.',{spent:dollars(a.online.spent),limit:dollars(a.online.limit)})}</span></p>}
  {a.online.services.map(x=><Account key={x.id} x={x} on={a.on} busy={busy} run={run} blocked={!!status.blocked}/>)}
  <Spend online={a.online} busy={busy} run={run}/>
  {a.connected&&<div className="dz-advise"><Switch label={t('Suggest a cloud AI for hard questions')} hint={t('Only with the automatic model. You see why, what it costs at most and the exact text, and can always answer on this computer.')} on={a.advice!==false} change={on=>void run(()=>work({do:'set_cloud_advice',on}))}/>
   <p className="dz-muted" data-wide={a.wide}>{t('Up to {n} questions can be on their way at once right now, and {m} are. DAKZO lowers this when memory, battery or your limit runs short.',{n:a.wide??1,m:a.on_way??0})}</p></div>}
  <div className="dz-costs"><h3>{t('Costs this month')}</h3>{!a.by_project.length?<p className="dz-muted">{t('Nothing was spent this month.')}</p>:<div className="dz-columns">
   <table><caption>{t('By service')}</caption><tbody>{a.by_service.map(s=><tr key={s.id}><th scope="row">{s.name}</th><td>{dollars(s.cost)}</td></tr>)}</tbody></table>
   <table><caption>{t('By project')}</caption><tbody>{a.by_project.map(p=><tr key={p.project_id}><th scope="row" title={p.services.map(s=>`${s.name}: ${dollars(s.cost)}`).join('\n')}><bdi>{p.project_id?projects.find(x=>x.id===p.project_id)?.name??p.name??t('A removed project'):t('Chats without a project')}</bdi></th><td>{dollars(p.cost)}</td></tr>)}</tbody></table></div>}
   {a.months.length>1&&<table><caption>{t('Earlier months')}</caption><tbody>{a.months.filter(m=>m.month!==a.month).map(m=><tr key={m.month}><th scope="row"><bdi dir="ltr">{m.month}</bdi></th><td>{dollars(m.cost)}</td></tr>)}</tbody></table>}</div>
 </div></section>;
}
