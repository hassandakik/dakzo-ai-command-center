// IPC types alone do not validate runtime data. Reject malformed views before
// publishing them to React or treating them as current observations.
type Check=(value:unknown)=>boolean;
const str:Check=v=>typeof v==='string';
const num:Check=v=>typeof v==='number'&&Number.isFinite(v);
const bool:Check=v=>typeof v==='boolean';
const record=(v:unknown):v is Record<string,unknown>=>typeof v==='object'&&v!==null&&!Array.isArray(v);
const nullable=(check:Check):Check=>v=>v===null||check(v);
const array=(check:Check):Check=>v=>Array.isArray(v)&&v.every(check);
const shape=(fields:Record<string,Check>):Check=>v=>record(v)&&Object.entries(fields).every(([key,check])=>Object.hasOwn(v,key)&&check(v[key]));
const strings=array(str),textOrNull=nullable(str),numberOrNull=nullable(num);
const edge=shape({from:str,to:str});
const repository=shape({total_files:num,total_bytes:num,displayed_files:num,inventory_truncated:bool,
 languages:v=>record(v)&&Object.values(v).every(num),excluded:shape({ignored:num,secret:num,generated:num,binary:num,oversized:num}),
 files:array(shape({path:str,language:str,symbols:strings}))});
const context=shape({files:strings,dependencies:array(edge),used_bytes:num,budget_bytes:num,model_capacity_tokens:num,truncated:bool});
const plan=shape({summary:str,tasks:array(shape({id:str,title:str,files:strings,dependencies:strings}))});
const task=shape({id:str,title:str,target:str,dependencies:strings,status:str,attempts:num,max_attempts:num,batch:numberOrNull,checkpoint:textOrNull});
const inference=shape({role:str,model:str,duration_ms:num,tokens:num,tokens_per_second:num,outcome:str});
const evidence=shape({baseline:shape({failed:num,tests:num}),candidate:shape({passed:num,tests:num,skipped:num}),
 candidate_isolation:shape({mechanism:str,image_digest:str,node_version:str,memory_limit_bytes:num,cpu_limit_nanos:num,pids_limit:num}),
 baseline_checkpoint:str,candidate_checkpoint:str,diff_sha256:str});
const developmentView=shape({status:str,error:textOrNull,phase:str,progress:num,run_id:textOrNull,
 model:textOrNull,selected_model:textOrNull,current_role:textOrNull,current_task:textOrNull,workspace_path:textOrNull,
 completed_task_count:num,task_total:num,batch_index:num,batch_total:num,test_attempts:num,rollback_available:bool,approved:bool,
 approval_sha256:textOrNull,export_path:textOrNull,report:textOrNull,diff:textOrNull,logs:strings,changed_files:strings,blockers:strings,
 task_queue:array(task),inference:array(inference),repository:nullable(repository),context:nullable(context),plan:nullable(plan),
 budget:nullable(shape({elapsed_ms:num,remaining_ms:num})),evidence:nullable(evidence)});

// Completed views enable candidate approval/export. Require the same evidence
// invariants that native approval checks, without treating IPC as authentication.
const count=(v:unknown):v is number=>typeof v==='number'&&Number.isSafeInteger(v)&&v>=0;
const digest=(v:unknown):boolean=>typeof v==='string'&&v.length===64&&/^[0-9a-f]+$/.test(v);
const checkpoint=(v:unknown):boolean=>typeof v==='string'&&(v.length===40||v.length===64)&&/^[0-9a-f]+$/.test(v);
function completedEvidence(view:Record<string,unknown>):boolean{
 const e=view.evidence;
 if(!record(e)||!record(e.candidate)||!projectPath(view.workspace_path)||!nonempty(view.run_id)||typeof view.diff!=='string')return false;
 const c=e.candidate;
 return checkpoint(e.baseline_checkpoint)&&checkpoint(e.candidate_checkpoint)&&digest(e.diff_sha256)&&
  view.baseline_checkpoint===e.baseline_checkpoint&&view.candidate_checkpoint===e.candidate_checkpoint&&
  e.tests_immutable===true&&e.source_manifest_verified===true&&count(c.tests)&&count(c.passed)&&count(c.skipped)&&
  c.passed>0&&c.passed+c.skipped===c.tests&&c.failed===0&&c.todo===0&&c.cancelled===0&&c.exit_code===0&&
  (view.approved===true?digest(view.approval_sha256):view.approval_sha256===null&&view.export_path===null);
}

export function requireDevelopmentRenderView<T>(view:T):T{
 if(!record(view)||!developmentView(view)||(view.status==='COMPLETED'&&!completedEvidence(view)))
  throw new Error('Development response is incomplete or malformed');
 return view;
}

// Validate preparation and inventory replies before publishing state or consent.
const nonempty:Check=v=>typeof v==='string'&&v.trim().length>0;
const projectPath:Check=v=>typeof v==='string'&&v.trim().length>0&&!v.includes('\0');
const preparation=shape({authorization_token:nonempty,canonical_path:projectPath,test_label:nonempty,
 expires_unix_ms:v=>typeof v==='number'&&Number.isSafeInteger(v)&&v>0,repository,
 profile:nonempty,image_reference:str,commands:array(strings)});
const modelName:Check=v=>typeof v==='string'&&/^[A-Za-z0-9._:-]{1,64}$/.test(v)&&!v.toLowerCase().endsWith('-cloud')&&!v.toLowerCase().includes(':cloud');
const modelRow=shape({name:modelName,size:v=>typeof v==='number'&&Number.isInteger(v)&&v>=0,
 modified_at:v=>typeof v==='string'&&new TextEncoder().encode(v).length<=64});

export function requireDevelopmentPreparation<T>(value:T):T{
 if(!preparation(value))throw new Error('Project preparation response is incomplete or malformed');
 return value;
}
export function requireDevelopmentModels<T>(value:T):T{
 if(!Array.isArray(value)||value.length>500||!value.every(modelRow)||new Set(value.map(row=>row.name)).size!==value.length)
  throw new Error('Installed model response is incomplete or malformed');
 return value;
}
export function requireDevelopmentDemoPath<T>(value:T):T{
 if(!projectPath(value))throw new Error('Demo workspace response is incomplete or malformed');
 return value;
}

// A token authorizes the native canonical project, not an edited path or a
// stale render. Native launch still independently checks expiry and the manifest.
export function developmentPreparationCurrent<T extends {canonical_path:string;expires_unix_ms:number}>(rendered:T|null,current:T|null,path:string,now:number):rendered is T{
 return rendered!==null&&rendered===current&&rendered.canonical_path===path&&
  Number.isSafeInteger(now)&&now>0&&Number.isSafeInteger(rendered.expires_unix_ms)&&now<rendered.expires_unix_ms;
}

// Owner consent is tied to the displayed launch, including recovery identity.
// A fresh preparation or a changed objective/model policy requires new consent.
export function developmentLaunchScope(prepared:{authorization_token:string;canonical_path:string}|null,
 view:{status:string;run_id:string|null},objective:string,model:string,fallback:string,escalation:boolean):string|null{
 if(!prepared||!objective.trim()||!model||!['READY','FAILED','CANCELLED','INTERRUPTED'].includes(view.status))return null;
 return JSON.stringify([prepared.authorization_token,prepared.canonical_path,view.status,view.run_id,objective,model,fallback,escalation]);
}
