import assert from 'node:assert/strict';
import test from 'node:test';
import './registry-view.test.ts';
import './lab-consent.test.ts';
import './repository-live-view.test.ts';
import './patch-view.test.ts';
import './historical-view.test.ts';
import './supervisor-view.test.ts';
import './startup-view.test.ts';
import {connectionHealth} from '../../src/command-center.ts';
import {developmentModelRequest,boundedDevelopmentLogs,changeFallbackModel,developmentArtifactControls,developmentControls,developmentErrorMessage,developmentPollError,developmentRunFailureMessage,emergencyStopEnabled,fallbackAuthorizationMessage,selectDevelopmentModel} from '../../src/development.ts';

test('reports connecting before the first controller observation',()=>{
 const health=connectionHealth({controllerAvailable:false,lastSuccessAt:null,controllerError:false,now:10_000});
 assert.equal(health.state,'connecting');
 assert.equal(health.current,false);
});

test('reports a recent controller observation as connected',()=>{
 const health=connectionHealth({controllerAvailable:true,lastSuccessAt:8_500,controllerError:false,now:10_000});
 assert.equal(health.state,'connected');
 assert.equal(health.current,true);
 assert.equal(health.ageMs,1_500);
});

test('marks an old observation stale so command controls fail closed',()=>{
 const health=connectionHealth({controllerAvailable:true,lastSuccessAt:6_999,controllerError:false,now:10_000,staleAfterMs:3_000});
 assert.equal(health.state,'stale');
 assert.equal(health.current,false);
 assert.equal(health.ageMs,3_001);
});

test('reports a rejected controller poll as unavailable',()=>{
 const health=connectionHealth({controllerAvailable:false,lastSuccessAt:9_900,controllerError:true,now:10_000});
 assert.equal(health.state,'unavailable');
 assert.equal(health.current,false);
});

test('a backward clock cannot make a future dashboard observation current',()=>{
 const health=connectionHealth({controllerAvailable:true,lastSuccessAt:10001,controllerError:false,now:10000});
 assert.equal(health.current,false);
 assert.equal(health.state,'unavailable');
 assert.equal(health.ageMs,null);
});

test('invalid timestamps and staleness limits never enable controller controls',()=>{
 const good={controllerAvailable:true,lastSuccessAt:8_500,controllerError:false,now:10_000};
 for(const overrides of [{now:NaN},{now:Infinity},{lastSuccessAt:NaN},{lastSuccessAt:Infinity},{lastSuccessAt:-Infinity},{staleAfterMs:NaN},{staleAfterMs:Infinity},{staleAfterMs:-1},{now:Number.MAX_VALUE,lastSuccessAt:-Number.MAX_VALUE}]){
  const health=connectionHealth({...good,...overrides});
  assert.equal(health.current,false,JSON.stringify(overrides));
  assert.equal(health.state,'unavailable');
  assert.equal(health.ageMs,null);
 }
});

test('error observations never expose nonfinite age',()=>{
 const health=connectionHealth({controllerAvailable:false,lastSuccessAt:NaN,controllerError:true,now:10_000});
 assert.equal(health.state,'unavailable');
 assert.equal(health.current,false);
 assert.equal(health.ageMs,null);
});

test('valid observations retain exact staleness boundary and reject clock rollback',()=>{
 const input={controllerAvailable:true,lastSuccessAt:10_000,controllerError:false,now:13_000};
 assert.equal(connectionHealth(input).current,true);
 assert.equal(connectionHealth({...input,now:13_001}).state,'stale');
 assert.equal(connectionHealth({...input,now:9_999}).ageMs,null);
 assert.equal(connectionHealth({...input,controllerError:true}).ageMs,3000);
});

test('development start requires a prepared authorization and meaningful objective',()=>{
 assert.deepEqual(developmentControls('READY',false,'Implement the feature'),{canStart:false,canCancel:false,canRecover:false,canPause:false,canResume:false});
 assert.deepEqual(developmentControls('READY',true,'   '),{canStart:false,canCancel:false,canRecover:false,canPause:false,canResume:false});
 assert.deepEqual(developmentControls('READY',true,'Implement the feature'),{canStart:true,canCancel:false,canRecover:false,canPause:false,canResume:false});
});

