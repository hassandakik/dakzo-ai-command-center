import React,{useState} from 'react';
import original from '../../docs/register/requirements.json';
import added from '../../docs/register/ui-requirements.json';
import {label,t} from './i18n';
import {CopyButton,Page} from './ui';

type Row={id:string;requirement:string;status:string;sources:string[];tests:string[];remaining:string;acceptance?:string};
/** The checked-in registers, unchanged. The text stays in English because it is the recorded wording. */
export default function Quality(){
 const [set,setSet]=useState<'original'|'added'>('original'),[status,setStatus]=useState(''),[query,setQuery]=useState('');
 const data=set==='original'?original:added,rows=data.requirements as Row[],find=query.trim().toLowerCase();
 const shown=rows.filter(r=>(!status||r.status===status)&&(!find||`${r.id} ${r.requirement} ${r.remaining}`.toLowerCase().includes(find)));
 return <Page title={t('Requirement status')} intro={t('What this version covers, taken from the project’s register. It is not an approval or an independent review.')} actions={<CopyButton text={()=>JSON.stringify({...data,requirements:shown},null,1)} label={t('Copy this list')}/>}>
  <div className="dz-columns"><label className="dz-field"><span>{t('List')}</span><select className="dz-input" value={set} onChange={e=>setSet(e.target.value as typeof set)}><option value="original">{t('Original requirements ({n})',{n:original.requirements.length})}</option><option value="added">{t('Interface requirements ({n})',{n:added.requirements.length})}</option></select></label>
   <label className="dz-field"><span>{t('Status')}</span><select className="dz-input" value={status} onChange={e=>setStatus(e.target.value)}><option value="">{t('All')}</option>{Object.entries(data.counts).map(([s,n])=><option key={s} value={s}>{label(`req_${s}`)} ({n})</option>)}</select></label></div>
  <input className="dz-input" type="search" value={query} onChange={e=>setQuery(e.target.value)} placeholder={t('Search')} aria-label={t('Search')}/>
  <div className="dz-list" lang="en">{shown.map(r=><details className="dz-req" key={r.id}><summary><b>{r.id}</b><span dir="ltr">{r.requirement}</span><span className={`dz-tag is-${r.status==='implemented'?'on':'off'}`}>{label(`req_${r.status}`)}</span></summary>
   <dl>{r.acceptance&&<><dt>{t('Acceptance check')}</dt><dd dir="ltr">{r.acceptance}</dd></>}<dt>{t('Still missing')}</dt><dd dir="ltr">{r.remaining||'-'}</dd><dt>{t('Tests')}</dt><dd dir="ltr">{r.tests.join('; ')||'-'}</dd><dt>{t('Source')}</dt><dd dir="ltr">{r.sources.join(', ')||'-'}</dd></dl></details>)}</div>
  {!shown.length&&<p className="dz-muted">{t('Nothing found')}</p>}
 </Page>;
}
