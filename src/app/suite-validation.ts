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

/** Old records cannot prove that the displayed test definition was executed.
 * Only an explicit native definition match can promote a recorded outcome. */
export function suiteRunState(last: {definition_matches?:boolean;data?:{failed?:number}} | null | undefined):'none'|'historical'|'passed'|'failed'{
 if(!last)return 'none';
 const failed=last.data?.failed;
 if(last.definition_matches!==true||typeof failed!=='number'||!Number.isSafeInteger(failed)||failed<0)return 'historical';
 return failed===0?'passed':'failed';
}
