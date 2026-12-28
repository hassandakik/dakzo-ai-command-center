import assert from 'node:assert/strict';
import test from 'node:test';
import {requireTaskRows,requireTaskSubmissionId,requireIntegrationRows,requireDashboardView,requireDashboardAvailability,requireModelView} from '../../src/registry-view.ts';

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

const model={run_id:'run-1',model:'qwen2.5-coder:3b',model_digest:'a'.repeat(64),mode:'evaluate',review_only:false,can_start:true,status:'READY',phase:'NOT_STARTED',current_case:0,total_cases:4,completed_cases:0,passed_cases:0,elapsed_ms:0,case_budget_seconds:60,run_budget_seconds:180,server_version:null,model_info:null,cases:[],cancellation_requested:false,cancelled_while_waiting_for_generation:false,client_request_ended:false,provider_compute_stopped_verified:false,evidence_verified:false,evidence_sha256:null,error:null};
const result={id:'trace',expected:'B',answer:null,explanation:null,passed:false,elapsed_ms:30,prompt_tokens:20,output_tokens:12,eval_ns:20,load_ns:0,total_ns:25,resources:null};
test('model evaluation accepts native ready, provisional and completed response fields',()=>{
 assert.equal(requireModelView(model),model);
 const provisional={...model,mode:'cancel',status:'RUNNING',can_start:false,current_case:1,total_cases:1,completed_cases:1,cases:[result]};
 assert.equal(requireModelView(provisional),provisional);
 const completed={...model,review_only:true,can_start:false,status:'COMPLETE',phase:'FINISHED',completed_cases:1,passed_cases:1,cases:[{...result,answer:'B',explanation:'inert text',passed:true,resources:{loaded_bytes:100,vram_bytes:0,context_length:null}}],model_info:{name:model.model,digest:model.model_digest,size_bytes:100,parameters:'3B',quantization:'Q4'},server_version:'0.1',client_request_ended:true,evidence_verified:true,evidence_sha256:'b'.repeat(64)};
 assert.equal(requireModelView(completed),completed);
});
test('malformed model evaluation envelope cannot publish render state or truthy evidence',()=>{
 for(const bad of [null,[],{}, {...model,mode:'unknown'},{...model,phase:{}},{...model,run_id:[]},{...model,status:null},{...model,model_digest:{}},{...model,model:{}},{...model,server_version:undefined},{...model,model_info:[]},{...model,model_info:{name:'model'}},{...model,cases:null},{...model,cases:{}},{...model,current_case:-1},{...model,total_cases:1.5},{...model,completed_cases:Infinity},{...model,passed_cases:NaN},{...model,elapsed_ms:Number.MAX_SAFE_INTEGER+1},{...model,case_budget_seconds:'60'},{...model,run_budget_seconds:-1},{...model,review_only:'false'},{...model,can_start:1},{...model,cancellation_requested:'false'},{...model,cancelled_while_waiting_for_generation:{}},{...model,client_request_ended:0},{...model,provider_compute_stopped_verified:'false'},{...model,evidence_verified:'false'},{...model,evidence_sha256:{}},{...model,error:[]}])assert.throws(()=>requireModelView(bad),/malformed/);
});
test('malformed model case and resource fields cannot reach the result renderer',()=>{
 for(const bad of [null,[],{}, {...result,id:[]},{...result,expected:{}},{...result,answer:{}},{...result,explanation:undefined},{...result,passed:'false'},{...result,elapsed_ms:NaN},{...result,prompt_tokens:-1},{...result,output_tokens:0},{...result,eval_ns:0},{...result,load_ns:-1},{...result,total_ns:1.5},{...result,resources:[]},{...result,resources:{loaded_bytes:100,vram_bytes:0,context_length:undefined}},{...result,resources:{loaded_bytes:'100',vram_bytes:0,context_length:null}},{...result,resources:{loaded_bytes:100,vram_bytes:-1,context_length:null}}])assert.throws(()=>requireModelView({...model,cases:[bad]}),/malformed/);
});

test('native snapshot permits absent lab, unavailable lab and present lab',()=>{
 for(const [available,view] of [[true,null],[false,null],[true,{run_id:'run-1'}]])assert.doesNotThrow(()=>requireDashboardAvailability(available,view));
});
test('contradictory unavailable lab cannot silently publish a fresh observation',()=>{
 for(const view of [{run_id:'run-1'},false,0,'',[]])assert.throws(()=>requireDashboardAvailability(false,view),/Dashboard availability malformed/);
});
test('missing dashboard or non-Boolean availability cannot publish a fresh observation',()=>{
 for(const [available,view] of [[true,undefined],[false,undefined],[undefined,null],['false',null],[0,null]])assert.throws(()=>requireDashboardAvailability(available,view),/Dashboard availability malformed/);
});

test('native canonical UUID v4 task acknowledgement is accepted',()=>{
 for(const variant of ['8','9','a','b'])assert.doesNotThrow(()=>requireTaskSubmissionId('01234567-89ab-4cde-'+variant+'123-456789abcdef'));
});
test('malformed acknowledgement cannot consume the request key',()=>{
 const id='01234567-89ab-4cde-8123-456789abcdef';
 for(const bad of [undefined,null,false,{},[],0,'',id.toUpperCase(),id+'\n',id.replace('-4','-1'),id.replace('-8123','-0123')])assert.throws(()=>requireTaskSubmissionId(bad),/Task submission response malformed/);
});
