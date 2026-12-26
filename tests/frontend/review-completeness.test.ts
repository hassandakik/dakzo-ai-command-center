import assert from 'node:assert/strict';
import {test} from 'node:test';
import {missing,passed,type ReviewState} from '../../src/app/review-completeness.ts';
type Opinion=ReviewState['reviews'][number];
const opinion=(model:string,extra:Partial<Opinion>={}):Opinion=>({model,independent:true,part:false,ok:true,problems:extra.ok===false?['Reported defect']:[],error:null,...extra});
const state=(...reviews:Opinion[]):ReviewState=>({reviews});
const reportDigest='a'.repeat(64);
const kept={result:'kept' as const,by:'owner' as const,answer:'Reviewed the evidence',ms:201};
test('a complete distinct local review satisfies the configured risk threshold',()=>{
 assert.equal(passed('simple'),true);
 assert.equal(passed('significant',state(opinion('a'))),true);
 assert.equal(passed('critical',state(opinion('a'),opinion('b'))),true);
 assert.equal(passed('critical',state(opinion('a'))),false);
});
test('partial approvals never satisfy the required coverage',()=>{
 assert.equal(passed('significant',state(opinion('a',{part:true}))),false);
 assert.equal(passed('critical',state(opinion('a'),opinion('b',{part:true}))),false);
});
test('duplicate or empty reviewer identities never increase the count',()=>{
 assert.equal(passed('critical',state(opinion('a'),opinion('a'))),false);
 assert.equal(passed('critical',state(opinion('a'),opinion(' A '))),false);
 assert.equal(passed('significant',state(opinion('  '))),false);
});
test('failed, incomplete, same-model and running reviews never satisfy coverage',()=>{
 assert.equal(passed('significant',state(opinion('a',{ok:null}))),false);
 assert.equal(passed('significant',state(opinion('a',{independent:false}))),false);
 assert.equal(passed('significant',state(opinion('a',{error:'failed'}))),false);
 assert.equal(passed('significant',{...state(opinion('a')),running:1}),false);
});
test('reported defects remain visible even from a partial reviewer',()=>{
 assert.equal(passed('significant',state(opinion('a'),opinion('b',{ok:false,part:true}))),false);
 assert.equal(passed('significant',state(opinion('a'),opinion('b',{ok:false,part:true})),kept),true);
});
test('settling a disagreement does not supply missing or duplicate reviews',()=>{
 assert.equal(passed('critical',state(opinion('a'),opinion('b',{ok:false,part:true})),kept),false);
 assert.equal(passed('critical',state(opinion('a'),opinion('a',{ok:false})),kept),false);
 assert.equal(passed('critical',state(opinion('a'),opinion('b',{ok:false})),kept),true);
});
test('unknown risk and absent risk do not silently become simple',()=>{
 assert.equal(passed(undefined),false);
 assert.equal(passed('unexpected'),false);
});
test('missing coverage counts only distinct complete responses, including dissent',()=>{
 assert.equal(missing('critical',state(opinion('a'),opinion(' A '),opinion('b',{part:true}))),1);
 assert.equal(missing('critical',state(opinion('a'),opinion('b',{ok:false}))),0);
 assert.equal(missing('significant',state(opinion('a',{error:'failed'}))),1);
});

test('a fresh proposal review cannot reuse a previous disagreement settlement',()=>{
 const review={...state(opinion('a',{ok:false,problems:['New defect']})),ms:200};
 for(const ms of [undefined,199,200,NaN,Infinity,-1,200.5]){
  const settlement={...kept,ms};
  assert.equal(passed('significant',review,settlement),false,String(ms));
 }
 assert.equal(passed('significant',review,{...kept,ms:201}),true);
 assert.equal(passed('significant',review,{result:'passed',by:'test',test:'regression',report:'report.xml',sha256:reportDigest,ms:201}),true);
 assert.equal(passed('significant',review,{result:'failed',ms:201}),false);
});
test('invalid review times cannot turn a settlement into current evidence',()=>{
 for(const ms of [NaN,Infinity,-1,0,1.5]){
  const review={...state(opinion('a',{ok:false,problems:['Defect']})),ms};
  assert.equal(passed('significant',review,{...kept,ms:200}),false,String(ms));
 }
});

