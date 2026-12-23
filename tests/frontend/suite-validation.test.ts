import {test} from 'node:test';
import assert from 'node:assert/strict';
import {suiteIssue,suiteRunState} from '../../src/app/suite-validation.ts';
const fixture=()=>({roles:[{name:'staff'},{name:'visitor'}],cases:[{name:'Staff can edit',role:'staff',steps:'click Edit\nexpect Saved'},{name:'Visitor cannot edit',role:'visitor',steps:'absent Edit'}]});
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
 assert.equal(suiteIssue({roles:[],cases:[]}), 'names');
 assert.equal(suiteIssue({roles:[],cases:[{name:'Public page',role:'',steps:'expect Hello'}]}),null);
});
test('unbound or explicitly mismatched runs stay historical, even if every case passed',()=>{
 assert.equal(suiteRunState(null),'none');
 assert.equal(suiteRunState({data:{failed:0}}),'historical');
 assert.equal(suiteRunState({definition_matches:false,data:{failed:0}}),'historical');
 assert.equal(suiteRunState({definition_matches:false,data:{failed:2}}),'historical');
});
test('a native definition match distinguishes passing and failing recorded outcomes',()=>{
 assert.equal(suiteRunState({definition_matches:true,data:{failed:0}}),'passed');
 assert.equal(suiteRunState({definition_matches:true,data:{failed:2}}),'failed');
});
test('incomplete or malformed results cannot become a passing current-definition outcome',()=>{
 for(const failed of [undefined,NaN,Infinity,-1,0.5])assert.equal(suiteRunState({definition_matches:true,data:{failed}}),'historical');
 assert.equal(suiteRunState({definition_matches:true}),'historical');
});
