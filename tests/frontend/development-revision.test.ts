import assert from 'node:assert/strict';
import test from 'node:test';
import {controllerActionCurrent,controllerMutationAllowed,type ControllerObservation} from '../../src/command-center.ts';
import {beginStatusMutation,currentStatusMutation,runStatusPoll} from '../../src/status-poll.ts';
const state=()=>({pending:{current:false},stopPending:{current:false},refreshing:{current:false},revision:{current:0}});
function deferred<T>(){let resolve!:(value:T)=>void,reject!:(error:Error)=>void;const promise=new Promise<T>((a,b)=>{resolve=a;reject=b});return {promise,resolve,reject}}

test('mutation reservation is synchronous, exclusive and cannot start during stop',()=>{
 const s=state();
 const rev=beginStatusMutation(s);assert.equal(rev,1);assert.equal(s.pending.current,true);
 assert.equal(beginStatusMutation(s),null);assert.equal(s.revision.current,1);
 s.pending.current=false;s.stopPending.current=true;
 assert.equal(beginStatusMutation(s),null);assert.equal(s.revision.current,1);
 s.stopPending.current=false;assert.equal(beginStatusMutation(s),2);
});
test('stop invalidates pending success and failure handlers even after stop settles',()=>{
 const s=state(),rev=beginStatusMutation(s)!;
 assert.equal(currentStatusMutation(s,rev),true);
 s.stopPending.current=true;++s.revision.current;
 assert.equal(currentStatusMutation(s,rev),false);
 s.stopPending.current=false;
 assert.equal(currentStatusMutation(s,rev),false);
 s.pending.current=false;const next=beginStatusMutation(s)!;
 assert.equal(currentStatusMutation(s,next),true);assert.equal(currentStatusMutation(s,rev),false);
});
for(const rejected of [false,true]){
 test('pre-action poll '+(rejected?'failure':'success')+' cannot overwrite newer acknowledgement',async()=>{
  const s=state(),d=deferred<string>(),applied:string[]=[];
  const poll=runStatusPoll(s,()=>d.promise,v=>applied.push(v),()=>applied.push('unavailable'));
  const rev=beginStatusMutation(s)!;
  assert.equal(currentStatusMutation(s,rev),true);applied.push('acknowledged');s.pending.current=false;
  if(rejected)d.reject(Error('synthetic'));else d.resolve('stale');await poll;
  assert.deepEqual(applied,['acknowledged']);assert.equal(s.refreshing.current,false);
  await runStatusPoll(s,async()=> 'fresh',v=>applied.push(v),()=>assert.fail());assert.deepEqual(applied,['acknowledged','fresh']);
 });
}
test('timer polls are suppressed during mutation and coalesced when a read is in flight',async()=>{
 const s=state();let loads=0;beginStatusMutation(s);
 await runStatusPoll(s,async()=>{loads++;return 1},()=>assert.fail(),()=>assert.fail());assert.equal(loads,0);
 s.pending.current=false;const d=deferred<number>();
 const poll=runStatusPoll(s,()=>{loads++;return d.promise},()=>{},()=>assert.fail());
 await runStatusPoll(s,async()=>{loads++;return 1},()=>assert.fail(),()=>assert.fail());assert.equal(loads,1);
 d.resolve(1);await poll;assert.equal(s.refreshing.current,false);
});
test('separate development revision does not invalidate legacy reads',async()=>{
 const legacy=state(),development=state();development.stopPending=legacy.stopPending;
 const d=deferred<string>(),applied:string[]=[];
 const poll=runStatusPoll(legacy,()=>d.promise,v=>applied.push(v),()=>assert.fail());
 beginStatusMutation(development);d.resolve('legacy status');await poll;
 assert.deepEqual(applied,['legacy status']);assert.equal(legacy.revision.current,0);
});
test('stop invalidates an in-flight development poll even after stop settles',async()=>{
 const s=state(),d=deferred<string>(),applied:string[]=[];
 const poll=runStatusPoll(s,()=>d.promise,v=>applied.push(v),()=>applied.push('unavailable'));
 s.stopPending.current=true;++s.revision.current;s.stopPending.current=false;
 d.resolve('pre-stop');await poll;assert.deepEqual(applied,[]);
 await runStatusPoll(s,async()=> 'post-stop',v=>applied.push(v),()=>assert.fail());assert.deepEqual(applied,['post-stop']);
});

