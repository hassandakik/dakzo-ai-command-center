import assert from 'node:assert/strict';
import {test} from 'node:test';
import {missing,passed,type ReviewState} from '../../src/app/review-completeness.ts';
type Opinion=ReviewState['reviews'][number];
const opinion=(model:string,extra:Partial<Opinion>={}):Opinion=>({model,independent:true,part:false,ok:true,problems:[],error:null,...extra});
const state=(...reviews:Opinion[]):ReviewState=>({reviews});
const kept={result:'kept' as const};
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
