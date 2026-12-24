import assert from 'node:assert/strict';
import test from 'node:test';
import * as development from '../../src/development.ts';

test('a stop request latches the UI before any acknowledgement',()=>{
 assert.equal(development.emergencyStopLatched(false,null,true),true);
});
test('an observed persisted native stop latches a newly opened UI',()=>{
 assert.equal(development.emergencyStopLatched(false,'EMERGENCY_STOP_LATCHED'),true);
});
test('successful polls and unrelated failures cannot release an observed stop',()=>{
 for(const error of [null,'MODEL_UNAVAILABLE','DEVELOPMENT_STATE_UNAVAILABLE']){
  assert.equal(development.emergencyStopLatched(true,error),true);
 }
});
test('an ordinary blocked or unavailable run is not evidence of a persisted stop',()=>{
 for(const error of [null,'MODEL_UNAVAILABLE','DEVELOPMENT_STATE_UNAVAILABLE']){
  assert.equal(development.emergencyStopLatched(false,error),false);
 }
});
test('the stop error explains protected restart without encouraging a bypass',()=>{
 assert.match(development.developmentErrorMessage({code:'EMERGENCY_STOP_LATCHED'}),/protected authorization/i);
});

import { readFileSync } from 'node:fs';
test('emergency button only disables during transmission even without controller', () => {
  const source = readFileSync(new URL('../../src/main.tsx', import.meta.url),'utf8');
  assert.match(source,/className="stop-button" disabled=\{stopping\} onClick=\{stop\}/);
});
