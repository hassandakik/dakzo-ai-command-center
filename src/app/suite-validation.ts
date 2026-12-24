/** Client-side preflight for saved browser tests. Do not silently turn a
 * missing role into an anonymous test, or treat actions alone as assertions.
 * Native validation is still required for non-UI callers. */
type Suite = {roles: readonly {name:string;steps:string}[]; cases: readonly {name:string;role:string;steps:string}[]};
export type SuiteIssue = 'names'|'role'|'assertion'|'steps';
const uniqueNames=(items:readonly {name:string}[])=>{
 const names=items.map(x=>x.name.trim());
 return names.every(Boolean)&&new Set(names).size===names.length;
};
// Mirror the existing native browser-step grammar and bounds. The native
// runner remains authoritative, including after synthetic value expansion.
const trimStep=(text:string)=>text.replace(/^\p{White_Space}+|\p{White_Space}+$/gu,'');
const lines=(text:string)=>text.split('\n').map(trimStep).filter(Boolean);
const operand=(text:string)=>!!text&&[...text].length<=300&&!/\p{Cc}/u.test(text);
function stepCount(text:string):number|null{
 if(typeof text!=='string')return null;
 const all=lines(text);if(all.length>20)return null;
 for(const line of all){
  const at=line.search(/\p{White_Space}/u);if(at<0)return null;
  const action=line.slice(0,at).toLowerCase(),rest=trimStep(line.slice(at));
  if(action==='fill'){
   const eq=rest.indexOf('=');if(eq<0||!operand(trimStep(rest.slice(0,eq)))||!operand(trimStep(rest.slice(eq+1))))return null;
  }else if(!['click','expect','absent'].includes(action)||!operand(rest))return null;
 }
 return all.length;
}
export function suiteIssue(s:Suite):SuiteIssue|null{
 if(!uniqueNames(s.roles)||!uniqueNames(s.cases)||!s.cases.length)return 'names';
 const names=new Set(s.roles.map(r=>r.name));
 if(s.cases.some(c=>c.role!==''&&!names.has(c.role)))return 'role';
 if(s.cases.some(c=>typeof c.steps!=='string'||!lines(c.steps).some(line=>/^(?:expect|absent)\p{White_Space}+[^\p{White_Space}]/iu.test(line))))return 'assertion';
 const roleSteps=new Map<string,number>();
 for(const role of s.roles){const count=stepCount(role.steps);if(count===null)return 'steps';roleSteps.set(role.name,count)}
 for(const c of s.cases){const count=stepCount(c.steps);if(count===null||count+(roleSteps.get(c.role)??0)>20)return 'steps'}
 return null;
}

/** A definition match alone cannot prove that every case actually ran. */
export function suiteRunState(last: {definition_matches?:boolean;data?:{failed?:unknown;cases?:unknown}} | null | undefined,suite:Suite):'none'|'historical'|'passed'|'failed'{
 if(!last)return 'none';
 const failed=last.data?.failed,cases=last.data?.cases;
 if(last.definition_matches!==true||suiteIssue(suite)||typeof failed!=='number'||!Number.isSafeInteger(failed)||failed<0||!Array.isArray(cases)||cases.length!==suite.cases.length)return 'historical';
 let failures=0;
 for(let i=0;i<cases.length;i++){
  const result=cases[i],expected=suite.cases[i];
  if(!result||typeof result!=='object'||result.name!==expected.name||result.role!==expected.role||typeof result.passed!=='boolean')return 'historical';
  if(!result.passed)failures++;
 }
 if(failures!==failed)return 'historical';
 return failed===0?'passed':'failed';
}
