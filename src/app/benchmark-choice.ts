// A displayed recommendation is not permission to apply a later recommendation.
export type BenchmarkChoiceState={
 running:unknown;error:string|null;
 models:readonly {name:string;fresh:boolean;measured_ms:number|null;size:number;error:string|null}[];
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
  return matches.length===1&&m.fresh===true&&m.error===null&&positive(m.measured_ms)&&positive(m.size)?[m.name,m.measured_ms,m.size]:null;
 };
 const from=measured(r.now),to=measured(model);
 const {points,now,rate,rate_now}=r.better;
 if(!from||!to||![points,now,rate,rate_now].every(count)||points>100||now>100)return null;
 // Match the native recommendation rule, not just the presence of a suggestion.
 if(!(points>=now+10||points>=now&&rate_now>0&&rate>=rate_now+Math.ceil(rate_now/2)))return null;
 return JSON.stringify([role,r.why,from,to,r.better.points,r.better.now,r.better.rate,r.better.rate_now,state.tasks,state.doing]);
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
