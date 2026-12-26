import {invoke} from '@tauri-apps/api/core';

export type Json=Record<string,unknown>;
export type RunStatus='queued'|'running'|'pausing'|'paused'|'waiting_approval'|'completed'|'failed'|'cancelled'|'interrupted';
export type Mode='auto'|'ask'|'plan'|'execute'|'review';
export type Attachment={id:string;name:string;mime:string;kind:'text'|'image'|'other';size:number;data_url?:string;text?:string};
export type Message={id:string;parent_id:string|null;role:'user'|'assistant';content:string;status:'done'|'streaming'|'stopped'|'failed'|'interrupted';error:string|null;steering:string[];siblings:string[];attachments:Attachment[];created_ms:number};
export type Activity={id:number;kind:string;tool:string;title:string;status:'running'|'done'|'failed'|'waiting'|'cancelled'|'interrupted';detail:string;result:string;error:string|null;started_ms:number;ended_ms:number|null};
export type Approval={id:string;kind:string;title:string;risk:string;detail:Json|null;action_sha256:string;status:'pending'|'approved'|'rejected'|'expired';note:string;created_ms:number;decided_ms:number|null};
export type Edit={id:string;path:string;diff:string;state:'intent'|'applied'|'undone'|'failed';created_ms:number};
export type Artifact={id:string;name:string;version:number;mime:string;size:number;created_ms:number;conversation_id:string|null;conversation:string|null;project:string|null;text?:string;data_url?:string};
export type Verdict={state:'done'|'open'|'failed';own:boolean;before:boolean|null;criteria:{id:string;text:string;proof:string;path:string;state:'met'|'open'|'failed';why:string;by:string;note:string|null}[]};
export type CloudNote={to:string;name:string;model:string;text?:string|null;cost?:number|null;cut?:boolean|null;late?:string|null;simulated:boolean};
export type Run={cloud?:CloudNote;verdict?:Verdict|null;id:string;conversation_id:string;message_id:string;mode:string;model:string;status:RunStatus;error:string|null;input_tokens:number;output_tokens:number;feedback:number;created_ms:number;started_ms:number|null;ended_ms:number|null;activities:Activity[];approvals:Approval[];edits:Edit[];artifacts:Artifact[];proof?:'passed'|'failed'|'older'|'none'|null};
export type Summary={id:string;project_id:string|null;title:string;pinned:number;archived:number;mode:Mode;model:string;updated_ms:number;run_status:RunStatus|null;summary:string|null};
export type Conversation=Omit<Summary,'summary'>&{summary:{text:string;current:boolean;ms:number}|null;messages:Message[];runs:Run[];criteria?:{id:string;text:string;proof:string;path:string}[];imported?:{source:string;file:string;redacted:boolean;created_ms:number}|null};
export type Project={id:string;name:string;path:string;instructions:string};
export type Status={blocked:string|null;active:string[];unread:number;quiet?:boolean;waiting?:string|null};
export type Model={name:string;size:number;modified_at:string};
export type Health={execution:string|null;ollama:string|null;models:Model[];git:string|null;browser:string|null;store:string|null;sandbox:{status:string;phase:string;error:string|null}|null;active:number;version:string;platform:string;autostart:boolean|null;awake:boolean|null;pace?:{threads:number|null;processors:number;reserve:number;night:boolean;behind:{seen:number;low:number;can_limit:boolean;limit:number|null}};temperature:{celsius:number;source:'system'|'graphics';hot:boolean}|null;machine:{battery:number|null;plugged:boolean|null;memory_total:number|null;memory_free:number|null;processor:number|null;disk_free:number|null}};
export type GoalStep={id:string;position:number;title:string;prompt:string;mode:Mode;depends:number[];status:'pending'|'running'|'done'|'failed';conversation_id:string|null;run_status:RunStatus|null;error:string|null;check:string;file?:string|null;checking:boolean;check_conversation:string|null;branch?:string|null;tries:number;next_ms:number|null};
export type PlanStep={id?:string|null;title:string;prompt:string;mode:Mode;depends:number[];check:string;file?:string|null};
export type GoalVersion={ms:number;by:'owner'|'assistant';title:string;objective:string;steps:PlanStep[]};
export type Goal={id:string;project_id:string|null;project:string|null;title:string;objective:string;status:'draft'|'running'|'paused'|'blocked'|'done';steps:GoalStep[];priority:number;due_ms:number|null;retries:number;proposed:{id:string;from:number;reason:string;step:PlanStep}[];versions:GoalVersion[]};
export type Prompt={id:string;name:string;content:string};
export type Backup={name:string;place:'dakzo'|'downloads'|'outside';size:number;modified_ms:number;sealed:boolean};
export type Settings=Record<string,string>;
export type Notice={id:number;severity:string;title:string;body:string;conversation_id:string|null;read:number;created_ms:number};
export type Memory={id:string;project_id:string|null;project:string|null;kind:string;content:string;source:string;status:'proposed'|'approved';updated_ms:number;files:string[];stale:{path:string;missing:boolean}[];conflicts:{id:string;status:'proposed'|'approved';preferred:boolean}[];twins?:{id:string;preferred:boolean}[];trust?:{level:'high'|'medium'|'low';why:string};revision:string|null;result?:MemoryResult|null;superseded_by:string|null;versions:{kind:string;content:string;updated_ms:number;more?:MemoryMore|null}[];more?:MemoryMore|null;holds?:'now'|'later'|'over'};
export type MemoryResult={took_ms?:number;tokens?:number;steps?:number;helped?:number;used?:number;failed?:number};
export type MemoryMore={about:string;value:string;from:string;until:string;origin:string;tests:string[];problem:string;cause:string;tries:string[];evidence?:{ok:boolean;title:string;detail:string;result:string;ms:number;conversation_id:string}[]};
export type Day={day:string;completed:number;failed:number;cancelled:number;files_changed:number;commits:number;pushes:number;approved:number;rejected:number;saved_files:number;tasks:{id:string;conversation_id:string;status:RunStatus;error:string|null;ended_ms:number;title:string;files:number;commits:number;tests:number}[];blocked:{title:string}[]};
export type Schedule={id:string;name:string;prompt:string;mode:Mode;project_id:string|null;project:string|null;kind:'once'|'interval'|'daily'|'weekly';at_ms:number|null;minutes:number;weekday:number;catch_up:number;enabled:number;next_ms:number|null;last_ms:number|null;conversation_id:string|null};

export class AppError extends Error{code:string;constructor(code:string){super(code);this.code=code}}
export function errorCode(error:unknown):string{
 if(error instanceof AppError)return error.code;
 if(typeof error==='object'&&error!==null&&typeof (error as {code?:unknown}).code==='string')return (error as {code:string}).code;
 return 'UNEXPECTED_ERROR';
}
export async function call<T=null>(op:string,args:Json={}):Promise<T>{
 try{return await invoke<T>('assistant',{request:{op,...args}})}
 catch(error){throw new AppError(errorCode(error))}
}
