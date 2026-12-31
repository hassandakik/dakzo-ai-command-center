import {test} from 'node:test';
import assert from 'node:assert/strict';
import {suiteIssue,suiteRunState} from '../../src/app/suite-validation.ts';
const fixture=()=>({name:'Example suite',url:'http://localhost:3000',roles:[{name:'staff',steps:''},{name:'visitor',steps:''}],cases:[{name:'Staff can edit',role:'staff',path:'',steps:'click Edit\nexpect Saved'},{name:'Visitor cannot edit',role:'visitor',path:'',steps:'absent Edit'}]});
test('rejects action-only cases and empty assertions, even when another case has a check',()=>{
 for(const steps of ['click Edit','fill Email = expect Saved','expect   ','absent','click expect Saved']){
  const s=fixture();s.cases[1].steps=steps;assert.equal(suiteIssue(s),'assertion',steps);
 }
 const s=fixture();s.cases[1].steps='\r\n  ABSENT Edit\r\n';assert.equal(suiteIssue(s),null);
});
test('rejects removed or renamed roles until their cases are explicitly reassigned',()=>{
 const s=fixture();s.roles[0].name='admin';assert.equal(suiteIssue(s),'role');
 s.cases[0].role='admin';assert.equal(suiteIssue(s),null);
 s.roles.shift();assert.equal(suiteIssue(s),'role');
 s.cases[0].role='';assert.equal(suiteIssue(s),null);
});
test('rejects ambiguous or empty names, including trimmed duplicates',()=>{
 const s=fixture();s.roles[1].name=' staff ';assert.equal(suiteIssue(s),'names');
 s.roles[1].name='visitor';s.cases[1].name=' Staff can edit ';assert.equal(suiteIssue(s),'names');
 s.cases[1].name='   ';assert.equal(suiteIssue(s),'names');
 assert.equal(suiteIssue({...fixture(),roles:[],cases:[]}), 'names');
 assert.equal(suiteIssue({...fixture(),roles:[],cases:[{name:'Public page',role:'',path:'',steps:'expect Hello'}]}),null);
});
const run=(passed:boolean[]= [true,true])=>({state:passed.every(Boolean)?'passed':'failed',definition_matches:true,data:{browser:'Chromium',failed:passed.filter(x=>!x).length,cases:fixture().cases.map(({name,role},i)=>({name,role,passed:passed[i],text:'Recorded case',screenshot:null}))}});
test('unbound or explicitly mismatched runs stay historical, even if every case passed',()=>{
 const s=fixture();assert.equal(suiteRunState(null,s),'none');
 assert.equal(suiteRunState({...run(),definition_matches:undefined},s),'historical');
 assert.equal(suiteRunState({...run(),definition_matches:false},s),'historical');
 assert.equal(suiteRunState({...run([false,false]),definition_matches:false},s),'historical');
});
test('a native definition match distinguishes complete passing and failing recorded outcomes',()=>{
 assert.equal(suiteRunState(run(),fixture()),'passed');
 assert.equal(suiteRunState(run([false,false]),fixture()),'failed');
});
test('incomplete or malformed results cannot become a current-definition outcome',()=>{
 for(const failed of [undefined,NaN,Infinity,-1,0.5,1,3])assert.equal(suiteRunState({...run(),data:{...run().data,failed}},fixture()),'historical');
 assert.equal(suiteRunState({state:'passed',definition_matches:true},fixture()),'historical');
 assert.equal(suiteRunState({state:'passed',definition_matches:true,data:{failed:0}},fixture()),'historical');
 for(const cases of [[],run().data.cases.slice(0,1),[...run().data.cases,...run().data.cases],null,{},[null,null]])assert.equal(suiteRunState({state:'passed',definition_matches:true,data:{browser:'Chromium',failed:0,cases}},fixture()),'historical');
});
test('reordered, repeated, wrongly assigned or nonboolean case results are not evidence',()=>{
 const [a,b]=run().data.cases;
 for(const cases of [[b,a],[a,a],[a,{...b,role:'staff'}],[a,{...b,name:'Other'}],[a,{...b,passed:'true'}],[a,{...b,passed:undefined}]])assert.equal(suiteRunState({state:'passed',definition_matches:true,data:{browser:'Chromium',failed:0,cases}},fixture()),'historical');
});
test('even complete records cannot validate an invalid current suite',()=>{
 const s=fixture();s.cases[0].steps='click Edit';assert.equal(suiteRunState(run(),s),'historical');
});

