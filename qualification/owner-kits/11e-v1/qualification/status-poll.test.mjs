import assert from 'node:assert/strict';
import {runStatusPoll} from './status-poll.js';
const fresh=()=>({pending:{current:false},stopPending:{current:false},refreshing:{current:false},revision:{current:0}});
function fixture(){const state=fresh(),observations=[];let calls=0,resolve,reject;const load=()=>{calls++;return new Promise((a,b)=>{resolve=a;reject=b})};const poll=()=>runStatusPoll(state,load,v=>observations.push(v),()=>observations.push('unavailable'));return {state,observations,poll,calls:()=>calls,resolve:v=>resolve(v),reject:()=>reject(new Error('unavailable'))};}
const cases={
 'one-request-no-overlap':async()=>{const f=fixture();const p=f.poll();await f.poll();assert.equal(f.calls(),1);f.resolve('fresh');await p;assert.deepEqual(f.observations,['fresh']);assert.equal(f.state.refreshing.current,false);},
 'busy-or-stopping-skips':async()=>{const f=fixture();f.state.pending.current=true;await f.poll();f.state.pending.current=false;f.state.stopPending.current=true;await f.poll();assert.equal(f.calls(),0);},
 'stop-invalidates-delayed-success':async()=>{const f=fixture();const p=f.poll();f.state.revision.current++;f.state.stopPending.current=true;f.state.stopPending.current=false;f.resolve('old-permission');await p;assert.deepEqual(f.observations,[]);assert.equal(f.state.refreshing.current,false);},
 'start-invalidates-delayed-error':async()=>{const f=fixture();const p=f.poll();f.state.revision.current++;f.state.pending.current=true;f.reject();await p;assert.deepEqual(f.observations,[]);},
 'current-error-clears-and-next-read-recovers':async()=>{const f=fixture();const p=f.poll();f.reject();await p;assert.deepEqual(f.observations,['unavailable']);const q=f.poll();f.resolve('fresh');await q;assert.deepEqual(f.observations,['unavailable','fresh']);assert.equal(f.calls(),2);},
 'pending-at-arrival-rejects-response':async()=>{const f=fixture();const p=f.poll();f.state.pending.current=true;f.resolve('old');await p;assert.deepEqual(f.observations,[]);assert.equal(f.state.refreshing.current,false);},
};
for(const [name,test] of Object.entries(cases)){await test();console.log(`phase11d_ui_case=${name},pass=1`)}
console.log('phase11d_ui_poll_tests=6/6');
