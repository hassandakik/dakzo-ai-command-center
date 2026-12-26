/** Local-model review coverage for the approval UI, not formal reviewer eligibility. */
export type ReviewState={running?:number;disagree?:boolean;missing?:number;ms?:number;reviews:{model:string;independent:boolean;part:boolean;ok:boolean|null;problems:string[];error:string|null}[]};
type Settlement={result:'passed'|'failed'|'kept';ms?:number}|null;
export const needed=(level?:string)=>level==='simple'?0:level==='significant'?1:2;
function reviews(r?:ReviewState){return Array.isArray(r?.reviews)?r.reviews:[]}
function complete(r:ReviewState['reviews'][number]){
 return r.independent===true&&r.part===false&&r.error===null&&(r.ok===true||r.ok===false)&&typeof r.model==='string'&&!!r.model.trim();
}
function distinct(r:ReviewState|undefined,good:boolean){
 return new Set(reviews(r).filter(x=>complete(x)&&(!good||x.ok===true)).map(x=>x.model.trim().toLowerCase())).size;
}
export const missing=(level?:string,r?:ReviewState)=>Math.max(0,needed(level)-distinct(r,false));
export const doubted=(r?:ReviewState)=>reviews(r).some(x=>x.ok===false);
// Proposal reviews are replaceable and carry a completion timestamp. A previous
// settlement is not evidence about a new review, even in the same millisecond.
// Untimestamped commit reviews retain their existing presentation behavior.
function currentSettlement(r:ReviewState|undefined,s: Settlement|undefined){
 if(s?.result!=='passed'&&s?.result!=='kept')return false;
 if(r?.ms===undefined)return true;
 return Number.isSafeInteger(r.ms)&&r.ms>0&&typeof s.ms==='number'&&Number.isSafeInteger(s.ms)&&s.ms>r.ms;
}
/** A conservative presentation check. Native approval enforcement is separate. */
export function passed(level?:string,r?:ReviewState,s?:Settlement){
 if(level==='simple')return true;
 if(level!=='critical'&&level!=='significant'||r?.running!==undefined)return false;
 const n=needed(level);
 return distinct(r,true)>=n&&!doubted(r)||distinct(r,false)>=n&&doubted(r)&&currentSettlement(r,s);
}
