import React from 'react';
import {explain,label,t} from './i18n';
import {Button,Icon} from './ui';

export type ReviewState={running?:number;disagree?:boolean;missing?:number;reviews:{model:string;independent:boolean;part:boolean;ok:boolean|null;problems:string[];error:string|null}[]};
const needed=(level?:string)=>level==='critical'?2:level==='significant'?1:0;
/** Must agree with `gate::passed`, which decides. */
export const passed=(level?:string,r?:ReviewState)=>{const n=needed(level),all=r?.reviews??[];return !n||all.filter(x=>x.independent&&x.ok===true).length>=n&&!all.some(x=>x.ok===false)};

/** What independent models said about a waiting change, and what is still missing. */
export function Reviewed({level,review,busy,start}:{level?:string;review?:ReviewState;busy:boolean;start:()=>void}){
 const n=needed(level);if(!n)return null;
 return <div className="dz-reviewed"><p className={passed(level,review)?'dz-ok':'dz-warn'}><Icon name={passed(level,review)?'check':'shield'}/><span>{label(`risk_${level}`)} · {t('Independent reviews needed: {n}',{n})}</span></p>
  {review?.reviews.map(r=><div key={r.model}><strong dir="ltr">{r.model}</strong> <span>{r.ok===null?explain(r.error??''):r.ok?t('No problems found'):t('Problems reported')}{r.part&&` · ${t('only a part was read')}`}</span>{r.problems.length>0&&<ul>{r.problems.map(p=><li key={p} dir="auto">{p}</li>)}</ul>}</div>)}
  {review?.running?<p role="status">{t('Other models are reading the change…')}</p>:<Button icon="search" disabled={busy} onClick={start}>{review?t('Review again'):t('Ask for the reviews')}</Button>}</div>;
}
