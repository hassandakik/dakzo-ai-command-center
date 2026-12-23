/** Client-side preflight for saved browser tests. Do not silently turn a
 * missing role into an anonymous test, or treat actions alone as assertions.
 * Native validation is still required for non-UI callers. */
type Suite = {roles: readonly {name:string}[]; cases: readonly {name:string;role:string;steps:string}[]};
export type SuiteIssue = 'names'|'role'|'assertion';
const uniqueNames=(items:readonly {name:string}[])=>{
 const names=items.map(x=>x.name.trim());
 return names.every(Boolean)&&new Set(names).size===names.length;
};
export function suiteIssue(s:Suite):SuiteIssue|null{
 if(!uniqueNames(s.roles)||!uniqueNames(s.cases)||!s.cases.length)return 'names';
 const names=new Set(s.roles.map(r=>r.name));
 if(s.cases.some(c=>c.role!==''&&!names.has(c.role)))return 'role';
 if(s.cases.some(c=>!c.steps.split(/\r?\n/).some(line=>/^(?:expect|absent)\s+\S/i.test(line.trim()))))return 'assertion';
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