test('status freshness is anchored to dispatch rather than delayed receipt',async()=>{
 const s=state(),d=deferred<string>();let now=1000;const observations:unknown[]=[];
 const poll=runStatusPoll(s,()=>d.promise,(value,observedAt)=>observations.push([value,observedAt]),()=>observations.push('unavailable'),()=>now);
 now=3999;d.resolve('status');await poll;
 assert.deepEqual(observations,[['status',1000]]);
});
for(const [label,end] of [['overdue',4001],['backwards clock',999],['invalid clock',NaN]] as const){
 test(label+' status reply cannot restore availability',async()=>{
  const s=state(),d=deferred<string>();let now=1000;const observations:string[]=[];
  const poll=runStatusPoll(s,()=>d.promise,value=>observations.push(value),()=>observations.push('unavailable'),()=>now);
  now=end;d.resolve('status');await poll;
  assert.deepEqual(observations,['unavailable']);assert.equal(s.refreshing.current,false);
  now=5000;await runStatusPoll(s,async()=> 'fresh',value=>observations.push(value),()=>assert.fail(),()=>now);
  assert.deepEqual(observations,['unavailable','fresh']);
 });
}
test('an overdue reply from an invalidated revision does not clear newer state',async()=>{
 const s=state(),d=deferred<string>();let now=1000;const observations:string[]=[];
 const poll=runStatusPoll(s,()=>d.promise,value=>observations.push(value),()=>observations.push('unavailable'),()=>now);
 ++s.revision.current;now=9000;d.resolve('stale');await poll;assert.deepEqual(observations,[]);
});

test('a newer development poll at the same timestamp cannot authorize a stale rendered run',async()=>{
 const s=state();const old={status:'FAILED',run_id:'old'};const replacement={status:'INTERRUPTED',run_id:'new'};
 let observation:ControllerObservation<typeof old>|null=null;
 await runStatusPoll(s,async()=>old,(value,observedAt)=>{observation={value,observedAt}},()=>assert.fail(),()=>1000);
 assert.equal(controllerActionCurrent(observation,old,1000,1001),true);
 await runStatusPoll(s,async()=>replacement,(value,observedAt)=>{observation={value,observedAt}},()=>assert.fail(),()=>1000);
 assert.equal(controllerActionCurrent(observation,old,1000,1001),false);
 assert.equal(controllerActionCurrent(observation,replacement,1000,1001),true);
 observation=null;
 assert.equal(controllerActionCurrent(observation,replacement,1000,1001),false);
});

const ready={stop_state:'STARTUP_DENY',stop_latched:true,dispatch_allowed:false};
const dev={error:null};
test('fresh emergency and inconsistent supervisor views cannot authorize ordinary actions',()=>{
 for(const state of [{...ready,stop_state:'EMERGENCY_STOPPED'},{...ready,stop_latched:false},{...ready,dispatch_allowed:true},{...ready,stop_latched:1},{...ready,dispatch_allowed:0},{...ready,stop_state:'UNKNOWN'},null,{},undefined]){
  assert.equal(controllerActionCurrent({value:state,observedAt:1000},state,1000,1001),state!==null);
  assert.equal(controllerMutationAllowed(state,dev),false);
 }
 assert.equal(controllerMutationAllowed(ready,dev),true);
});
test('a current blocked development view cannot restore admission after controller loss or journal uncertainty',()=>{
 for(const error of ['CONTROLLER_LOST','RECOVERY_BLOCKED','EMERGENCY_STOP_LATCHED','DEVELOPMENT_STATE_UNAVAILABLE',undefined,42,false])assert.equal(controllerMutationAllowed(ready,{error}),false);
 for(const view of [null,undefined,{}])assert.equal(controllerMutationAllowed(ready,view),false);
 assert.equal(controllerMutationAllowed(ready,{error:'MODEL_RECOVERY_EXHAUSTED'}),true);
});
test('observed stop invalidates older actions and polls without disabling a later read',async()=>{
 const state=()=>({pending:{current:false},stopPending:{current:false},refreshing:{current:false},revision:{current:0}});
 const dashboard=state(),development=state();
 const rev=beginStatusMutation(development)!;
 let deliver!:(v:typeof ready)=>void;
 const pending=new Promise<typeof ready>(r=>deliver=r),seen:string[]=[];
 const poll=runStatusPoll(dashboard,()=>pending,()=>seen.push('stale'),()=>assert.fail());
 ++dashboard.revision.current;++development.revision.current;
 deliver(ready);await poll;
 assert.deepEqual(seen,[]);assert.equal(currentStatusMutation(development,rev),false);
 await runStatusPoll(dashboard,async()=>({...ready,stop_state:'EMERGENCY_STOPPED'}),v=>assert.equal(controllerMutationAllowed(v,dev),false),()=>assert.fail());
});

test('container recovery denial is not a usable preview observation',()=>{
 for(const error of ['CONTAINER_RECOVERY_PENDING','CONTAINER_RECOVERY_FAILED']){
  assert.equal(controllerMutationAllowed(ready,{status:'BLOCKED',error}),false,error);
  assert.equal(controllerMutationAllowed(ready,{error}),false,error);
 }
});
test('a blocked native status stays blocked even when the reason is missing or new',()=>{
 for(const error of [null,'NEW_RECOVERY_FAILURE','MODEL_RECOVERY_EXHAUSTED']){
  assert.equal(controllerMutationAllowed(ready,{status:'BLOCKED',error}),false);
 }
 assert.equal(controllerMutationAllowed(ready,{status:'FAILED',error:'MODEL_RECOVERY_EXHAUSTED'}),true);
 assert.equal(controllerMutationAllowed(ready,{status:'READY',error:null}),true);
});
