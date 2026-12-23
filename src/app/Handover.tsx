import React,{useState} from 'react';
import {call} from './api';
import {t} from './i18n';
import {Button,CopyButton,Dialog,Failed,Field,Icon,useAct,useLoad} from './ui';

type Check={ok:boolean;commit:'same'|'older'|'elsewhere'|'missing'|'none';claimed:string|null;files:{path:string;state:'same'|'different'|'missing'|'unchecked'}[]};
/** Text for another AI, and a comparison of its answer with the real project. */
export function Handover({id,close,use}:{id:string;close:()=>void;use:(text:string)=>void}){
 const given=useLoad(()=>call<{text:string}>('handover',{id}),[id]),act=useAct(),[back,setBack]=useState(''),[check,setCheck]=useState<Check|null>(null),[busy,setBusy]=useState(false);
 const commit={same:t('The project is at the commit it names.'),older:t('The project has newer commits than the one it names.'),elsewhere:t('Its commit exists here, but on another branch.'),missing:t('Its commit is not on this computer. Get the latest changes first.'),none:t('It names no commit.')};
 const state={same:t('Matches'),different:t('Different here'),missing:t('Not here'),unchecked:t('Could not be checked')};
 return <Dialog wide title={t('Hand over to another AI')} onClose={close}>
  <p>{t('Read this text, then copy it into the other AI. DAKZO sends nothing itself. Passwords and keys it recognises are masked, but check for anything else private.')}</p>
  {given.error?<Failed text={given.error} retry={given.reload}/>:given.data&&<><textarea className="dz-input dz-handover" readOnly rows={10} dir="auto" aria-label={t('Handover text')} value={given.data.text}/><div className="dz-actions"><CopyButton text={given.data.text} label={t('Copy')}/></div></>}
  <form onSubmit={e=>{e.preventDefault();setBusy(true);void act(async()=>setCheck(await call<Check>('check_handover',{id,text:back}))).then(()=>setBusy(false))}}>
   <Field label={t('Answer from the other AI')} hint={t('Paste its whole answer. DAKZO compares the commit and files it names with your project.')}><textarea className="dz-input dz-handover-back" rows={5} dir="auto" value={back} onChange={e=>{setBack(e.target.value);setCheck(null)}}/></Field>
   <div className="dz-actions"><Button type="submit" disabled={busy||!back.trim()}>{t('Compare with the project')}</Button><Button kind="primary" disabled={!check} title={check?undefined:t('Compare it first')} onClick={()=>use(back)}>{t('Continue here with this answer')}</Button></div>
  </form>
  {check&&<div role="status"><p className={check.ok?'dz-ok':'dz-warn'}><Icon name={check.ok?'check':'alert'}/><span>{check.ok?t('What it names matches your project. This does not prove that the work is right.'):t('Not everything matches your project.')} {commit[check.commit]}</span></p>
   {check.files.length>0&&<dl className="dz-facts">{check.files.map(f=><div key={f.path}><dt><bdi dir="ltr">{f.path}</bdi></dt><dd>{state[f.state]}</dd></div>)}</dl>}</div>}
 </Dialog>;
}
