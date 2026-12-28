import assert from 'node:assert/strict';
import test from 'node:test';
import {requireTaskRows,requireIntegrationRows,requireDashboardView} from '../../src/registry-view.ts';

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

const dashboard={run_id:'run-1',mode:'hold',review_only:false,can_start:true,task_id:null,task_state:'READY',operation_state:null,worker_state:'NOT_STARTED',host_pid:null,worker_pid:null,stop_latched:true,stop_generation:0,active_leases:0,unresolved_operations:0,termination_confirmed:false,stop_confirmed:false,stop_latency_ms:null,termination_reason:null,file_count:null,evidence_sha256:null,evidence_verified:false,error:null};
test('dashboard lab accepts native nullable and measured render fields without copying',()=>{
 assert.equal(requireDashboardView(dashboard),dashboard);
 const measured={...dashboard,mode:'count',can_start:false,task_id:'task-1',operation_state:'COMPLETE',host_pid:123,worker_pid:124,termination_confirmed:true,stop_latency_ms:20,termination_reason:'count',file_count:3,evidence_sha256:'a'.repeat(64),evidence_verified:true,error:'diagnostic'};
 assert.equal(requireDashboardView(measured),measured);
});
test('malformed dashboard lab view cannot crash render or claim Boolean evidence',()=>{
 for(const bad of [null,[],{}, {...dashboard,worker_state:undefined},{...dashboard,worker_state:[]},{...dashboard,task_state:{}},{...dashboard,operation_state:{}},{...dashboard,mode:'unknown'},{...dashboard,host_pid:0x100000000},{...dashboard,worker_pid:-1},{...dashboard,stop_generation:-1},{...dashboard,active_leases:1.5},{...dashboard,unresolved_operations:NaN},{...dashboard,stop_latched:'false'},{...dashboard,can_start:'false'},{...dashboard,review_only:0},{...dashboard,termination_confirmed:'false'},{...dashboard,stop_confirmed:'false'},{...dashboard,stop_latency_ms:-1},{...dashboard,termination_reason:{}},{...dashboard,file_count:0x100000000},{...dashboard,evidence_sha256:{}},{...dashboard,evidence_verified:'false'},{...dashboard,error:{}}])assert.throws(()=>requireDashboardView(bad),/malformed/);
});
