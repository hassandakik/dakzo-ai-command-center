import React,{useState} from 'react';
import {call,type Project} from './api';
import {t} from './i18n';
import {Button,Failed,Field,Icon,useAct,useApp,useLoad} from './ui';

type Rule={path:string;text:string};
type Proof=Rule&{code:boolean;count:number;tests:string[]};
/** Files whose rules must stay true. Only the owner changes this list. */
export function ProjectRules({p}:{p:Project}){
 const {confirm}=useApp(),act=useAct(),state=useLoad(()=>call<Rule[]>('project_rules',{id:p.id}),[p.id]),[path,setPath]=useState(''),[text,setText]=useState(''),[busy,setBusy]=useState(false),[saved,setSaved]=useState<Rule[]|null>(null);
 // The stored list as returned by the last save, so that a quick second change starts from it.
 const rules=saved??state.data,proofs=useLoad(()=>call<Proof[]>('rule_tests',{id:p.id}),[p.id,saved]);
 const proof=(r:Rule)=>{const f=proofs.data?.find(x=>x.path===r.path&&x.text===r.text);return !f||!f.code?null:<small className="dz-rule-tests">{f.count?<>{t('Tests that use it:')} <bdi dir="ltr">{f.tests.join(', ')}</bdi>{f.count>f.tests.length&&` +${f.count-f.tests.length}`}</>:t('No test uses it yet. Changes to it are refused until one does.')}</small>};
 const save=async(next:Rule[],then?:()=>void)=>{setBusy(true);await act(async()=>{setSaved(await call<Rule[]>('save_rules',{id:p.id,rules:next}));then?.()});setBusy(false)};
 return <section><h2>{t('Protected rules')}</h2>
  <p className="dz-muted">{t('For files where a mistake is costly, such as prices or taxes. DAKZO can then change them only on an isolated copy, with passing tests and a check by another local model.')}</p>
  {state.error?<Failed text={state.error} retry={state.reload}/>:rules&&<>
   {rules.length>0&&<div className="dz-list">{rules.map((r,i)=><div className="dz-list-row" key={r.path+r.text}><Icon name="shield"/><span><strong dir="auto">{r.text}</strong><small><bdi dir="ltr">{r.path}</bdi></small>{proof(r)}</span><Button kind="ghost" icon="trash" label={t('Remove rule')} disabled={busy} onClick={()=>void confirm({title:t('Remove this rule?'),body:t('DAKZO can then change these files after your normal approval.'),action:t('Remove rule')}).then(ok=>{if(ok)void save(rules.filter((_,n)=>n!==i))})}/></div>)}</div>}
   <form onSubmit={e=>{e.preventDefault();void save([...rules,{path,text}],()=>{setPath('');setText('')})}}><div className="dz-columns"><Field label={t('File or folder')}><input className="dz-input" dir="ltr" value={path} onChange={e=>setPath(e.target.value)} placeholder="src/price.js"/></Field><Field label={t('What must stay true')}><input className="dz-input" dir="auto" maxLength={500} value={text} onChange={e=>setText(e.target.value)} placeholder={t('A discount never makes the total negative')}/></Field></div>
   <div className="dz-actions"><Button type="submit" disabled={busy||!path.trim()||!text.trim()}>{t('Add rule')}</Button></div></form></>}
 </section>;
}
