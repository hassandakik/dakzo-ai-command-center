import React,{useState} from 'react';
import {date,t} from './i18n';
import {work} from './ProjectTools';
import {Button,Field,Icon,useAct,useApp,useLoad} from './ui';

export type Settlement={result:'passed'|'failed'|'kept';by:'test'|'owner';test?:string;report?:string;answer?:string;ms:number}|null;
export const useSettlement=(id:string,wanted:boolean)=>{const {version}=useApp();return useLoad<Settlement>(()=>wanted?work<Settlement>({do:'settlement',id}):Promise.resolve(null),[id,wanted,version])};

/** Settles a doubt of the reviewers: by a repeatable test, otherwise by the owner. */
export function Settle({id,test,state}:{id:string;test:boolean;state:{data:Settlement|undefined;reload:()=>void}}){
 const act=useAct(),[name,setName]=useState(''),[report,setReport]=useState('report.xml'),[answer,setAnswer]=useState(''),s=state.data;
 const send=(more:{test:string;report:string;answer:string})=>void act(async()=>{await work({do:'settle_review',id,...more});state.reload()});
 return <div className="dz-settle"><h5>{t('Settle the disagreement')}</h5>
  {s&&<p className={s.result==='failed'?'dz-warn':'dz-ok'} role="status"><Icon name={s.result==='failed'?'alert':'check'}/><span>{s.result==='kept'?t('You decided: {text}',{text:s.answer??''}):s.result==='passed'?t('The test “{name}” passed after the change, so the reported problem is not confirmed.',{name:s.test??''}):t('The test “{name}” failed after the change. The reported problem is real.',{name:s.test??''})} · {date(s.ms)}</span></p>}
  {test&&<details><summary>{t('With a test')}</summary><p className="dz-muted">{t('Run a test of the project that shows whether the problem exists and let it write a JUnit file. It must be newer than the change and part of the project, so anyone can repeat it.')}</p>
   <div className="dz-columns"><Field label={t('Name of the test')}><input className="dz-input" name="settle-test" dir="auto" value={name} onChange={e=>setName(e.target.value)}/></Field><Field label={t('File in this project')}><input className="dz-input" name="settle-report" dir="ltr" value={report} onChange={e=>setReport(e.target.value)}/></Field></div>
   <Button disabled={!name.trim()||!report.trim()} onClick={()=>send({test:name,report,answer:''})}>{t('Read the result')}</Button></details>}
  <details><summary>{t('With your decision')}</summary><p className="dz-muted">{t('Use this when no test can tell, for example how the business should work. Your reason is recorded.')}</p>
   <Field label={t('Why the change is right as it is')}><input className="dz-input" name="settle-answer" dir="auto" value={answer} onChange={e=>setAnswer(e.target.value)}/></Field>
   <Button disabled={answer.trim().length<5} onClick={()=>send({test:'',report:'',answer})}>{t('Decide this way')}</Button></details></div>;
}
