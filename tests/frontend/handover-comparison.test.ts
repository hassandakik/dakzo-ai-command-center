import test from 'node:test';
import assert from 'node:assert/strict';
import {handoverComparison} from '../../src/app/handover-comparison.ts';

test('editing during a comparison invalidates even a return to identical text',()=>{
 const s=handoverComparison<boolean>(),ticket=s.begin('first')!;
 s.edit();s.edit();assert.equal(s.finish(ticket,true),false);
 assert.equal(s.current('first'),null);
});
test('only the compared text can continue, even if comparison reports a mismatch',()=>{
 const s=handoverComparison<boolean>(),ticket=s.begin('first')!;
 assert.equal(s.finish(ticket,false),true);
 assert.equal(s.current('first'),false);assert.equal(s.current('second'),null);
 s.edit();assert.equal(s.current('first'),null);
});
test('overlapping submissions are rejected and errors permit a retry',()=>{
 const s=handoverComparison<boolean>(),ticket=s.begin('first')!;
 assert.equal(s.begin('second'),null);assert.equal(s.finish(ticket,undefined),false);
 const retry=s.begin('second')!;assert.equal(s.finish(retry,true),true);
 assert.equal(s.current('second'),true);
});
test('a closed or replaced scope cannot accept an old response',()=>{
 const s=handoverComparison<boolean>(),old=s.begin('first')!;
 s.reset();const next=s.begin('next')!;
 assert.equal(s.finish(old,true),false);assert.equal(s.begin('third'),null);
 assert.equal(s.finish(next,true),true);assert.equal(s.current('next'),true);
});
test('starting a new comparison discards a previous successful comparison',()=>{
 const s=handoverComparison<boolean>(),one=s.begin('first')!;
 s.finish(one,true);const next=s.begin('first')!;
 assert.equal(s.current('first'),null);s.finish(next,undefined);
 assert.equal(s.current('first'),null);assert.equal(s.begin('  '),null);
});