test('contradictory and malformed verdict evidence cannot mark review complete',()=>{
 for(const bad of [opinion('b',{problems:['Defect']}),opinion('b',{ok:false,problems:[]}),opinion('b',{problems:[' ']}),opinion('b',{problems:null as unknown as string[]}),opinion('b',{problems:[42 as unknown as string]})]){
  assert.equal(missing('significant',state(bad)),1);
  assert.equal(passed('significant',state(bad),kept),false);
  assert.equal(passed('significant',state(opinion('a'),bad),kept),false);
 }
});
test('malformed records neither crash coverage calculations nor certify a review',()=>{
 for(const bad of [null,undefined,42,{},[]] as unknown as Opinion[]){
  assert.equal(missing('critical',state(opinion('a'),bad)),1);
  assert.equal(passed('significant',state(opinion('a'),bad)),false);
 }
});
test('a well-formed failed attempt does not invalidate other complete reviews',()=>{
 const failure=opinion('b',{ok:null,error:'REVIEW_UNREADABLE'});
 assert.equal(passed('significant',state(opinion('a'),failure)),true);
 assert.equal(missing('critical',state(opinion('a'),failure)),1);
});

test('malformed reviewer identity or flags cannot be hidden behind a valid approval',()=>{
 const good=opinion('a');
 for(const [key,values] of Object.entries({model:[undefined,null,42,' ',''],independent:[undefined,null,0,'true'],part:[undefined,null,0,'false']})){
  for(const value of values){
   const bad={...opinion('b'),[key]:value};
   assert.equal(passed('significant',state(good,bad)),false,`${key}: ${String(value)}`);
   const dissent={...bad,ok:false,problems:['Defect']};
   assert.equal(passed('significant',state(good,dissent),kept),false,`${key}: ${String(value)} (settled)`);
  }
 }
});
test('valid non-independent and partial opinions retain their advisory behavior',()=>{
 const good=opinion('a');
 for(const extra of [{independent:false},{part:true}]){
  assert.equal(passed('significant',state(good,opinion('b',extra))),true);
  assert.equal(passed('significant',state(good,opinion('b',{...extra,ok:false}))),false);
 }
});

test('a settlement must contain consistent recorded evidence even for an untimestamped commit',()=>{
 const review=state(opinion('a',{ok:false}));
 const owner={result:'kept' as const,by:'owner' as const,answer:'Inspected the business rule',ms:201};
 const proof={result:'passed' as const,by:'test' as const,test:'regression',report:'report.xml',sha256:reportDigest,ms:201};
 for(const bad of [{result:'kept' as const},{...owner,ms:undefined},{...owner,ms:0},{...owner,ms:Infinity},{...owner,answer:' '},{...owner,by:'test' as const},{...proof,by:'owner' as const},{...proof,test:''},{...proof,report:' '}]){
  assert.equal(passed('significant',review,bad),false,JSON.stringify(bad));
 }
 assert.equal(passed('significant',review,owner),true);
 assert.equal(passed('significant',review,proof),true);
});

test('a test settlement must identify the recorded report bytes, not just its filename',()=>{
 const review=state(opinion('a',{ok:false}));
 const proof={result:'passed' as const,by:'test' as const,test:'regression',report:'report.xml',ms:201};
 for(const sha256 of [undefined,null,42,'','a'.repeat(63),'a'.repeat(65),'g'.repeat(64),'A'.repeat(64)]){
  assert.equal(passed('significant',review,{...proof,sha256} as Parameters<typeof passed>[2]),false,String(sha256));
 }
 assert.equal(passed('significant',review,{...proof,sha256:reportDigest} as Parameters<typeof passed>[2]),true);
});
