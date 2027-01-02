import assert from 'node:assert/strict';
import {test} from 'node:test';
import {approveBenchmarkChoice,benchmarkChoice,benchmarkMeasurementState,type BenchmarkChoiceState} from '../../src/app/benchmark-choice.ts';
const fixture=():BenchmarkChoiceState=>({running:null,error:null,tasks:12,doing:2,models:[{name:'old',fresh:true,measured_ms:11,size:100,error:null,code:70,general:65,result:{mark:'100 old-date',version:2,ran:false,rate:10}},{name:'new',fresh:true,measured_ms:12,size:200,error:null,code:90,general:85,result:{mark:'200 new-date',version:2,ran:false,rate:25}}],roles:[{role:'code',now:'old',why:'approved',measured:true,better:{model:'new',points:90,now:70,rate:25,rate_now:10}}]});
const noWrite=async()=>{assert.fail('unexpected model replacement')};
test('the exact measured recommendation can be confirmed and applied once',async()=>{
 let writes=0;const before=fixture();
 assert.equal(await approveBenchmarkChoice(before,'code','new',async()=>true,async()=>fixture(),()=>true,async()=>{writes++}),'applied');assert.equal(writes,1);
});
test('cancelling consent never refreshes or writes',async()=>{
 assert.equal(await approveBenchmarkChoice(fixture(),'code','new',async()=>false,async()=>{assert.fail('cancelled refresh')},()=>true,noWrite),'cancelled');
});
test('changed role, measurement, recommendation score, or task count invalidates consent',async()=>{
 for(const mutate of [(s:BenchmarkChoiceState)=>{s.roles[0].why='default'},(s:BenchmarkChoiceState)=>{s.models[1].measured_ms=13},(s:BenchmarkChoiceState)=>{s.roles[0].better!.points=91},(s:BenchmarkChoiceState)=>{s.tasks++},(s:BenchmarkChoiceState)=>{s.roles[0].now='other'}]){
  const next=fixture();mutate(next);
  assert.equal(await approveBenchmarkChoice(fixture(),'code','new',async()=>true,async()=>next,()=>true,noWrite),'stale');
 }
});
test('running, failed or ambiguous measurements do not authorize a choice',()=>{
 for(const mutate of [(s:BenchmarkChoiceState)=>{s.running={}},(s:BenchmarkChoiceState)=>{s.error='offline'},(s:BenchmarkChoiceState)=>{s.models[1].fresh=false},(s:BenchmarkChoiceState)=>{s.models[1].error='failed'},(s:BenchmarkChoiceState)=>{s.models[1].measured_ms=null},(s:BenchmarkChoiceState)=>{s.models=[...s.models,s.models[1]]},(s:BenchmarkChoiceState)=>{s.roles[0].better=null}]){
  const s=fixture();mutate(s);assert.equal(benchmarkChoice(s,'code','new'),null);
 }
});
test('a closed or blocked view cannot apply after confirmation or refresh',async()=>{
 let allowed=true;
 assert.equal(await approveBenchmarkChoice(fixture(),'code','new',async()=>{allowed=false;return true},async()=>{assert.fail('closed refresh')},()=>allowed,noWrite),'stale');
 allowed=true;assert.equal(await approveBenchmarkChoice(fixture(),'code','new',async()=>true,async()=>{allowed=false;return fixture()},()=>allowed,noWrite),'stale');
});
test('invalid numeric evidence never authorizes a recommendation',async()=>{
 for(const mutate of [(s:BenchmarkChoiceState)=>{s.models[1].measured_ms=-1},(s:BenchmarkChoiceState)=>{s.models[1].size=0},(s:BenchmarkChoiceState)=>{s.roles[0].better!.points=101},(s:BenchmarkChoiceState)=>{s.roles[0].better!.now=-1},(s:BenchmarkChoiceState)=>{s.roles[0].better!.rate=-1},(s:BenchmarkChoiceState)=>{s.tasks=0},(s:BenchmarkChoiceState)=>{s.doing=-1}]){
  const s=fixture();mutate(s);
  assert.equal(await approveBenchmarkChoice(s,'code','new',async()=>assert.fail('unexpected confirmation'),async()=>s,()=>true,noWrite),'stale');
 }
});
test('a recommendation must be clearly better or equally good and at least 50 percent faster',()=>{
 for(const [points,now,rate,rate_now,expected] of [[79,80,100,10,false],[79,70,14,10,false],[80,70,0,10,true],[70,70,15,10,true],[70,70,14,10,false],[70,70,15,0,false]] as const){
  const s=fixture();s.roles[0].better={model:'new',points,now,rate,rate_now};
  s.models[0].code=now;s.models[1].code=points;
  s.models[0].result={...(s.models[0].result as object),rate:rate_now};s.models[1].result={...(s.models[1].result as object),rate};
  assert.equal(benchmarkChoice(s,'code','new')!==null,expected);
 }
});
test('a failed remeasurement must not be displayed as a new success',()=>{
 const measured={fresh:true,result:{},measured_ms:12,error:null};
 assert.equal(benchmarkMeasurementState(measured),'measured');
 assert.equal(benchmarkMeasurementState({...measured,error:'DB_ERROR'}),'previous');
 assert.equal(benchmarkMeasurementState({...measured,fresh:false,error:'DB_ERROR'}),'failed');
 assert.equal(benchmarkMeasurementState({...measured,result:null,error:'DB_ERROR'}),'failed');
 assert.equal(benchmarkMeasurementState({...measured,measured_ms:null,error:'DB_ERROR'}),'failed');
 assert.equal(benchmarkMeasurementState({...measured,fresh:false}),'stale');
 assert.equal(benchmarkMeasurementState({...measured,result:null}),'missing');
 assert.equal(benchmarkMeasurementState({...measured,measured_ms:-1}),'stale');
});