test('active development can only be cancelled',()=>{
 for(const status of ['COPYING','BASELINE_TEST','PLANNING','IMPLEMENTING','TESTING','DIAGNOSING','REPAIRING','VERIFYING']){
  assert.deepEqual(developmentControls(status,true,'objective'),{canStart:false,canCancel:true,canRecover:false,canPause:status!=='COPYING',canResume:false});
 }
});

test('autonomous work exposes pause and safe resume without enabling a second start',()=>{
 assert.deepEqual(developmentControls('IMPLEMENTING',true,'objective'),{canStart:false,canCancel:true,canRecover:false,canPause:true,canResume:false});
 assert.deepEqual(developmentControls('PAUSING',true,'objective'),{canStart:false,canCancel:true,canRecover:false,canPause:false,canResume:false});
 assert.deepEqual(developmentControls('PAUSED',true,'objective'),{canStart:false,canCancel:true,canRecover:false,canPause:false,canResume:true});
 assert.deepEqual(developmentControls('INTERRUPTED',true,'objective'),{canStart:false,canCancel:false,canRecover:true,canPause:false,canResume:false});
});

test('failed and cancelled development runs recover into a fresh run',()=>{
 assert.deepEqual(developmentControls('FAILED',true,'objective'),{canStart:false,canCancel:false,canRecover:true,canPause:false,canResume:false});
 assert.deepEqual(developmentControls('CANCELLED',true,'objective'),{canStart:false,canCancel:false,canRecover:true,canPause:false,canResume:false});
 assert.deepEqual(developmentControls('COMPLETED',true,'objective'),{canStart:false,canCancel:false,canRecover:false,canPause:false,canResume:false});
});

test('development logs retain only the newest bounded entries',()=>{
 assert.deepEqual(boundedDevelopmentLogs(['one','two','three','four'],3),['two','three','four']);
 assert.deepEqual(boundedDevelopmentLogs(['one'],0),[]);
});

test('successful status polling preserves action errors but clears a recovered poll error',()=>{
 const unavailable=developmentPollError('',false);
 assert.match(unavailable,/status is unavailable/i);
 assert.equal(developmentPollError('Project preparation was rejected.',true),'Project preparation was rejected.');
 assert.equal(developmentPollError(unavailable,true),'');
});

test('model selection retains an installed choice and otherwise uses the first installed model',()=>{
 const models=[{name:'deepseek-coder:6.7b',size:1,modified_at:'now'},{name:'qwen2.5-coder:7b',size:2,modified_at:'now'}];
 assert.equal(selectDevelopmentModel(models,'qwen2.5-coder:7b'),'qwen2.5-coder:7b');
 assert.equal(selectDevelopmentModel(models,'removed:latest'),'deepseek-coder:6.7b');
 assert.equal(selectDevelopmentModel([], 'qwen2.5-coder:7b'),'');
});

test('development errors explain unavailable models and expose sanitized checkpoint diagnostics',()=>{
 assert.match(developmentErrorMessage({code:'MODEL_UNAVAILABLE'}),/not installed/i);
 assert.match(developmentErrorMessage({code:'LOCAL_SERVER_UNAVAILABLE'}),/Ollama/i);
 assert.match(developmentErrorMessage({code:'MODEL_LIST_REJECTED'}),/model list/i);
 assert.match(developmentErrorMessage({code:'PROJECT_BUDGET_REJECTED'}),/60 minutes/i);
 assert.equal(developmentErrorMessage({code:'GIT_CHECKPOINT_ANCESTRY_FAILED',diagnostic:'Git diagnostic: command=git merge-base; exit=1; stderr='}),'Git diagnostic: command=git merge-base; exit=1; stderr=');
 assert.match(developmentErrorMessage(new Error('unknown')),/rejected/i);
});

