import assert from 'node:assert/strict';
import test from 'node:test';
import * as launch from '../../src/development-view.ts';
import {requireDevelopmentRenderView,requireDevelopmentPreparation,requireDevelopmentModels,requireDevelopmentDemoPath,developmentPreparationCurrent} from '../../src/development-view.ts';

const idle=()=>({status:'IDLE',error:null,phase:'Awaiting project authorization',progress:0,run_id:null,
 model:null,selected_model:null,current_role:null,current_task:null,workspace_path:null,completed_task_count:0,task_total:0,
 batch_index:0,batch_total:0,test_attempts:0,rollback_available:false,approved:false,approval_sha256:null,export_path:null,
 report:null,diff:null,logs:[],changed_files:[],blockers:[],task_queue:[],inference:[],repository:null,context:null,plan:null,budget:null,evidence:null});
test('complete idle view is accepted unchanged',()=>{const v=idle();assert.equal(requireDevelopmentRenderView(v),v)});
test('partial and null views cannot be published',()=>{
 for(const v of [null,[],{status:'READY',error:null},{...idle(),logs:null},{...idle(),approved:'false'},{...idle(),run_id:{}},{...idle(),progress:NaN}])
  assert.throws(()=>requireDevelopmentRenderView(v));
 for(const key of Object.keys(idle())){const v:Record<string,unknown>=idle();delete v[key];assert.throws(()=>requireDevelopmentRenderView(v),key)}
});
test('malformed nested render fields fail closed',()=>{
 for(const v of [{task_queue:[null]},{inference:[{role:'Reviewer',model:'m',duration_ms:1,tokens:2,tokens_per_second:null,outcome:'ok'}]},
 {blockers:[{}]},{logs:[{}]},{changed_files:[null]},{repository:{total_files:1,total_bytes:2}},{context:{files:[],dependencies:[null]}},
 {plan:{summary:'plan',tasks:[{id:'1',title:'task',files:null,dependencies:[]}]}},{budget:{elapsed_ms:1}},{evidence:{baseline:null}}])
  assert.throws(()=>requireDevelopmentRenderView({...idle(),...v}));
});
test('valid nested task and inference data are not normalized or discarded',()=>{
 const v={...idle(),status:'IMPLEMENTING',task_queue:[{id:'1',title:'task',target:'src/a.ts',dependencies:[],status:'RUNNING',attempts:1,max_attempts:2,batch:1,checkpoint:null}],
 inference:[{role:'Developer',model:'m',duration_ms:10,tokens:1,tokens_per_second:100,outcome:'ok'}],budget:{elapsed_ms:10,remaining_ms:20},logs:['event']};
 assert.equal(requireDevelopmentRenderView(v),v);
});

const prepared=()=>({authorization_token:'00000000-0000-4000-8000-000000000001',canonical_path:'C:\\demo',test_label:'node --test',expires_unix_ms:1800000000000,
 repository:{total_files:1,total_bytes:10,displayed_files:1,inventory_truncated:false,languages:{JavaScript:1},excluded:{ignored:0,secret:0,generated:0,binary:0,oversized:0},files:[{path:'a.js',language:'JavaScript',symbols:[]}]},
 profile:'NODE',image_reference:'local-image',commands:[['node','--test']]});
