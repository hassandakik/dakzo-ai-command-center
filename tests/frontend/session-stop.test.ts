import assert from 'node:assert/strict';
import test from 'node:test';
import {createSessionStop} from '../../src/session-stop.ts';
import {beginStatusMutation,currentStatusMutation} from '../../src/status-poll.ts';

test('both interfaces observe a request synchronously before acknowledgement',()=>{
 for(const origin of ['shell','engine']){
  const stop=createSessionStop();const seen:string[]=[];
  stop.subscribe(()=>seen.push('shell:'+stop.getSnapshot()));
  stop.subscribe(()=>seen.push('engine:'+stop.getSnapshot()));
  const request={shell:stop.request,engine:stop.request};
  request[origin as keyof typeof request]();
  assert.equal(stop.getSnapshot(),'pending');
  assert.deepEqual(seen,['shell:pending','engine:pending']);
 }
});
test('unconfirmed stop survives route remount and retries without implying confirmation',()=>{
 const stop=createSessionStop();let original=0,remounted=0;
 const unmount=stop.subscribe(()=>original++);
 stop.request();unmount();
 stop.subscribe(()=>remounted++);
 assert.equal(stop.getSnapshot(),'pending');
 stop.request();assert.equal(stop.getSnapshot(),'pending');
 assert.equal(original,1);assert.equal(remounted,0);
 stop.confirm();assert.equal(stop.getSnapshot(),'confirmed');assert.equal(remounted,1);
 stop.request();assert.equal(stop.getSnapshot(),'confirmed');assert.equal(remounted,1);
});
test('a pending preparation cannot publish across a stop revision',async()=>{
 const stop=createSessionStop();let revision=0,prepared=false;
 stop.subscribe(()=>revision++);
 const started=revision;
 const result=Promise.resolve().then(()=>{if(started===revision&&stop.getSnapshot()===null)prepared=true});
 stop.request();await result;
 assert.equal(prepared,false);
});
test('confirmation observed first cannot be downgraded by later requests',()=>{
 const stop=createSessionStop();stop.confirm();stop.request();stop.confirm();
 assert.equal(stop.getSnapshot(),'confirmed');
});

for(const stopAfterUnmount of [false,true]){
 test('retired engine demo cannot prepare after unmount'+(stopAfterUnmount?' and Shell stop':''),async()=>{
  const stop=createSessionStop(),s={pending:{current:false},stopPending:{current:false},revision:{current:0}};
  let mounted=true,preparations=0,deliver!:(v:string)=>void;
  const demo=new Promise<string>(resolve=>{deliver=resolve});
  const rev=beginStatusMutation(s)!;
  const task=demo.then(()=>{if(currentStatusMutation(s,rev,{mounted,stopLatched:stop.getSnapshot()!==null}))preparations++});
  mounted=false;if(stopAfterUnmount)stop.request();deliver('demo');await task;
  assert.equal(preparations,0);
 });
}
test('session latch denies ordinary continuations without a subscriber but permits current cancellation',()=>{
 const stop=createSessionStop(),s={pending:{current:false},stopPending:{current:false},revision:{current:0}};
 const rev=beginStatusMutation(s)!;
 const current=(mounted:boolean,allowStop=false)=>currentStatusMutation(s,rev,{mounted,stopLatched:stop.getSnapshot()!==null,allowStop});
 assert.equal(current(true),true);stop.request();assert.equal(current(true),false);
 assert.equal(current(true,true),true);assert.equal(current(false,true),false);
 ++s.revision.current;assert.equal(current(true,true),false);
});
