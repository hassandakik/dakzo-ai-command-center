import React,{useState} from 'react';
import {call,type Project} from './api';
import {t} from './i18n';
import {work} from './ProjectTools';
import {Button,Failed,Field,Icon,useAct,useApp,useLoad} from './ui';

type Guard={path:string;name:string};
type Rule={path:string;text:string;test?:Guard};
type Seen={path:string;text:string;code:boolean;count:number;tests:string[];state:'none'|'there'|'gone';cases:Guard[];functions:Guard[]};
const key=(g:Guard)=>JSON.stringify([g.path,g.name]);
/** Which test shows that a rule holds, and a draft when there is none. */
function RuleTest({rule,seen,busy,choose,draft}:{rule:Rule;seen?:Seen;busy:boolean;choose:(g?:Guard)=>void;draft:(f:Guard)=>void}){
 const [at,setAt]=useState('');
 if(!seen)return null;
 const all=rule.test&&!seen.cases.some(g=>key(g)===key(rule.test!))?[rule.test,...seen.cases]:seen.cases,f=seen.functions.find(x=>key(x)===at)??seen.functions[0];
 return <span className="dz-rule-test">
  {seen.code&&(seen.count?<small className="dz-rule-tests"><span>{t('Tests that use it:')} <bdi dir="ltr">{seen.tests.join(', ')}</bdi>{seen.count>seen.tests.length&&` +${seen.count-seen.tests.length}`}</span></small>:<small className="dz-warn dz-rule-tests"><Icon name="alert"/><span>{t('No test uses it yet. Changes to it are refused until one does.')}</span></small>)}
  {seen.state==='there'?<small className="dz-ok"><Icon name="check"/><span>{t('A test guards this rule. DAKZO may not change that test.')}</span></small>:(seen.state==='gone'||seen.count>0)&&<small className={seen.state==='gone'?'dz-warn':'dz-muted'}><span>{seen.state==='gone'?t('The chosen test is gone. Changes to these files are refused until you choose another.'):t('Choose the test that shows this rule holds. DAKZO may then not change it.')}</span></small>}
  {all.length>0&&<select className="dz-input" aria-label={t('Test for this rule')} disabled={busy} value={rule.test?key(rule.test):''} onChange={e=>choose(all.find(g=>key(g)===e.target.value))}><option value="">{t('No test')}</option>{all.map(g=><option key={key(g)} value={key(g)}>{g.name} · {g.path}</option>)}</select>}
  {seen.state!=='there'&&f&&<span className="dz-row"><select className="dz-input" aria-label={t('Function to test')} value={key(f)} onChange={e=>setAt(e.target.value)}>{seen.functions.map(x=><option key={key(x)} value={key(x)}>{x.name} · {x.path}</option>)}</select><Button disabled={busy} onClick={()=>draft(f)}>{t('Draft a test for this rule')}</Button></span>}
 </span>;
}
/** Files whose rules must stay true. Only the owner changes this list. */
export function ProjectRules({p}:{p:Project}){
 const {confirm,toast,status,version}=useApp(),act=useAct(),state=useLoad(()=>call<Rule[]>('project_rules',{id:p.id}),[p.id]),[path,setPath]=useState(''),[text,setText]=useState(''),[busy,setBusy]=useState(false),[saved,setSaved]=useState<Rule[]|null>(null);
 // The stored list as returned by the last save, so that a quick second change starts from it.
 const rules=saved??state.data;
 const seen=useLoad(()=>call<Seen[]>('rule_tests',{id:p.id}),[p.id,version,saved]);
 const save=async(next:Rule[],then?:()=>void)=>{setBusy(true);await act(async()=>{setSaved(await call<Rule[]>('save_rules',{id:p.id,rules:next}));then?.()});setBusy(false)};
 return <section><h2>{t('Protected rules')}</h2>
  <p className="dz-muted">{t('For files where a mistake is costly, such as prices or taxes. DAKZO can then change them only on an isolated copy, with passing tests and a check by another local model.')}</p>
  {state.error?<Failed text={state.error} retry={state.reload}/>:rules&&<>
   {rules.length>0&&<div className="dz-list">{rules.map((r,i)=><div className="dz-list-row" key={r.path+r.text}><Icon name="shield"/><span><strong dir="auto">{r.text}</strong><small><bdi dir="ltr">{r.path}</bdi></small><RuleTest rule={r} seen={seen.data?.find(s=>s.path===r.path&&s.text===r.text)} busy={busy||!!status.blocked} choose={test=>void save(rules.map((x,n)=>n===i?{path:x.path,text:x.text,...(test?{test}:{})}:x))} draft={f=>void act(async()=>{await work({do:'draft_test',project_id:p.id,path:f.path,name:f.name});toast(t('A local model is writing the test. It waits for your approval among the drafts of this project.'),'success')})}/></span><Button kind="ghost" icon="trash" label={t('Remove rule')} disabled={busy} onClick={()=>void confirm({title:t('Remove this rule?'),body:t('DAKZO can then change these files after your normal approval.'),action:t('Remove rule')}).then(ok=>{if(ok)void save(rules.filter((_,n)=>n!==i))})}/></div>)}</div>}
   <form onSubmit={e=>{e.preventDefault();void save([...rules,{path,text}],()=>{setPath('');setText('')})}}><div className="dz-columns"><Field label={t('File or folder')}><input className="dz-input" dir="ltr" value={path} onChange={e=>setPath(e.target.value)} placeholder="src/price.js"/></Field><Field label={t('What must stay true')}><input className="dz-input" dir="auto" maxLength={500} value={text} onChange={e=>setText(e.target.value)} placeholder={t('A discount never makes the total negative')}/></Field></div>
   <div className="dz-actions"><Button type="submit" disabled={busy||!path.trim()||!text.trim()}>{t('Add rule')}</Button></div></form></>}
 </section>;
}