test('preparation is accepted unchanged only with a complete render and consent shape',()=>{
 const valid=prepared();assert.equal(requireDevelopmentPreparation(valid),valid);
 for(const key of Object.keys(valid)){const incomplete:Record<string,unknown>=prepared();delete incomplete[key];assert.throws(()=>requireDevelopmentPreparation(incomplete),key)}
 for(const changes of [{authorization_token:''},{canonical_path:{}},{expires_unix_ms:NaN},{expires_unix_ms:-1},{profile:null},{commands:[null]},{commands:[[{}]]},{repository:{}}])
  assert.throws(()=>requireDevelopmentPreparation({...valid,...changes}));
});
test('malformed or duplicate model inventory is rejected before selection and rendering',()=>{
 const model={name:'qwen2.5:7b',size:123,modified_at:'2026-01-01T00:00:00Z'};
 const models=[model];assert.equal(requireDevelopmentModels(models),models);assert.deepEqual(requireDevelopmentModels([]),[]);
 for(const invalid of [null,{},[null],[{}],[{...model,name:''}],[{...model,name:'a:cloud'}],[{...model,name:'a-cloud'}],[{...model,size:-1}],[{...model,size:Infinity}],[{...model,size:0.5}],[{...model,modified_at:null}],[model,model],Array.from({length:501},(_,i)=>({...model,name:`model${i}`}))])
  assert.throws(()=>requireDevelopmentModels(invalid));
});
test('only a nonempty string path without a NUL can be published for a demo',()=>{
 for(const path of ['C:\\demo','/tmp/demo','C:\\space name'])assert.equal(requireDevelopmentDemoPath(path),path);
 for(const path of [null,{},[],1,'','   ','a\0b'])assert.throws(()=>requireDevelopmentDemoPath(path));
});

test('preparation is bound to the exact displayed path and current object',()=>{
 const p=prepared(),now=p.expires_unix_ms-1;
 assert.equal(developmentPreparationCurrent(p,p,p.canonical_path,now),true);
 for(const path of ['C:\\other','C:\\DEMO',p.canonical_path+' ',''])assert.equal(developmentPreparationCurrent(p,p,path,now),false);
 assert.equal(developmentPreparationCurrent(p,null,p.canonical_path,now),false);
 assert.equal(developmentPreparationCurrent(p,{...p},p.canonical_path,now),false);
 assert.equal(developmentPreparationCurrent(null,null,p.canonical_path,now),false);
});
test('preparation expires at the deadline and rejects invalid clocks',()=>{
 const p=prepared();
 for(const now of [p.expires_unix_ms,p.expires_unix_ms+1,NaN,Infinity,-1,0,1.5])assert.equal(developmentPreparationCurrent(p,p,p.canonical_path,now),false);
 assert.equal(developmentPreparationCurrent(p,p,p.canonical_path,p.expires_unix_ms-1),true);
});

const launchView={status:'READY',run_id:null};
const launchScope=(p=prepared(),view:{status:string;run_id:string|null}=launchView,objective='Fix the test',model='local:3b',fallback='local:7b',escalation=false)=>
 launch.developmentLaunchScope(p,view,objective,model,fallback,escalation);
test('development consent changes with every launch input and retained run identity',()=>{
 const scope=launchScope();assert.ok(scope);assert.equal(launchScope(),scope);
 for(const other of [launchScope({...prepared(),authorization_token:'new-token'}),launchScope({...prepared(),canonical_path:'other'}),
  launchScope(prepared(),launchView,'Fix another test'),launchScope(prepared(),launchView,'Fix the test','local:7b','local:3b'),
  launchScope(prepared(),launchView,'Fix the test','local:3b','local:9b'),launchScope(prepared(),launchView,'Fix the test','local:3b','local:7b',true),
  launchScope(prepared(),{status:'FAILED',run_id:'run-a'}),launchScope(prepared(),{status:'READY',run_id:'run-b'})]){
  assert.ok(other);assert.notEqual(other,scope);
 }
 assert.notEqual(launchScope(prepared(),{status:'FAILED',run_id:'run-a'}),launchScope(prepared(),{status:'FAILED',run_id:'run-b'}));
});
test('development consent exists only for a prepared start or recovery with an objective and model',()=>{
 for(const status of ['IDLE','BLOCKED','IMPLEMENTING','PAUSED','COMPLETED','CANCELLING','unknown'])
  assert.equal(launchScope(prepared(),{status,run_id:null}),null);
 for(const status of ['READY','FAILED','CANCELLED','INTERRUPTED'])assert.ok(launchScope(prepared(),{status,run_id:'run-a'}));
 assert.equal(launch.developmentLaunchScope(null,launchView,'Fix the test','local:3b','',false),null);
 assert.equal(launchScope(prepared(),launchView,'   '),null);
 assert.equal(launchScope(prepared(),launchView,'Fix the test',''),null);
});