test('approval binds both benchmark model identities and execution coverage even if score, size and timestamp are unchanged',async()=>{
 for(const index of [0,1])for(const change of [{mark:'changed identity'},{version:3},{ran:true}]){
  const next=fixture();const model=next.models[index];model.result={...(model.result as object),...change};
  assert.equal(await approveBenchmarkChoice(fixture(),'code','new',async()=>true,async()=>next,()=>true,noWrite),'stale');
 }
});
test('missing or invalid benchmark identity evidence cannot authorize a replacement',()=>{
 for(const evidence of [null,{mark:'',version:2,ran:false},{mark:'200 new-date',version:0,ran:false},{mark:'200 new-date',version:2,ran:null},{mark:'200 new-date',version:3,ran:false}]){
  const s=fixture();s.models[1].result=evidence;
  assert.equal(benchmarkChoice(s,'code','new'),null);
 }
});

test('recommendation scores and rates must match both actual measured rows',()=>{
 for(const mutate of [(s:BenchmarkChoiceState)=>{s.models[0].code=95},(s:BenchmarkChoiceState)=>{s.models[1].code=60},(s:BenchmarkChoiceState)=>{s.models[1].code=null},(s:BenchmarkChoiceState)=>{s.models[0].result={...(s.models[0].result as object),rate:100}},(s:BenchmarkChoiceState)=>{s.models[1].result={...(s.models[1].result as object),rate:-1}}]){
  const s=fixture();mutate(s);assert.equal(benchmarkChoice(s,'code','new'),null);
 }
});
test('general role uses general score, and unavailable speed matches only the native zero fallback',()=>{
 const s=fixture();s.roles[0].role='general';s.roles[0].better={model:'new',points:85,now:65,rate:0,rate_now:10};
 s.models[1].result={...(s.models[1].result as object),rate:null};
 assert.notEqual(benchmarkChoice(s,'general','new'),null);
 s.roles[0].better!.points=90;assert.equal(benchmarkChoice(s,'general','new'),null);
});

test('changed detailed benchmark evidence invalidates consent even with identical aggregates and identity',async()=>{
 for(const index of [0,1])for(const change of [{context:8192},{tools:true},{skills:{code:90,reasoning:80}},{tasks:[{skill:'code',right:false,answer:'changed',error:null}]},{right:10},{total:14}]){
  const before=fixture(),next=fixture();
  const detail={context:4096,tools:false,skills:{code:80,reasoning:90},tasks:[{skill:'code',right:true,answer:'original',error:null}],right:9,total:12};
  before.models[index].result={...(before.models[index].result as object),...detail};
  next.models[index].result={...(next.models[index].result as object),...detail,...change};
  assert.equal(await approveBenchmarkChoice(before,'code','new',async()=>true,async()=>next,()=>true,noWrite),'stale');
 }
});
test('missing speed evidence and an actual zero speed are distinct even when the recommendation fallback is identical',async()=>{
 const before=fixture(),next=fixture();
 for(const s of [before,next])s.roles[0].better!.rate=0;
 before.models[1].result={...(before.models[1].result as object),rate:null};
 next.models[1].result={...(next.models[1].result as object),rate:0};
 assert.equal(await approveBenchmarkChoice(before,'code','new',async()=>true,async()=>next,()=>true,noWrite),'stale');
});
test('equivalent JSON evidence with reordered object keys still permits the same choice',async()=>{
 const before=fixture(),next=fixture();
 before.models[1].result={...(before.models[1].result as object),skills:{code:80,tools:90},tasks:[{skill:'code',right:true}]};
 next.models[1].result={tasks:[{right:true,skill:'code'}],skills:{tools:90,code:80},rate:25,ran:false,version:2,mark:'200 new-date'};
 let writes=0;
 assert.equal(await approveBenchmarkChoice(before,'code','new',async()=>true,async()=>next,()=>true,async()=>{writes++}),'applied');
 assert.equal(writes,1);
});