test('consumed approval and provider-policy failures give safe recovery guidance',()=>{
 assert.match(developmentErrorMessage({code:'AUTHORIZATION_REQUIRED'}),/inspect.*again/i);
 assert.match(developmentErrorMessage({code:'AUTHORIZATION_REJECTED'}),/fresh run/i);
 assert.match(developmentErrorMessage({code:'CLOUD_MODEL_NOT_AUTHORIZED'}),/not authorized/i);
 assert.match(developmentErrorMessage({code:'MODEL_METADATA_REJECTED'}),/no task prompt was sent/i);
 assert.match(developmentErrorMessage({code:'MODEL_CONTEXT_BUDGET_EXCEEDED'}),/not silently truncated/i);
});

test('verified artifacts require explicit approval before export',()=>{
 assert.deepEqual(developmentArtifactControls('COMPLETED',false,''),{canApprove:true,canExport:false});
 assert.deepEqual(developmentArtifactControls('COMPLETED',true,''),{canApprove:false,canExport:false});
 assert.deepEqual(developmentArtifactControls('COMPLETED',true,'C:\\exports\\dakzo'),{canApprove:false,canExport:true});
 assert.deepEqual(developmentArtifactControls('FAILED',true,'C:\\exports\\dakzo'),{canApprove:false,canExport:false});
});

test('development errors identify missing verified build prerequisites and approval gates',()=>{
 assert.match(developmentErrorMessage({code:'VERIFICATION_PROFILE_NOT_QUALIFIED',diagnostic:'Planned image: localhost/dakzo/rust-build:1'}),/rust-build:1/i);
 assert.match(developmentErrorMessage({code:'EXPORT_NOT_APPROVED'}),/approve/i);
 assert.match(developmentErrorMessage({code:'EXPORT_DESTINATION_EXISTS'}),/already exists/i);
});

test('emergency stop remains available for active AI development without the legacy controller',()=>{
 assert.equal(emergencyStopEnabled(false,'PLANNING'),true);
 assert.equal(emergencyStopEnabled(false,'CANCELLING'),true);
 assert.equal(emergencyStopEnabled(false,'IDLE'),false);
 assert.equal(emergencyStopEnabled(true,'IDLE'),true);
});

test('model recovery exhaustion explains the failed phase and explicit fallback recovery',()=>{
 const message=developmentRunFailureMessage('MODEL_RECOVERY_EXHAUSTED',[{role:'Architect',model:'qwen2.5-coder:3b',duration_ms:1200,tokens:80,tokens_per_second:12,outcome:'invalid:PLAN_JSON_INVALID'}]);
 assert.match(message,/planning/i);
 assert.match(message,/two bounded attempts/i);
 assert.match(message,/qwen2\.5-coder:3b/i);
 assert.match(message,/select an installed fallback/i);
 assert.match(message,/explicitly authorize/i);
 assert.match(message,/PLAN_JSON_INVALID/i);
});

test('terminal run errors use the actionable error catalogue instead of raw codes',()=>{
 assert.match(developmentRunFailureMessage('MODEL_UNAVAILABLE',[]),/not installed/i);
 assert.match(developmentRunFailureMessage('EXPORT_NOT_APPROVED',[]),/approve/i);
});

test('fallback status never implies authorization from selection alone',()=>{
 assert.match(fallbackAuthorizationMessage('',false),/no fallback selected/i);
 assert.match(fallbackAuthorizationMessage('qwen2.5-coder:7b',false),/not authorized/i);
 assert.match(fallbackAuthorizationMessage('qwen2.5-coder:7b',true),/explicitly authorized/i);
});

test('changing the fallback model always clears prior authorization',()=>{
 assert.deepEqual(changeFallbackModel('qwen2.5-coder:7b'),{fallbackModel:'qwen2.5-coder:7b',allowEscalation:false});
 assert.deepEqual(changeFallbackModel(''),{fallbackModel:'',allowEscalation:false});
});

import {coordinateReads,type ControllerReads} from '../../src/status-poll.ts';

