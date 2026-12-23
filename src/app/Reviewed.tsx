import React from 'react';
import {explain,label,t} from './i18n';
import {Settle,type Settlement} from './Settle';
import {Button,Icon} from './ui';

import {doubted,needed,passed,type ReviewState} from './review-completeness';
export {doubted,passed,type ReviewState} from './review-completeness';

/** What independent models said about a waiting change, and what is still missing. */
export function Reviewed({id,level,review,busy,start,settled}:{id:string;level?:string;review?:ReviewState;busy:boolean;start:()=>void;settled:{data:Settlement|undefined;reload:()=>void}}){
 const n=needed(level);if(!n)return null;
 return <div className="dz-reviewed"><p className={passed(level,review,settled.data)?'dz-ok':'dz-warn'}><Icon name={passed(level,review,settled.data)?'check':'shield'}/><span>{label(`risk_${level}`)} · {t('Independent reviews needed: {n}',{n})}</span></p>
  {review?.reviews.map(r=><div key={r.model}><strong dir="ltr">{r.model}</strong> <span>{r.ok===null?explain(r.error??''):r.ok?t('No problems found'):t('Problems reported')}{r.part&&` · ${t('only a part was read')}`}</span>{r.problems.length>0&&<ul>{r.problems.map(p=><li key={p} dir="auto">{p}</li>)}</ul>}</div>)}
  {review?.running?<p role="status">{t('Other models are reading the change…')}</p>:<Button icon="search" disabled={busy} onClick={start}>{review?t('Review again'):t('Ask for the reviews')}</Button>}{doubted(review)&&<Settle id={id} test={false} state={settled}/>}</div>;
}
