import React,{useLayoutEffect,useState} from 'react';
import {call} from './api';
import {handoverComparison} from './handover-comparison';
import {t} from './i18n';
import {Button,CopyButton,Dialog,Failed,Field,Icon,useAct,useLoad} from './ui';

type Check={ok:boolean;commit:'same'|'older'|'elsewhere'|'missing'|'none';claimed:string|null;files:{path:string;state:'same'|'different'|'missing'|'unchecked'}[]};
/** Text for another AI, and a comparison of its answer with the real project. */
export function Handover({id,close,use}:{id:string;close:()=>void;use:(text:string)=>void}){
 const given=useLoad(()=>call<{text:string;level?:string;left_out?:number}>('handover',{id}),[id]),act=useAct(),[back,setBack]=useState(''),[busy,setBusy]=useState(false),[comparison]=useState(()=>handoverComparison<Check>());
 useLayoutEffect(()=>()=>comparison.reset(),[comparison]);
 const check=comparison.current(back);
 const compare=async()=>{
  const ticket=comparison.begin(back);if(!ticket)return;setBusy(true);
  try{comparison.finish(ticket,await act(()=>call<Check>('check_handover',{id,text:ticket.text})))}finally{setBusy(false)}
 };
 const commit={same:t('The project is at the commit it names.'),older:t('The project has newer commits than the one it names.'),elsewhere:t('Its commit exists here, but on another branch.'),missing:t('Its commit is not on this computer. Get the latest changes first.'),none:t('It names no commit.')};
 const state={same:t('Matches'),different:t('Different here'),missing:t('Not here'),unchecked:t('Could not be checked')};
 return <Dialog wide title={t('Hand over to another AI')} onClose={()=>{comparison.reset();close()}}>
  <p>{t('Read this text, then copy it into the other AI. DAKZO sends nothing itself. Passwords and keys it recognises are masked, but check for anything else private.')}</p>
  {given.error?<Failed text={given.error} retry={given.reload}/>:given.data&&<>{given.data.level&&['confidential','restricted'].includes(given.data.level)&&<p className="dz-warn dz-level"><Icon name="alert"/><span>{t('This text is confidential. Give it only to a service you trust with that.')}</span></p>}{!!given.data.left_out&&<p className="dz-muted">{t('{n} restricted parts were left out.',{n:given.data.left_out})}</p>}<textarea className="dz-input dz-handover" readOnly rows={10} dir="auto" aria-label={t('Handover text')} value={given.data.text}/><div className="dz-actions"><CopyButton text={given.data.text} label={t('Copy')}/></div></>}
  <form onSubmit={e=>{e.preventDefault();void compare()}}>
   <Field label={t('Answer from the other AI')} hint={t('Paste its whole answer. DAKZO compares the commit and files it names with your project.')}><textarea className="dz-input dz-handover-back" rows={5} dir="auto" value={back} onChange={e=>{comparison.edit();setBack(e.target.value)}}/></Field>
   <div className="dz-actions"><Button type="submit" disabled={busy||!back.trim()}>{t('Compare with the project')}</Button><Button kind="primary" disabled={busy||!check} title={check?undefined:t('Compare it first')} onClick={()=>{if(comparison.current(back)){comparison.reset();use(back)}}}>{t('Continue here with this answer')}</Button></div>
  </form>
  {check&&<div role="status"><p className={check.ok?'dz-ok':'dz-warn'}><Icon name={check.ok?'check':'alert'}/><span>{check.ok?t('What it names matches your project. This does not prove that the work is right.'):t('Not everything matches your project.')} {commit[check.commit]}</span></p>
   {check.files.length>0&&<dl className="dz-facts">{check.files.map(f=><div key={f.path}><dt><bdi dir="ltr">{f.path}</bdi></dt><dd>{state[f.state]}</dd></div>)}</dl>}</div>}
 </Dialog>;
}