function controllerFixture(){
 const reads:ControllerReads={};
 const state={pending:{current:false},stopPending:{current:false},revision:{current:0}};
 const events:string[]=[];
 const gate=Promise.withResolvers<void>();
 const started=Promise.withResolvers<void>();
 const slow=async(current:()=>boolean)=>{
  events.push('start');
  started.resolve();
  await gate.promise;
  if(current())events.push('finish');
 };
 const record=async()=>{events.push('read')};
 const run=(registry:boolean,...steps:Parameters<typeof coordinateReads>[3])=>coordinateReads(reads,state,registry,steps);
 return {state,events,gate,started,slow,record,run};
}

test('registry waits for dashboard and duplicate refreshes and ticks are dropped',async()=>{
 const f=controllerFixture();
 const dashboard=f.run(false,f.slow);
 await f.started.promise;
 const registry=f.run(true,f.record,f.record);
 let duplicateFinished=false;
 const duplicate=f.run(true,f.record).then(()=>{duplicateFinished=true});
 try{
  await f.run(false,f.record);
  await new Promise<void>(resolve=>setImmediate(resolve));
  assert.equal(duplicateFinished,false);
  assert.deepEqual(f.events,['start']);
 }finally{
  f.gate.resolve();
  await Promise.all([dashboard,registry,duplicate]);
 }
 assert.equal(duplicateFinished,true);
 assert.deepEqual(f.events,['start','finish','read','read']);
});

for(const registry of [true,false]){
 test('stop invalidates '+(registry?'active registry':'dashboard and queued registry'),async()=>{
  const f=controllerFixture();
  const active=f.run(registry,f.slow,f.record);
  await f.started.promise;
  const queued=f.run(true,f.record);
  f.state.stopPending.current=true;
  f.state.revision.current++;
  await f.run(true,f.record);
  f.state.stopPending.current=false;
  f.gate.resolve();
  await Promise.all([active,queued]);
  assert.deepEqual(f.events,['start']);
  await f.run(false,f.record);
  assert.deepEqual(f.events,['start','read']);
 });
}

test('latest post-submit registry refresh survives stale work',async()=>{
 const f=controllerFixture();
 const active=f.run(true,f.slow,f.record);
 await f.started.promise;
 f.state.pending.current=true;
 f.state.revision.current++;
 await f.run(true,f.record);
 f.state.pending.current=false;
 const next=f.run(true,f.record);
 f.gate.resolve();
 await Promise.all([active,next]);
 assert.deepEqual(f.events,['start','read']);
});

test('read failures propagate and release the coordinator',async()=>{
 const f=controllerFixture();
 const first=f.run(false,async()=>{throw Error('offline')});
 const next=f.run(true,f.record);
 await assert.rejects(first,/offline/);
 await next;
 await f.run(true,f.record);
 assert.deepEqual(f.events,['read','read']);
});

import {requestEmergencyStops} from '../../src/development.ts';

for(const first of ['controller','development']){
 test('emergency stop dispatches both requests before '+first+' settles',async()=>{
  const gate=Promise.withResolvers<void>();
  const calls:string[]=[];
  const request=async(name:string)=>{
   calls.push(name);
   if(name===first)await gate.promise;
  };
  const result=requestEmergencyStops(()=>request('controller'),()=>request('development'));
  await Promise.resolve();
  assert.deepEqual(calls.sort(),['controller','development']);
  gate.resolve();
  assert.deepEqual(await result,{controller:'acknowledged',development:'acknowledged'});
 });
}
test('controller stop still runs when cancellation throws synchronously',async()=>{
 let calls=0;
 const result=await requestEmergencyStops(async()=>{calls++},()=>{throw Error('offline')});
 assert.equal(calls,1);
 assert.deepEqual(result,{controller:'acknowledged',development:'unknown'});
});
test('controller rejection cannot suppress cancellation or trigger automatic retries',async()=>{
 let calls=0;
 const result=await requestEmergencyStops(async()=>{throw Error('offline')},async()=>{calls++});
 assert.equal(calls,1);
 assert.deepEqual(result,{controller:'unknown',development:'acknowledged'});
});
test('missing stop targets are never acknowledged',async()=>{
 assert.deepEqual(await requestEmergencyStops(undefined,undefined),{controller:'unavailable',development:'unavailable'});
 assert.deepEqual(await requestEmergencyStops(undefined,async()=>{}),{controller:'unavailable',development:'acknowledged'});
});

