import React from 'react';
import {call,type Run} from './api';
import {clock,date,label,t} from './i18n';
import {Icon,useAct,type IconName} from './ui';

type Quote={source:number;quote:string;found:boolean};
type Finding={claim:string;status:'confirmed'|'single'|'disputed'|'unfounded'|'assumption';number:boolean;supports:Quote[];contradicts:Quote[]};
type Source={n:number;address:string;site:string;read_ms:number;dated:string|null;used:boolean};
type Result={question:string;findings:Finding[];sources:Source[]};
const ICON:Record<Finding['status'],IconName>={confirmed:'check',single:'file',disputed:'alert',unfounded:'alert',assumption:'spark'};
const read=(text:string):Result|null=>{try{const r=JSON.parse(text) as Result;return Array.isArray(r.findings)&&Array.isArray(r.sources)?r:null}catch{return null}};
/** What was established about each statement; the model cannot change this list. */
export function Research({run}:{run:Run}){
 const act=useAct(),step=[...run.activities].reverse().find(a=>a.kind==='research'&&a.status==='done'),r=step?read(step.result):null;
 if(!r)return null;
 const quotes=(list:Quote[],title:string)=>list.length>0&&<><small>{title}</small><ul>{list.map((q,i)=><li key={i}><q dir="auto">{q.quote}</q> [{q.source}]{!q.found&&<> · {t('not found on that page')}</>}</li>)}</ul></>;
 return <section className="dz-changes dz-research" aria-label={t('Research')}><h4>{t('Research')}: <bdi>{r.question}</bdi></h4>
  <p className="dz-muted">{t('DAKZO checked that the quotes stand on the pages and how many separate sites say so. Whether a quote proves the statement is for you to judge.')}</p>
  {r.findings.map((f,i)=><details key={i}><summary><Icon name={ICON[f.status]} size={15}/><span dir="auto">{f.claim}</span><span className={`dz-tag is-${f.status==='confirmed'?'on':'off'}`}>{label(`found_${f.status}`)}</span></summary>
   {f.number&&<p>{t('A number in this statement is not in the quotes.')}</p>}{quotes(f.supports,t('Supports it'))}{quotes(f.contradicts,t('Contradicts it'))}{!f.supports.length&&!f.contradicts.length&&<p>{t('No source was given.')}</p>}</details>)}
  <h4>{t('Sources')}</h4>{r.sources.length?<ol>{r.sources.map(s=><li key={s.n} value={s.n}><button type="button" className="dz-link" onClick={()=>void act(()=>call('open_link',{url:s.address}))}><bdi dir="ltr">{s.address}</bdi></button> <small>{s.dated?t('Page dated {date}',{date:date(Date.parse(s.dated))}):t('The page gives no date')} · {t('Read {date}',{date:`${date(s.read_ms)} ${clock(s.read_ms)}`})}{!s.used&&<> · {t('Read but not used')}</>}</small></li>)}</ol>:<p className="dz-warn">{t('No page could be read, so nothing here is proven.')}</p>}</section>;
}
