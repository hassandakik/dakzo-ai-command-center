/** Local-model review coverage for the approval UI, not formal reviewer eligibility. */
export type ReviewState={running?:number;disagree?:boolean;missing?:number;ms?:number;reviews:{model:string;independent:boolean;part:boolean;ok:boolean|null;problems:string[];error:string|null}[]};
type Settlement={result:'passed'|'failed'|'kept';ms?:number;by?:'test'|'owner';answer?:string;test?:string;report?:string;sha256?:string}|null;
export const needed=(level?:string)=>level==='simple'?0:level==='significant'?1:2;
function reviews(r?:ReviewState){return Array.isArray(r?.reviews)?r.reviews:[]}
// Native review results carry a consistent verdict and a list of actual findings.
// Corrupt or contradictory records must not be counted or silently ignored.
function validRecord(r:ReviewState['reviews'][number]){
 if(!r||typeof r!=='object'||!Array.isArray(r.problems)||!r.problems.every(p=>typeof p==='string'&&!!p.trim()))return false;
 if(typeof r.model!=='string'||!r.model.trim()||typeof r.independent!=='boolean'||typeof r.part!=='boolean')return false;
 if(r.ok===true)return r.error===null&&r.problems.length===0;
 if(r.ok===false)return r.error===null&&r.problems.length>0;
 return r.ok===null&&typeof r.error==='string'&&!!r.error.trim()&&r.problems.length===0;
}
function complete(r:ReviewState['reviews'][number]){
 return validRecord(r)&&r.independent===true&&r.part===false&&r.error===null&&(r.ok===true||r.ok===false);
}
function distinct(r:ReviewState|undefined,good:boolean){
 return new Set(reviews(r).filter(x=>complete(x)&&(!good||x.ok===true)).map(x=>x.model.trim().toLowerCase())).size;
}
export const missing=(level?:string,r?:ReviewState)=>Math.max(0,needed(level)-distinct(r,false));
export const doubted=(r?:ReviewState)=>reviews(r).some(x=>x?.ok===false);
// Proposal reviews are replaceable and carry a completion timestamp. A previous
// settlement is not evidence about a new review, even in the same millisecond.
// Untimestamped commit reviews still require a well-formed settlement.
function currentSettlement(r:ReviewState|undefined,s: Settlement|undefined){
 if(!s||typeof s.ms!=='number'||!Number.isSafeInteger(s.ms)||s.ms<=0)return false;
 const nonempty=(v:unknown)=>typeof v==='string'&&!!v.trim();
 if(s.result==='kept'){if(s.by!=='owner'||!nonempty(s.answer))return false}
 else if(s.result==='passed'){if(s.by!=='test'||!nonempty(s.test)||!nonempty(s.report)||typeof s.sha256!=='string'||!/^[0-9a-f]{64}$/.test(s.sha256))return false}
 else return false;
 if(r?.ms===undefined)return true;
 return Number.isSafeInteger(r.ms)&&r.ms>0&&s.ms>r.ms;
}
/** A conservative presentation check. Native approval enforcement is separate. */
export function passed(level?:string,r?:ReviewState,s?:Settlement){
 if(level==='simple')return true;
 if(level!=='critical'&&level!=='significant'||r?.running!==undefined||reviews(r).some(x=>!validRecord(x)))return false;
 const n=needed(level);
 return distinct(r,true)>=n&&!doubted(r)||distinct(r,false)>=n&&doubted(r)&&currentSettlement(r,s);
}