import {controllerStopConfirmed} from '../../src/development.ts';
test('only an emergency-stopped controller with latch set and dispatch denied confirms stop',()=>{
 for(const stop_state of ['EMERGENCY_STOPPED','STARTUP_DENY','RECOVERY_BLOCKED','UNKNOWN',undefined]){
  for(const stop_latched of [true,false]){
   for(const dispatch_allowed of [true,false]){
    assert.equal(controllerStopConfirmed({stop_state,stop_latched,dispatch_allowed}),stop_state==='EMERGENCY_STOPPED'&&stop_latched&&!dispatch_allowed);
   }
  }
 }
});
test('a startup denial cannot acknowledge an emergency request even if local cancellation succeeds',async()=>{
 const result=await requestEmergencyStops(async()=>{
  if(!controllerStopConfirmed({stop_state:'STARTUP_DENY',stop_latched:true,dispatch_allowed:false}))throw Error('Stop state unconfirmed');
 },async()=>{});
 assert.deepEqual(result,{controller:'unknown',development:'acknowledged'});
});
test('pending startup keeps cancellation available even with stale idle status',()=>{
 assert.equal(emergencyStopEnabled(false,'IDLE',true),true);
 assert.equal(emergencyStopEnabled(false,'INTERRUPTED',true),true);
});

import {requireDevelopmentStatusObservation,developmentStatusObservationCurrent} from '../../src/development.ts';

test('development status rejects state-lock failures, invalid states and malformed error fields',()=>{
 for(const view of [null,undefined,{},'READY',{status:'UNKNOWN',error:null},{status:'READY'},{status:'READY',error:42},{status:'FAILED',error:'DEVELOPMENT_STATE_UNAVAILABLE'}]){
  assert.throws(()=>requireDevelopmentStatusObservation(view),/status unavailable/i);
 }
 for(const status of ['IDLE','READY','COPYING','RECOVERING','BASELINE_TEST','PLANNING','IMPLEMENTING','TESTING','DIAGNOSING','REPAIRING','VERIFYING','REVIEWING','BLOCKED','PAUSING','PAUSED','INTERRUPTED','COMPLETED','ROLLED_BACK','FAILED','CANCELLING','CANCELLED']){
  const view={status,error:status==='FAILED'?'MODEL_UNAVAILABLE':null};
  assert.equal(requireDevelopmentStatusObservation(view),view,status);
 }
});

test('development freshness fails closed before first observation and on stale or invalid clocks',()=>{
 assert.equal(developmentStatusObservationCurrent(null,10_000),false);
 assert.equal(developmentStatusObservationCurrent(7_000,10_000),true);
 assert.equal(developmentStatusObservationCurrent(6_999,10_000),false);
 assert.equal(developmentStatusObservationCurrent(10_001,10_000),false);
 for(const invalid of [NaN,Infinity,-Infinity]){
  assert.equal(developmentStatusObservationCurrent(invalid,10_000),false);
  assert.equal(developmentStatusObservationCurrent(10_000,invalid),false);
 }
});

test('unknown development status requires stop availability even without the legacy controller',()=>{
 assert.equal(emergencyStopEnabled(false,'IDLE',false,false),true);
 assert.equal(emergencyStopEnabled(false,'FAILED',false,false),true);
 assert.equal(emergencyStopEnabled(false,'IDLE',false,true),false);
 assert.equal(emergencyStopEnabled(false,'PLANNING',false,true),true);
});

