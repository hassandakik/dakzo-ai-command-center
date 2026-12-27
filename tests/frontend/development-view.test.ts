import assert from 'node:assert/strict';
import test from 'node:test';
import {requireDevelopmentRenderView} from '../../src/development-view.ts';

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
