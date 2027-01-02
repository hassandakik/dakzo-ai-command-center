// A displayed recommendation is not permission to apply a later recommendation.
export type BenchmarkChoiceState={
 running:unknown;error:string|null;
 models:readonly {name:string;fresh:boolean;measured_ms:number|null;size:number;error:string|null;code:number|null;general:number|null;result:unknown}[];
 roles:readonly {role:string;now:string|null;why:string;measured:boolean;better:{model:string;points:number;now:number;rate:number;rate_now:number}|null}[];
 tasks:number;doing:number;
};
const count=(n:unknown):n is number=>typeof n==='number'&&Number.isSafeInteger(n)&&n>=0;
const positive=(n:unknown):n is number=>count(n)&&n>0;
// A failed attempt may coexist with the last successful measurement.
export function benchmarkMeasurementState(m:{fresh:boolean;result:unknown;measured_ms:number|null;error:string|null}):'measured'|'previous'|'failed'|'stale'|'missing'{
 const current=m.fresh===true&&m.result!==null&&m.result!==undefined&&positive(m.measured_ms);
 if(m.error!==null)return current?'previous':'failed';
 return current?'measured':m.result?'stale':'missing';
}
export function benchmarkChoice(state:BenchmarkChoiceState,role:string,model:string):string|null{
 if(state.running!==null||state.error!==null||!positive(state.tasks)||!count(state.doing)||
  !['code','general'].includes(role)||typeof model!=='string'||!model.trim())return null;
 const roles=state.roles.filter(r=>r.role===role),r=roles[0];
 if(roles.length!==1||r.measured!==true||typeof r.now!=='string'||!r.now.trim()||r.now===model||r.better?.model!==model||
  !['approved','default','automatic'].includes(r.why))return null;
 const measured=(name:string)=>{
  const matches=state.models.filter(m=>m.name===name),m=matches[0];
  if(matches.length!==1||m.fresh!==true||m.error!==null||!positive(m.measured_ms)||!positive(m.size)||typeof m.result!=='object'||m.result===null)return null;
  // Native benchmark results identify the installed model and grading version;
  // a replacement may retain its size and even its measurement timestamp.
  const evidence=m.result as {mark?:unknown;version?:unknown;ran?:unknown;rate?:unknown};
  if(typeof evidence.mark!=='string'||!evidence.mark.trim()||!positive(evidence.version)||typeof evidence.ran!=='boolean')return null;
  const score=role==='code'?m.code:m.general,rate=evidence.rate===null?0:evidence.rate;
  if(!count(score)||score>100||!count(rate))return null;
  return {score,rate,identity:[m.name,m.measured_ms,m.size,m.result],version:evidence.version};
 };
 const from=measured(r.now),to=measured(model);
 const {points,now,rate,rate_now}=r.better;
 if(!from||!to||from.version!==to.version||![points,now,rate,rate_now].every(count)||points>100||now>100)return null;
 if(from.score!==now||to.score!==points||from.rate!==rate_now||to.rate!==rate)return null;
 // Match the native recommendation rule, not just the presence of a suggestion.
 if(!(points>=now+10||points>=now&&rate_now>0&&rate>=rate_now+Math.ceil(rate_now/2)))return null;
 // Bind the complete measured evidence, including task details and raw speed.
 // Native JSON object key order is not part of the owner's decision. Preserve array order.
 return JSON.stringify([role,r.why,from.identity,to.identity,r.better.points,r.better.now,r.better.rate,r.better.rate_now,state.tasks,state.doing],
  (_key,value)=>value!==null&&typeof value==='object'&&!Array.isArray(value)
   ?Object.fromEntries(Object.keys(value).sort().map(key=>[key,value[key]])):value);
}
export async function approveBenchmarkChoice(before:BenchmarkChoiceState,role:string,model:string,confirm:()=>Promise<boolean>,refresh:()=>Promise<BenchmarkChoiceState>,canApply:()=>boolean,apply:()=>Promise<unknown>):Promise<'cancelled'|'stale'|'applied'>{
 const expected=benchmarkChoice(before,role,model);
 if(!expected||!canApply())return 'stale';
 if(!await confirm())return 'cancelled';
 if(!canApply())return 'stale';
 const current=await refresh();
 if(!canApply()||benchmarkChoice(current,role,model)!==expected)return 'stale';
 await apply();return 'applied';
}