test('unknown error codes cannot resolve to inherited catalogue values',()=>{
 const fallback=developmentErrorMessage({code:'UNKNOWN_ERROR'});
 for(const code of ['constructor','toString','__proto__','hasOwnProperty','valueOf']){
  assert.equal(developmentErrorMessage({code}),fallback,code);
 }
});


test('model request rejects removed primary or fallback after inventory changes',()=>{
 const models=[{name:'local-a',size:1,modified_at:'now'},{name:'local-b',size:1,modified_at:'now'}];
 assert.equal(developmentModelRequest(models,'removed','local-b',true),null);
 assert.equal(developmentModelRequest(models,'local-a','removed',true),null);
 assert.equal(developmentModelRequest(models,'local-a','removed',false),null);
 assert.equal(developmentModelRequest([],'local-a','',false),null);
});
test('model request never carries ambiguous or missing fallback authority',()=>{
 const models=[{name:'local-a',size:1,modified_at:'now'},{name:'local-b',size:1,modified_at:'now'}];
 assert.equal(developmentModelRequest(models,'local-a','local-a',true),null);
 assert.equal(developmentModelRequest(models,'local-a','local-a',false),null);
 assert.equal(developmentModelRequest(models,'local-a','',true),null);
 assert.deepEqual(developmentModelRequest(models,'local-a','',false),{model:'local-a',fallback_models:[],allow_model_escalation:false});
});
test('a current fallback selection is not itself authorization',()=>{
 const models=[{name:'local-a',size:1,modified_at:'now'},{name:'local-b',size:1,modified_at:'now'}];
 assert.deepEqual(developmentModelRequest(models,'local-a','local-b',false),{model:'local-a',fallback_models:['local-b'],allow_model_escalation:false});
 assert.deepEqual(developmentModelRequest(models,'local-a','local-b',true),{model:'local-a',fallback_models:['local-b'],allow_model_escalation:true});
});

import * as center from '../../src/command-center.ts';

test('action-time freshness rejects a snapshot that expired since rendering',()=>{
 const value={generation:1};const observation={value,observedAt:1000};
 assert.equal(center.connectionHealth({controllerAvailable:true,lastSuccessAt:1000,controllerError:false,now:3999}).current,true);
 assert.equal(center.controllerActionCurrent(observation,value,1000,4000),true);
 assert.equal(center.controllerActionCurrent(observation,value,1000,4001),false);
});

test('actions reject invalidated, superseded or missing snapshots',()=>{
 const value={generation:1};const observation={value,observedAt:1000};
 assert.equal(center.controllerActionCurrent(null,value,1000,1001),false);
 assert.equal(center.controllerActionCurrent(observation,{generation:1},1000,1001),false);
 assert.equal(center.controllerActionCurrent(observation,value,999,1001),false);
 assert.equal(center.controllerActionCurrent(observation,value,null,1001),false);
 assert.equal(center.controllerActionCurrent(observation,null,1000,1001),false);
});

test('actions fail closed when clock is invalid or rolls backward',()=>{
 const value={generation:1};const observation={value,observedAt:1000};
 for(const now of [999,NaN,Infinity,-Infinity])assert.equal(center.controllerActionCurrent(observation,value,1000,now),false);
});

for(const blocked of ['controller','development','both']){
 test('stop deadline preserves independent results when '+blocked+' hangs',async t=>{
  t.mock.timers.enable({apis:['setTimeout']});
  const gate=Promise.withResolvers<void>();
  const send=(name:string)=>()=>blocked===name||blocked==='both'?gate.promise:Promise.resolve();
  const result=requestEmergencyStops(send('controller'),send('development'));
  await Promise.resolve();await Promise.resolve();
  t.mock.timers.tick(5000);
  const expected={controller:blocked==='development'?'acknowledged':'unknown',development:blocked==='controller'?'acknowledged':'unknown'};
  const missed=Symbol();
  const outcome=await Promise.race([result,new Promise(resolve=>setImmediate(()=>resolve(missed)))]);
  assert.deepEqual(outcome,expected);
  gate.reject(Error('late failure'));
  assert.deepEqual(await result,expected);
 });
}
