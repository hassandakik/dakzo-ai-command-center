import React from 'react';
import type {Memory,MemoryMore} from './api';
import {date,explain,t,title} from './i18n';
import {duration} from './logic';
import {Button,Field,Icon,useApp} from './ui';

export type MoreDraft={about:string;value:string;from:string;until:string;origin:string;tests:string;problem:string;cause:string;tries:string};
const lines=(text:string)=>text.split('\n').map(l=>l.trim()).filter(Boolean);
export const toDraft=(m?:MemoryMore|null):MoreDraft=>({about:m?.about??'',value:m?.value??'',from:m?.from??'',until:m?.until??'',origin:m?.origin??'',tests:(m?.tests??[]).join('\n'),problem:m?.problem??'',cause:m?.cause??'',tries:(m?.tries??[]).join('\n')});
export const fromDraft=(d:MoreDraft,project:boolean)=>({...d,tests:project?lines(d.tests):[],tries:lines(d.tries)});
const learned=(kind:string)=>kind==='lesson'||kind==='solution';

/** The fields that only a rule or only a lesson has. */
export function MoreFields({kind,project,d,change}:{kind:string;project:boolean;d:MoreDraft;change:(d:MoreDraft)=>void}){
 const text=(key:keyof MoreDraft,name:string,hint?:string)=><Field label={name} hint={hint}><input className={`dz-input dz-more-${key}`} dir="auto" maxLength={500} value={d[key]} onChange={e=>change({...d,[key]:e.target.value})}/></Field>;
 const day=(key:'from'|'until',name:string)=><Field label={name}><input className={`dz-input dz-more-${key}`} type="date" value={d[key]} onChange={e=>change({...d,[key]:e.target.value})}/></Field>;
 const list=(key:'tests'|'tries',name:string,hint:string,paths:boolean)=><Field label={name} hint={hint}><textarea className={`dz-input dz-more-${key}`} rows={2} dir={paths?'ltr':'auto'} value={d[key]} onChange={e=>change({...d,[key]:e.target.value})}/></Field>;
 if(kind==='rule')return <details className="dz-more"><summary>{t('Details of the rule (optional)')}</summary>
  <div className="dz-columns">{text('about',t('What it is about'),t('For example: VAT rate'))}{text('value',t('Its value'),t('For example: 21 %'))}</div>
  <p className="dz-muted">{t('Two rules about the same thing with different values are reported, whatever their wording.')}</p>
  {text('origin',t('Where it comes from'),t('For example a contract, a law or a person.'))}
  <div className="dz-columns">{day('from',t('Holds from'))}{day('until',t('Holds until'))}</div>
  {project&&list('tests',t('Tests that guard it'),t('One path per line. DAKZO warns you when one of them changes.'),true)}</details>;
 if(learned(kind))return <details className="dz-more" open><summary>{t('What happened (optional)')}</summary>
  {text('problem',t('The problem'))}{text('cause',t('Its cause'))}{list('tries',t('What did not help'),t('One attempt per line.'),false)}</details>;
 return null;
}
/** The details as shown in the list. */
export function MoreShown({m}:{m:Memory}){
 const {go}=useApp(),x=m.more,seen=x?.evidence??[],r=m.result;
 if(!x&&!r)return null;
 const facts:[string,string][]=[];
 if(x){
 if(x.about)facts.push([x.about,x.value]);
 if(x.origin)facts.push([t('Where it comes from'),x.origin]);
 if(x.from)facts.push([t('Holds from'),x.from]);
 if(x.until)facts.push([t('Holds until'),x.until]);
 if(x.tests?.length)facts.push([t('Tests that guard it'),x.tests.join(', ')]);
 if(x.problem)facts.push([t('The problem'),x.problem]);
 if(x.cause)facts.push([t('Its cause'),x.cause]);
 if(x.tries?.length)facts.push([t('What did not help'),x.tries.join(' · ')]);
 }
 if(r?.steps)facts.push([t('What it took to find'),t('{time}, {steps} steps, {tokens} tokens',{time:duration(r.took_ms??0),steps:r.steps,tokens:(r.tokens??0).toLocaleString()})]);
 if(r?.helped||r?.used||r?.failed)facts.push([t('What came of it later'),t('Helped with a passed test: {helped} · Ended without a test: {used} · Failed: {failed}',{helped:r.helped??0,used:r.used??0,failed:r.failed??0})]);
 return <>{m.holds&&m.holds!=='now'&&<small className="dz-doubt"><Icon name="clock" size={14}/> {m.holds==='later'?t('Not in force yet, so it is not used.'):t('No longer in force, so it is not used.')}</small>}
  {(facts.length>0||seen.length>0)&&<details className="dz-more"><summary>{t('Details')}</summary>
   {facts.length>0&&<dl className="dz-facts">{facts.map(([name,value])=><div key={name}><dt dir="auto">{name}</dt><dd dir="auto">{value}</dd></div>)}</dl>}
   {seen.length>0&&<><p className="dz-muted">{t('Recorded by DAKZO while it worked, not taken from an answer:')}</p><ul className="dz-seen">{seen.map((e,i)=><li key={i} className={e.ok?'is-ok':'is-bad'}><Icon name={e.ok?'check':'alert'} size={14}/><span><b>{e.ok?t('Passed'):t('Failed')}</b> · {title(e.title)}{e.detail&&<> · <bdi>{e.detail}</bdi></>}{!e.ok&&e.result&&<small dir="auto">{explain(e.result)}</small>}<small>{date(e.ms)}</small></span></li>)}</ul>
    <Button icon="history" onClick={()=>go({view:'chat',id:seen[0].conversation_id})}>{t('Open the chat')}</Button></>}
  </details>}</>;
}
