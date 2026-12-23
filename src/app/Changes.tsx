import React from 'react';
import {date,label,t} from './i18n';
import {work} from './ProjectTools';
import {Button,Failed,Icon,Switch,useAct,useApp,useLoad,type Route} from './ui';

type Change={id:string;kind:string;level:string;project:string|null;project_id:string|null;created_ms:number;data:{what:string;detail:string;answer:string}};
type State={on:boolean;looked_ms:number|null;watched:{models:number;places:number;problems:number;tests:number};changes:Change[]};
/** What DAKZO depends on and how it changed; only what was really compared. */
export function Changes(){
 const {version,go}=useApp(),act=useAct(),state=useLoad(()=>work<State>({do:'monitor'}),[version]),s=state.data;
 const where=(c:Change):Route|null=>['look_hosting','rollback_waits','rolled_back'].includes(c.data.answer)?{view:'services'}:['look_project','look_tests','proposal_waits'].includes(c.data.answer)&&c.project_id?{view:'projects',id:c.project_id}:c.data.answer==='choose_model'?{view:'settings'}:null;
 return <section><h2>{t('Changes around DAKZO')}</h2><p className="dz-muted">{t('Once an hour DAKZO compares local models, connected places, known problems and saved tests with the hour before. Nothing new goes online for it. Connected places are simulated for now.')}</p>
  {state.error&&<Failed text={state.error} retry={state.reload}/>}
  {s&&<><Switch label={t('Watch for changes')} on={s.on} change={on=>void act(async()=>{await work({do:'save_monitor',on});state.reload()})}/>
   <p className="dz-muted" role="status">{s.looked_ms?`${t('Last compared')}: ${date(s.looked_ms)} · ${t('{a} models, {b} places, {c} open problems, {d} tests',{a:s.watched.models,b:s.watched.places,c:s.watched.problems,d:s.watched.tests})}`:t('Not compared yet.')}</p>
   <Button onClick={()=>void act(async()=>{await work({do:'look_around'});state.reload()})}>{t('Compare now')}</Button>
   <div className="dz-list">{s.changes.map(c=>{const to=where(c);return <div className="dz-list-row" key={c.id}><Icon name={c.level==='info'?'check':'alert'}/><span><strong>{label(`change_${c.kind}`)}: <bdi>{c.data.what}</bdi></strong><small>{c.project&&<><bdi>{c.project}</bdi> · </>}{c.kind==='problem_new'?label(c.data.detail):<bdi>{c.data.detail}</bdi>}{c.data.answer!=='none'&&<> {label(`answer_${c.data.answer}`)}</>}</small></span>{to&&<Button kind="ghost" onClick={()=>go(to)}>{t('Look')}</Button>}<small>{date(c.created_ms)}</small></div>})}</div>
   {!s.changes.length&&<p className="dz-muted">{t('No change noticed.')}</p>}</>}</section>;
}
