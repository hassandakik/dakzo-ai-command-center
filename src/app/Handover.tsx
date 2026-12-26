import React,{useLayoutEffect,useState} from 'react';
import {call} from './api';
import {handoverComparison} from './handover-comparison';
import {date,explain,label,t} from './i18n';
import {CloudAsk,TRIAL,useAccounts,type Shown} from './CloudAsk';
import {dollars} from './money';
import {work} from './ProjectTools';
import {Button,CopyButton,Dialog,Failed,Field,Icon,Switch,useAct,useApp,useLoad} from './ui';

type Passed={id:string;state:'sending'|'done'|'failed';name:string;model:string;created_ms:number;data:{to:string;answer?:string;error?:string;cost?:number;cut?:boolean}};
type Left={what:string;level:string;why:string;count:number};
type Check={checkpoint:'known'|'unknown'|'none';base:'same'|'continued'|'apart'|'missing'|null;lost:string[];decisions:string[];claims:string[];meanwhile:string[];secret:boolean;ok:boolean;commit:'same'|'older'|'elsewhere'|'missing'|'none';claimed:string|null;files:{path:string;state:'same'|'different'|'missing'|'unchecked'}[]};
/** Text for another AI, and a comparison of its answer with the real project. */
export function Handover({id,close,use}:{id:string;close:()=>void;use:(text:string)=>void}){
 const [confidential,setConfidential]=useState(false),given=useLoad(()=>call<{text:string;level:string;left:Left[];hidden:number}>('handover',{id,confidential}),[id,confidential]),act=useAct(),[back,setBack]=useState(''),[busy,setBusy]=useState(false),[comparison]=useState(()=>handoverComparison<Check>());
 const {version}=useApp(),accounts=useAccounts(),passed=useLoad(()=>work<Passed[]>({do:'cloud_handovers',conversation_id:id}),[id,version]),[asking,setAsking]=useState(false);
 useLayoutEffect(()=>()=>comparison.reset(),[comparison]);
 const check=comparison.current(back);
 const compare=async()=>{
  const ticket=comparison.begin(back);if(!ticket)return;setBusy(true);
  try{comparison.finish(ticket,await act(()=>call<Check>('check_handover',{id,text:ticket.text})))}finally{setBusy(false)}
 };
 const commit={same:t('The project is at the commit it names.'),older:t('The project has newer commits than the one it names.'),elsewhere:t('Its commit exists here, but on another branch.'),missing:t('Its commit is not on this computer. Get the latest changes first.'),none:t('It names no commit.')};
 const state={same:t('Matches'),different:t('Different here'),missing:t('Not here'),unchecked:t('Could not be checked')};
 if(asking&&accounts.data)return <CloudAsk title={t('Hand this chat over to a cloud AI')} accounts={accounts.data} history={false} load={to=>work<Shown>({do:'cloud_handover_preview',conversation_id:id,to})} send={async(to,_,digest)=>{await work({do:'cloud_handover_send',conversation_id:id,to,digest});passed.reload()}} close={()=>setAsking(false)}/>;
 const list=passed.data??[];
 return <Dialog wide title={t('Hand over to another AI')} onClose={()=>{comparison.reset();close()}}>
  <p>{t('Read this text, then copy it into the other AI, or let DAKZO send it to a connected cloud AI after you approved it. Passwords and keys it recognises are masked, but check for anything else private.')}</p>
  {given.error?<Failed text={given.error} retry={given.reload}/>:given.data&&<><textarea className="dz-input dz-handover" readOnly rows={10} dir="auto" aria-label={t('Handover text')} value={given.data.text}/>{given.data.left.length>0&&<div className="dz-warn dz-left"><Icon name="alert"/><div><p>{t('Left out because of their data level:')}</p><ul>{given.data.left.map((l,i)=><li key={i}>{label(`handover_${l.what}`)} · {l.count} · {label(`class_${l.level}`)}</li>)}</ul></div></div>}
   {given.data.hidden>0&&<p className="dz-muted">{t('{n} names, addresses and similar were replaced by a mark. DAKZO does not recognise all of them, so please read the text.',{n:given.data.hidden})}</p>}
   {(confidential||given.data.left.some(l=>l.level==='confidential'))&&<Switch label={t('Also hand over confidential text')} hint={t('Only if you may give it to the other AI. Restricted text always stays here.')} on={confidential} change={setConfidential}/>}
   <div className="dz-actions"><CopyButton text={given.data.text} label={t('Copy')}/>{accounts.data?.on&&<Button icon="globe" disabled={list.some(x=>x.state==='sending')} onClick={()=>setAsking(true)}>{t('Send to a cloud AI…')}</Button>}</div></>}
  {list.map(x=><section key={x.id} className="dz-passed" data-state={x.state}><p><strong>{x.data.to===TRIAL?t('Simulated cloud AI'):`${x.name}, ${x.model}`}</strong> <small>{date(x.created_ms)}{x.data.cost?` · ${t('about {cost}',{cost:dollars(x.data.cost)})}`:''}</small></p>{x.state==='sending'&&<p role="status">{t('It is reading the handover…')}</p>}{x.data.error&&<p className="dz-warn"><Icon name="alert"/><span>{explain(x.data.error)}</span></p>}{x.data.cut&&<p className="dz-muted">{t('Not complete: the text was too long.')}</p>}{x.data.answer&&<Button onClick={()=>{comparison.edit();setBack(x.data.answer!)}}>{t('Look at its answer and compare')}</Button>}</section>)}
  <form onSubmit={e=>{e.preventDefault();void compare()}}>
   <Field label={t('Answer from the other AI')} hint={t('Paste its whole answer. DAKZO compares the commit and files it names with your project.')}><textarea className="dz-input dz-handover-back" rows={5} dir="auto" value={back} onChange={e=>{comparison.edit();setBack(e.target.value)}}/></Field>
   <div className="dz-actions"><Button type="submit" disabled={busy||!back.trim()}>{t('Compare with the project')}</Button><Button kind="primary" disabled={busy||!check} title={check?undefined:t('Compare it first')} onClick={()=>{if(comparison.current(back)){comparison.reset();use(back)}}}>{t('Continue here with this answer')}</Button></div>
  </form>
  {check&&<div role="status"><p className={check.ok?'dz-ok':'dz-warn'}><Icon name={check.ok?'check':'alert'}/><span>{check.ok?t('What it names matches your project. This does not prove that the work is right.'):t('Not everything matches your project.')} {commit[check.commit]}</span></p>
   <ul className="dz-given">{([[check.checkpoint==='unknown',t('It does not belong to a handover of this chat.')],[check.checkpoint==='none',t('It names no checkpoint, so only the commit and files were compared.')],[check.checkpoint==='known'&&(check.base==='continued'||check.base==='same'),t('It continues from the commit that was handed over.')],[check.base==='apart',t('Its commit does not build on the one that was handed over.')],[check.secret,t('The answer contains something that looks like a password or key. Remove it before you continue.')]] as [boolean,string][]).filter(x=>x[0]).map(x=><li key={x[1]}>{x[1]}</li>)}
    {([[t('Required points it dropped or reworded:'),check.lost],[t('Your decisions it dropped or changed:'),check.decisions],[t('It says these are done. DAKZO has not proved it:'),check.claims],[t('Changed here since the handover:'),check.meanwhile]] as [string,string[]][]).filter(x=>x[1].length>0).map(x=><li key={x[0]}>{x[0]} <bdi>{x[1].join(' · ')}</bdi></li>)}</ul>
   {check.files.length>0&&<dl className="dz-facts">{check.files.map(f=><div key={f.path}><dt><bdi dir="ltr">{f.path}</bdi></dt><dd>{state[f.state]}</dd></div>)}</dl>}</div>}
 </Dialog>;
}
