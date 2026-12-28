import assert from 'node:assert/strict';
import test from 'node:test';
import {requireDevelopmentArtifactResponse as check,requireDevelopmentRollbackResponse as rollback,requireDevelopmentRunControlResponse as control} from '../../src/development-artifact-response.ts';

const before={status:'COMPLETED',run_id:'run-a',workspace_path:'C:\\runs\\a',baseline_checkpoint:'a'.repeat(40),
 candidate_checkpoint:'b'.repeat(40),diff:'verified diff',evidence:{diff_sha256:'c'.repeat(64)},
 approved:false,approval_sha256:null,export_path:null};
const approved={...before,approved:true,approval_sha256:'d'.repeat(64)};
const destination='C:\\new-project';
const exported={...approved,export_path:destination};

test('matching approval, repeated approval and requested export are accepted',()=>{
 assert.equal(check(before,approved),approved);
 assert.equal(check(approved,approved),approved);
 assert.equal(check(approved,exported,destination),exported);
 assert.equal(check(exported,exported),exported);
});
test('well-formed acknowledgement cannot substitute another candidate or run',()=>{
 for(const changed of [{status:'FAILED'},{run_id:'run-b'},{workspace_path:'C:\\runs\\b'},
  {baseline_checkpoint:'e'.repeat(40)},{candidate_checkpoint:'e'.repeat(40)},{diff:'different diff'},
  {evidence:{diff_sha256:'e'.repeat(64)}},{evidence:null}]){
  assert.throws(()=>check(before,{...approved,...changed}));
  assert.throws(()=>check(approved,{...exported,...changed},destination));
 }
});
test('approval must acknowledge approval only, not invent or change an export',()=>{
 assert.throws(()=>check(before,before));
 assert.throws(()=>check(before,exported));
 assert.throws(()=>check(exported,approved));
 assert.throws(()=>check(approved,{...approved,approval_sha256:'e'.repeat(64)}));
});
test('export requires existing matching approval and the exact requested destination',()=>{
 for(const response of [approved,{...exported,export_path:'C:\\other'},{...exported,approval_sha256:'e'.repeat(64)}])
  assert.throws(()=>check(approved,response,destination));
 assert.throws(()=>check(before,exported,destination));
 assert.throws(()=>check(approved,{...approved,export_path:''},''));
});

const rollbackBefore={...exported,rollback_available:true,evidence:{...exported.evidence,rollback_verified:false}};
const rolledBack={...rollbackBefore,status:'ROLLED_BACK',rollback_available:false,evidence:{...rollbackBefore.evidence,rollback_verified:true}};
test('verified rollback preserves historical approval and export identity',()=>{
 assert.equal(rollback(rollbackBefore,rolledBack),rolledBack);
});
test('rollback rejects wrong run, workspace, checkpoints, diff and unverified restoration',()=>{
 for(const changed of [{status:'COMPLETED'},{rollback_available:true},{run_id:'run-b'},
  {workspace_path:'C:\\other'},{baseline_checkpoint:'e'.repeat(40)},{candidate_checkpoint:'e'.repeat(40)},
  {diff:'different diff'},{evidence:null},{evidence:{...rolledBack.evidence,rollback_verified:false}},
  {evidence:{...rolledBack.evidence,diff_sha256:'e'.repeat(64)}}])
  assert.throws(()=>rollback(rollbackBefore,{...rolledBack,...changed}));
});
test('rollback cannot change historical approval or exported destination',()=>{
 for(const changed of [{approved:false},{approval_sha256:'e'.repeat(64)},{export_path:'C:\\other'}])
  assert.throws(()=>rollback(rollbackBefore,{...rolledBack,...changed}));
 assert.throws(()=>rollback({...rollbackBefore,rollback_available:false},rolledBack));
});

const running={run_id:'run-a',status:'TESTING',phase:'Testing candidate',error:null};
const pausing={...running,status:'PAUSING',phase:'Pause requested; finishing the current bounded operation'};
const paused={...running,status:'PAUSED',phase:'Paused at verified boundary'};
const resuming={...paused,phase:'Resume requested; workspace evidence is being revalidated'};
test('pause and resume acknowledge the requested run without asserting completion',()=>{
 assert.equal(control(running,pausing,'pause'),pausing);
 assert.equal(control(paused,resuming,'resume'),resuming);
});
test('control acknowledgements reject wrong run or missing run identity',()=>{
 for(const run_id of ['run-b',null,'']){
  assert.throws(()=>control(running,{...pausing,run_id},'pause'));
  assert.throws(()=>control(paused,{...resuming,run_id},'resume'));
  if(!run_id)assert.throws(()=>control({...running,run_id},{...pausing,run_id},'pause'));
  if(!run_id)assert.throws(()=>control({...paused,run_id},{...resuming,run_id},'resume'));
 }
});
test('control acknowledgements reject wrong phase, terminal state or controller errors',()=>{
 for(const changed of [{status:'COMPLETED'},{status:'CANCELLING'},{phase:'Old observation'},{error:'CONTROLLER_LOST'},{error:'EMERGENCY_STOP_LATCHED'}]){
  assert.throws(()=>control(running,{...pausing,...changed},'pause'));
  assert.throws(()=>control(paused,{...resuming,...changed},'resume'));
 }
 assert.throws(()=>control(paused,paused,'resume'));
 assert.throws(()=>control(running,paused,'pause'));
});
