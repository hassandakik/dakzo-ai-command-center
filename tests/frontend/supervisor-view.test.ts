import assert from 'node:assert/strict';
import test from 'node:test';
import {requireSupervisorView} from '../../src/supervisor-view.ts';

const normal={stop_state:'STARTUP_DENY',stop_latched:true,dispatch_allowed:false,stop_generation:0,active_leases:0,unresolved_operations:0,controller_pid:42,incident:null};
test('complete supervisor observations retain their native fields',()=>{
 assert.equal(requireSupervisorView(normal),normal);
 const stopped={...normal,stop_state:'EMERGENCY_STOPPED',stop_generation:1,incident:'incident-1'};
 assert.equal(requireSupervisorView(stopped),stopped);
});
test('incomplete or malformed supervisor observations fail before publication',()=>{
 for(const value of [null,[],{}, {stop_state:'STARTUP_DENY',stop_latched:true,dispatch_allowed:false},...Object.keys(normal).map(key=>Object.fromEntries(Object.entries(normal).filter(([k])=>k!==key)))]){
  assert.throws(()=>requireSupervisorView(value),/Supervisor response malformed/);
 }
});
test('invalid supervisor render values and counters cannot become current observations',()=>{
 for(const overrides of [{stop_state:{}},{stop_state:'UNKNOWN'},{stop_latched:'true'},{dispatch_allowed:0},{stop_generation:{}},{active_leases:-1},{active_leases:1.5},{unresolved_operations:Infinity},{stop_generation:Number.MAX_SAFE_INTEGER+1},{controller_pid:0},{controller_pid:0x100000000},{incident:{}}]){
  assert.throws(()=>requireSupervisorView({...normal,...overrides}),/Supervisor response malformed/);
 }
});
