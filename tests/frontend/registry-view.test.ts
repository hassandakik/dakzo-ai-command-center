import assert from 'node:assert/strict';
import test from 'node:test';
import {requireTaskRows,requireIntegrationRows} from '../../src/registry-view.ts';

test('native task registry permits empty and valid nullable rows without copying',()=>{
 const rows=[{id:'task-1',state:'BLOCKED',blocker:null,version:1},{id:'task-2',state:'BLOCKED',blocker:'DENIED',version:2}];
 assert.equal(requireTaskRows(rows),rows);assert.deepEqual(requireTaskRows([]),[]);
});
test('malformed task registry cannot publish a crashing or misleading row',()=>{
 const valid={id:'task-1',state:'BLOCKED',blocker:null,version:1};
 for(const bad of [null,{},[null],[{}],[{...valid,id:{}}],[{...valid,state:[]}],[{...valid,blocker:{}}],[{...valid,version:NaN}],[{...valid,version:1.5}],[{...valid,version:'1'}],[valid,{...valid,blocker:undefined}]])assert.throws(()=>requireTaskRows(bad),/malformed/);
});
test('native integration history permits empty, unknown and verified counts',()=>{
 const rows=[{id:'lab-1',state:'UNKNOWN',file_count:null,evidence_verified:false},{id:'lab-2',state:'COMPLETE',file_count:0,evidence_verified:true}];
 assert.equal(requireIntegrationRows(rows),rows);assert.deepEqual(requireIntegrationRows([]),[]);
});
test('malformed integration history cannot publish a crashing row or false verification',()=>{
 const valid={id:'lab-1',state:'COMPLETE',file_count:3,evidence_verified:true};
 for(const bad of [null,{},[null],[{}],[{...valid,id:{}}],[{...valid,state:[]}],[{...valid,file_count:{}}],[{...valid,file_count:-1}],[{...valid,file_count:0x100000000}],[{...valid,file_count:1.5}],[{...valid,evidence_verified:'false'}],[valid,{...valid,evidence_verified:undefined}]])assert.throws(()=>requireIntegrationRows(bad),/malformed/);
});
