/** Client-side preflight for saved browser tests. Do not silently turn a
 * missing role into an anonymous test, or treat actions alone as assertions.
 * Native validation is still required for non-UI callers. */
type Suite = {name:string;url:string;roles: readonly {name:string;steps:string}[]; cases: readonly {name:string;role:string;path:string;steps:string}[]};
export type SuiteIssue = 'names'|'role'|'assertion'|'steps'|'bounds'|'address';
const uniqueNames=(items:readonly {name:string}[])=>{
 const names=items.map(x=>typeof x?.name==='string'?trimStep(x.name):'');
 return names.every(Boolean)&&new Set(names).size===names.length;
};
// Mirror the existing native browser-step grammar and bounds. The native
// runner remains authoritative, including after synthetic value expansion.
const trimStep=(text:string)=>text.replace(/^\p{White_Space}+|\p{White_Space}+$/gu,'');
const named=(name:string)=>typeof name==='string'&&!!trimStep(name)&&[...name].length<=100&&!/\p{Cc}/u.test(name);
// URL parsing is advisory; the native browser remains the authority. Match
// its normalized loopback origin, no-credentials and serialized length checks.
function localAddress(raw:string,base?:URL):URL|null{
 if(typeof raw!=='string')return null;
 try{
  const url=new URL(trimStep(raw),base);url.hash='';
  if(!['http:','https:'].includes(url.protocol)||!['localhost','127.0.0.1','[::1]'].includes(url.hostname)||url.username||url.password||url.href.length>1000||base&&url.origin!==base.origin)return null;
  return url;
 }catch{return null}
}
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
 if(!s||!Array.isArray(s.roles)||!Array.isArray(s.cases)||!named(s.name)||s.roles.length>10||s.cases.length>30)return 'bounds';
 if(!uniqueNames(s.roles)||!uniqueNames(s.cases)||!s.cases.length)return 'names';
 if(!s.roles.every(r=>named(r.name))||!s.cases.every(c=>named(c.name)))return 'bounds';
 const base=localAddress(s.url);if(!base||s.cases.some(c=>!localAddress(c.path,base)))return 'address';
 const names=new Set(s.roles.map(r=>r.name));
 if(s.cases.some(c=>c.role!==''&&!names.has(c.role)))return 'role';
 if(s.cases.some(c=>typeof c.steps!=='string'||!lines(c.steps).some(line=>/^(?:expect|absent)\p{White_Space}+[^\p{White_Space}]/iu.test(line))))return 'assertion';
 const roleSteps=new Map<string,number>();
 for(const role of s.roles){const count=stepCount(role.steps);if(count===null)return 'steps';roleSteps.set(role.name,count)}
 for(const c of s.cases){const count=stepCount(c.steps);if(count===null||count+(roleSteps.get(c.role)??0)>20)return 'steps'}
 return null;
}

/** A definition match alone cannot prove that every case actually ran. */
export function suiteRunState(last: {state?:unknown;definition_matches?:boolean;data?:{browser?:unknown;failed?:unknown;cases?:unknown}} | null | undefined,suite:Suite):'none'|'historical'|'passed'|'failed'{
 if(!last)return 'none';
 const failed=last.data?.failed,cases=last.data?.cases;
 if(last.definition_matches!==true||suiteIssue(suite)||typeof last.data?.browser!=='string'||!trimStep(last.data.browser)||typeof failed!=='number'||!Number.isSafeInteger(failed)||failed<0||!Array.isArray(cases)||cases.length!==suite.cases.length)return 'historical';
 let failures=0;
 for(let i=0;i<cases.length;i++){
  const result=cases[i],expected=suite.cases[i];
  if(!result||typeof result!=='object'||result.name!==expected.name||result.role!==expected.role||typeof result.passed!=='boolean'||typeof result.text!=='string'||!(result.screenshot===null||typeof result.screenshot==='string'&&!!trimStep(result.screenshot)))return 'historical';
  if(!result.passed)failures++;
 }
 const outcome=failed===0?'passed':'failed';
 if(failures!==failed||last.state!==outcome)return 'historical';
 return outcome;
}
