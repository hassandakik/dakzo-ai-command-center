import assert from 'node:assert/strict';
import test from 'node:test';
import {requireControllerStartup} from '../../src/startup-view.ts';
const ready={available:true,code:null,message:'Controller startup completed.'};
const blocked={available:false,code:'recovery_validation_failed',message:'Controller recovery validation failed; execution remains locked.',stop_state:'RECOVERY_BLOCKED'};
test('native ready and recovery-blocked startup projections retain their fields',()=>{
 assert.equal(requireControllerStartup(ready),ready);
 for(const code of ['data_directory_unavailable','data_path_rejected','environment_rejected','process_launch_failed','pipe_setup_failed','handshake_failed','handshake_timeout','controller_busy','database_open_failed','database_initialization_failed','recovery_validation_failed','startup_configuration_rejected','review_initialization_failed','dashboard_initialization_failed','model_initialization_failed']){
  const view={...blocked,code};assert.equal(requireControllerStartup(view),view);
 }
});
test('incomplete or unsafe startup projections cannot reach the render state',()=>{
 for(const view of [null,[],{},...Object.keys(ready).map(key=>Object.fromEntries(Object.entries(ready).filter(([k])=>k!==key))),{...blocked,code:{}},{...blocked,message:{}},{...ready,message:' '},{...blocked,available:'false'},{...blocked,stop_state:undefined}]){
  assert.throws(()=>requireControllerStartup(view),/Controller startup response malformed/);
 }
});
test('contradictory or unknown startup states fail closed',()=>{
 for(const view of [{...ready,stop_state:'RECOVERY_BLOCKED'},{...ready,code:'controller_busy'},{...blocked,code:null},{...blocked,code:'unknown'},{...blocked,stop_state:'STARTUP_DENY'}]){
  assert.throws(()=>requireControllerStartup(view),/Controller startup response malformed/);
 }
});
