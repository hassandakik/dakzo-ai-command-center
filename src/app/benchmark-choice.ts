// A displayed recommendation is not permission to apply a later recommendation.
export type BenchmarkChoiceState={
 running:unknown;error:string|null;
 models:readonly {name:string;fresh:boolean;measured_ms:number|null;size:number;error:string|null}[];
 roles:readonly {role:string;now:string|null;why:string;measured:boolean;better:{model:string;points:number;now:number;rate:number;rate_now:number}|null}[];
 tasks:number;doing:number;
};
export function benchmarkChoice(state:BenchmarkChoiceState,role:string,model:string):string|null{
 if(state.running||state.error)return null;
 const roles=state.roles.filter(r=>r.role===role),r=roles[0];
 if(roles.length!==1||!r.measured||!r.now||r.now===model||r.better?.model!==model)return null;
 const measured=(name:string)=>{
  const matches=state.models.filter(m=>m.name===name),m=matches[0];
  return matches.length===1&&m.fresh&&!m.error&&Number.isFinite(m.measured_ms)?[m.name,m.measured_ms,m.size]:null;
 };
 const from=measured(r.now),to=measured(model);
 if(!from||!to||![r.better.points,r.better.now,r.better.rate,r.better.rate_now].every(Number.isFinite))return null;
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
