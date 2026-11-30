// Read only a retained disposable release-preview database, never the old app DB.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {createHash} from 'node:crypto';
import {DatabaseSync} from 'node:sqlite';
const [dbFile,out,run,step,prior]=process.argv.slice(2);
assert.match(run,/^[0-9a-f]{32}$/);assert(['first','reopen'].includes(step));
assert.equal(path.basename(dbFile),'synthetic-preview.sqlite');assert.equal(path.basename(path.dirname(dbFile)),`gui-${step}`);
assert.equal(path.basename(out),`gui-${step}-readback.json`);assert(fs.statSync(dbFile).isFile());
const digest=p=>createHash('sha256').update(fs.readFileSync(p)).digest('hex');const before=digest(dbFile);
const db=new DatabaseSync(dbFile,{readOnly:true});
let result;
try {
 const one=sql=>Object.values(db.prepare(sql).get())[0];
 assert.equal(one('PRAGMA integrity_check'),'ok');assert.equal(db.prepare('PRAGMA foreign_key_check').all().length,0);
 const supervisor=db.prepare('SELECT stop_latched,stop_generation,automation_state FROM supervisor_state WHERE singleton=1').get();
 assert.equal(supervisor.stop_latched,1);assert.equal(supervisor.stop_generation,1);assert.equal(supervisor.automation_state,'UNCERTAIN');
 const tasks=db.prepare('SELECT project_id,id,state,state_version,blocker_code FROM tasks ORDER BY id').all();assert.equal(tasks.length,1);const task=tasks[0];assert.equal(task.project_id,'synthetic-preview');assert.equal(task.state,'BLOCKED');assert.equal(task.state_version,2);assert.equal(task.blocker_code,'IMPLEMENTATION_AND_CONTAINMENT_GATES_OPEN');
 const submissions=db.prepare('SELECT project_id,actor,task_id FROM task_submissions').all();assert.equal(submissions.length,1);assert.equal(submissions[0].project_id,'synthetic-preview');assert.equal(submissions[0].actor,'preview-ui');assert.equal(submissions[0].task_id,task.id);
 for(const table of ['operations','leases','task_attempts','grants','approvals','workspaces','resource_locks','artifacts'])assert.equal(one(`SELECT count(*) FROM ${table}`),0);
 const events=db.prepare('SELECT event_type,event_hash,payload_hash,prev_hash FROM events ORDER BY sequence').all();assert.equal(events.length,1);assert.equal(events[0].event_type,'EMERGENCY_STOP');
 if(step==='reopen'){const first=JSON.parse(fs.readFileSync(prior,'utf8'));assert.equal(first.run_id,run);assert.equal(first.step,'first');assert.deepEqual(JSON.parse(JSON.stringify(tasks)),first.tasks);assert.deepEqual(JSON.parse(JSON.stringify(events)),first.events);assert.deepEqual(JSON.parse(JSON.stringify(supervisor)),first.supervisor);}
 result={schema:1,run_id:run,step,database_sha256:before,integrity:'ok',foreign_key_violations:0,supervisor,tasks,submissions,events,operations:0,leases:0,attempts:0,grants:0,approvals:0,production_effects:false};
}finally{db.close()}
assert.equal(digest(dbFile),before);fs.writeFileSync(out,JSON.stringify(result,null,2)+'\n',{flag:'wx'});console.log(`phase11f_gui_${step}_database_verified=1`);