test('invalid steps cannot save, run, or certify a case even alongside a valid assertion',()=>{
 for(const bad of ['run something','fill Email','fill = value','fill Email = ','click','click '+ 'x'.repeat(301),'click bad\u0000target']){
  const s=fixture();s.cases[1].steps=`${bad}\nabsent Edit`;
  assert.equal(suiteIssue(s),'steps',bad);
  assert.equal(suiteRunState(run(),s),'historical',bad);
 }
});
test('role setup and the combined 20-step limit are checked before any case is run',()=>{
 const s=fixture();s.roles[0].steps='fill Email';assert.equal(suiteIssue(s),'steps');
 s.roles[0].steps=Array(19).fill('click Setup').join('\n');assert.equal(suiteIssue(s),'steps');
 assert.equal(suiteRunState(run(),s),'historical');
 s.roles[0].steps=Array(18).fill('click Setup').join('\n');assert.equal(suiteIssue(s),null);
 s.roles[0].steps=Array(21).fill('click Setup').join('\n');s.cases[0].role='';assert.equal(suiteIssue(s),'steps');
});
test('native-compatible step whitespace, operands, and exact character bounds remain usable',()=>{
 const s=fixture();s.roles[0].steps='fill Email = a=b';s.cases[0].steps='click\u0085Edit\nEXPECT '+ '😀'.repeat(300);
 assert.equal(suiteIssue(s),null);assert.equal(suiteRunState(run(),s),'passed');
 s.cases[0].steps='expect '+ '😀'.repeat(301);assert.equal(suiteIssue(s),'steps');
});

test('native suite limits apply to names and role/case counts before save or current-result display',()=>{
 for(const name of ['','   ','bad\u0000name','😀'.repeat(101)]){
  const s=fixture();s.name=name;assert.equal(suiteIssue(s),'bounds');assert.equal(suiteRunState(run(),s),'historical');
  const r=fixture();r.roles[1].name=name;r.cases[1].role=name;assert.equal(suiteIssue(r),name.trim()?'bounds':'names');
  const c=fixture();c.cases[1].name=name;assert.equal(suiteIssue(c),name.trim()?'bounds':'names');
 }
 const s=fixture();s.name='😀'.repeat(100);s.roles=Array.from({length:10},(_,i)=>({name:`role ${i}`,steps:''}));s.cases=Array.from({length:30},(_,i)=>({name:`case ${i}`,role:'role 0',path:'',steps:'expect Hello'}));assert.equal(suiteIssue(s),null);
 s.roles.push({name:'extra',steps:''});assert.equal(suiteIssue(s),'bounds');s.roles.pop();s.cases.push({name:'extra',role:'',path:'',steps:'expect Hello'});assert.equal(suiteIssue(s),'bounds');
});
test('suite and case addresses must stay on the same loopback origin without credentials',()=>{
 for(const url of ['https://example.invalid','file:///tmp/example','http://localhost.example.invalid','http://user:pass@localhost:3000','http://localhost:3000/'+ 'x'.repeat(1000)]){
  const s=fixture();s.url=url;assert.equal(suiteIssue(s),'address',url);assert.equal(suiteRunState(run(),s),'historical');
 }
 for(const path of ['//example.invalid/','http://localhost:3001/','https://localhost:3000/','http://127.0.0.1:3000/','//user@localhost:3000/','/'+ 'x'.repeat(1000)]){
  const s=fixture();s.cases[1].path=path;assert.equal(suiteIssue(s),'address',path);
 }
 for(const url of ['http://localhost:3000/a','http://127.0.0.1:3000/a','https://[::1]:3000/a']){
  const s=fixture();s.url=url;s.cases[0].path='../b?x=1#fragment';s.cases[1].path='/public';assert.equal(suiteIssue(s),null,url);
 }
});
test('current results require browser attribution and actual case evidence metadata',()=>{
 const good=run(),[a,b]=good.data.cases;
 for(const browser of [undefined,'',null,42])assert.equal(suiteRunState({...good,data:{...good.data,browser}},fixture()),'historical');
 for(const broken of [{...b,text:undefined},{...b,text:42},{...b,screenshot:undefined},{...b,screenshot:42},{...b,screenshot:''}])assert.equal(suiteRunState({...good,data:{...good.data,cases:[a,broken]}},fixture()),'historical');
 assert.equal(suiteRunState({...good,data:{...good.data,cases:[a,{...b,screenshot:'artifact-id'}]}},fixture()),'passed');
});

test('a run must agree with its recorded terminal state, not just its case totals',()=>{
 for(const state of [undefined,null,'','running','unknown','failed',true])assert.equal(suiteRunState({...run(),state},fixture()),'historical',String(state));
 for(const state of [undefined,null,'running','passed'])assert.equal(suiteRunState({...run([true,false]),state},fixture()),'historical',String(state));
 assert.equal(suiteRunState(run(),fixture()),'passed');
 assert.equal(suiteRunState(run([true,false]),fixture()),'failed');
});
