export type DevelopmentStatus=
 'IDLE'|'READY'|'COPYING'|'RECOVERING'|'BASELINE_TEST'|'PLANNING'|'IMPLEMENTING'|'TESTING'|
 'DIAGNOSING'|'REPAIRING'|'VERIFYING'|'REVIEWING'|'BLOCKED'|'PAUSING'|'PAUSED'|'INTERRUPTED'|'COMPLETED'|'ROLLED_BACK'|'FAILED'|'CANCELLING'|'CANCELLED';

export type DevelopmentControls={canStart:boolean;canCancel:boolean;canRecover:boolean;canPause:boolean;canResume:boolean};
export type DevelopmentArtifactControls={canApprove:boolean;canExport:boolean};

const ACTIVE=new Set<DevelopmentStatus>([
 'COPYING','RECOVERING','BASELINE_TEST','PLANNING','IMPLEMENTING','TESTING','DIAGNOSING','REPAIRING','VERIFYING','REVIEWING','PAUSING','PAUSED','CANCELLING'
]);

export function developmentControls(status:string,authorized:boolean,objective:string):DevelopmentControls{
 const active=ACTIVE.has(status as DevelopmentStatus);
 return {
  canStart:status==='READY'&&authorized&&objective.trim().length>0,
  canCancel:active&&status!=='CANCELLING',
  canRecover:(status==='FAILED'||status==='CANCELLED'||status==='INTERRUPTED')&&authorized&&objective.trim().length>0,
  canPause:active&&!['CANCELLING','COPYING','PAUSING','PAUSED'].includes(status),
  canResume:status==='PAUSED'
 };
}

export function developmentArtifactControls(status:string,approved:boolean,destination:string):DevelopmentArtifactControls{
 return {canApprove:status==='COMPLETED'&&!approved,canExport:status==='COMPLETED'&&approved&&destination.trim().length>0};
}

export function boundedDevelopmentLogs(lines:readonly string[],limit=200):string[]{
 if(!Number.isSafeInteger(limit)||limit<=0)return [];
 return lines.slice(-limit);
}

const STATUS_UNAVAILABLE='Development workflow status is unavailable. No new run can be authorized.';
export function developmentPollError(current:string,available:boolean):string{
 if(!available)return STATUS_UNAVAILABLE;
 return current===STATUS_UNAVAILABLE?'':current;
}

export type InstalledDevelopmentModel={name:string;size:number;modified_at:string};
export type DevelopmentInferenceRecord={role:string;model:string;outcome:string};

export function selectDevelopmentModel(models:readonly InstalledDevelopmentModel[],current:string):string{
 if(models.some(model=>model.name===current))return current;
 return models[0]?.name??'';
}

// Model discovery is advisory; do not launch with a removed or duplicate
// selection, or with escalation enabled without an explicit fallback.
export function developmentModelRequest(models:readonly InstalledDevelopmentModel[],model:string,fallbackModel:string,allowEscalation:boolean):{model:string;fallback_models:string[];allow_model_escalation:boolean}|null{
 if(!model||!models.some(item=>item.name===model))return null;
 if(fallbackModel&&(fallbackModel===model||!models.some(item=>item.name===fallbackModel)))return null;
 if(allowEscalation&&!fallbackModel)return null;
 return {model,fallback_models:fallbackModel?[fallbackModel]:[],allow_model_escalation:allowEscalation};
}

// A state-lock error is a failed observation, not a current terminal run.
const OBSERVABLE_DEVELOPMENT_STATES=new Set<string>([...ACTIVE,'IDLE','READY','BLOCKED','INTERRUPTED','COMPLETED','ROLLED_BACK','FAILED','CANCELLED']);
export function requireDevelopmentStatusObservation<T>(view:T):T{
 if(typeof view!=='object'||view===null||!('status' in view)||!('error' in view)||
  typeof view.status!=='string'||!OBSERVABLE_DEVELOPMENT_STATES.has(view.status)||
  (view.error!==null&&typeof view.error!=='string')||view.error==='DEVELOPMENT_STATE_UNAVAILABLE'){
  throw new Error('Development status unavailable');
 }
 return view;
}

// Stale or invalid clocks never establish a current development observation.
export function developmentStatusObservationCurrent(observedAt:number|null,now:number):boolean{
 if(observedAt===null||!Number.isFinite(observedAt)||!Number.isFinite(now))return false;
 const age=now-observedAt;
 return Number.isFinite(age)&&age>=0&&age<=3_000;
}

// No ordinary UI observation or acknowledgement can release a requested stop.
export function emergencyStopLatched(previous:boolean,error:string|null,requested=false):boolean{
 return previous||requested||error==='EMERGENCY_STOP_LATCHED';
}

export function emergencyStopEnabled(controllerAvailable:boolean,developmentStatus:string,starting=false,statusCurrent=true):boolean{
 return controllerAvailable||!statusCurrent||starting||ACTIVE.has(developmentStatus as DevelopmentStatus);
}

export function fallbackAuthorizationMessage(fallbackModel:string,authorized:boolean):string{
 if(!fallbackModel)return 'No fallback selected. DAKZO will use only the primary model.';
 if(!authorized)return `${fallbackModel} is selected but not authorized. Selection alone never grants fallback permission.`;
 return `${fallbackModel} is explicitly authorized as the bounded fallback model.`;
}
export function changeFallbackModel(fallbackModel:string):{fallbackModel:string;allowEscalation:false}{
 return {fallbackModel,allowEscalation:false};
}

export function developmentRunFailureMessage(code:string|null,inference:readonly DevelopmentInferenceRecord[]):string{
 if(code!=='MODEL_RECOVERY_EXHAUSTED')return code?developmentErrorMessage({code}):'';
 const last=inference.at(-1);
 const detail=last?.outcome.startsWith('invalid:')?` Last validation result: ${last.outcome.slice('invalid:'.length)}.`:'';
 const model=last?.model??'the selected model';
 return `Planning failed after two bounded attempts with ${model}.${detail} Review the retained run, then select an installed fallback model and explicitly authorize fallback before starting a fresh recovery run.`;
}

export function developmentErrorMessage(error:unknown):string{
 const code=typeof error==='object'&&error!==null&&'code' in error&&typeof (error as {code?:unknown}).code==='string'?(error as {code:string}).code:'';
 const diagnostic=typeof error==='object'&&error!==null&&'diagnostic' in error&&typeof (error as {diagnostic?:unknown}).diagnostic==='string'?(error as {diagnostic:string}).diagnostic:'';
 const messages:Record<string,string>={
  CONTAINER_RECOVERY_PENDING:'Container recovery pending.',
  CONTAINER_RECOVERY_FAILED:'Cannot verify container cleanup. Check WSL and Podman.',
  RECOVERY_BLOCKED:'Controller journal unverified. Development blocked.',
  ADMITTED_BEFORE_STOP_OUTCOME_UNCERTAIN:'Admitted before stop. Verify the outcome before taking further action.',
  EMERGENCY_STOP_LATCHED:'Emergency stop is latched. Preserve recovery evidence; restart requires protected authorization.',
  AUTHORIZATION_REQUIRED:'Inspect the project again and explicitly authorize a fresh run. No current preparation authorization is available.',
  AUTHORIZATION_REJECTED:'The project authorization expired, was consumed, or was revoked. Inspect the project again and explicitly authorize a fresh run.',
  PROJECT_STORE_UNAVAILABLE:'Recovery storage is unavailable or contains a filesystem redirect. Preserve the run evidence and inspect the project storage before retrying.',
  MODEL_UNAVAILABLE:'The selected Ollama model is not installed. Refresh the installed model list and select an available model.',
  LOCAL_SERVER_UNAVAILABLE:'Local Ollama is unavailable at 127.0.0.1:11434. Start Ollama, then refresh installed models.',
  MODEL_LIST_REJECTED:'Ollama returned an invalid or oversized installed model list. No model was selected.',
  MODEL_REJECTED:'The selected model name is invalid.',
  CLOUD_MODEL_NOT_AUTHORIZED:'The selected Ollama model is cloud-backed or has unverified remote metadata. Choose an installed local model; cloud inference is not authorized.',
  MODEL_METADATA_REJECTED:'Ollama did not provide usable local model capability and context metadata. Inspect the installed model and server version; no task prompt was sent.',
  MODEL_CAPABILITY_REJECTED:'The installed model does not report completion capability. Select a local coding model that supports text completion.',
  MODEL_CONTEXT_BUDGET_EXCEEDED:'The request and reserved output exceed the model context estimate. Narrow the task or explicitly select a local model with sufficient reported context; the request was not silently truncated.',
  MODEL_RECOVERY_EXHAUSTED:'The selected model exhausted its bounded recovery attempts. Review the retained inference diagnostics, then select and explicitly authorize an installed fallback before starting a fresh recovery run.',
  PROMPT_LIMIT:'The targeted repository context exceeded the safe model prompt budget.',
  PROJECT_BUDGET_REJECTED:'The project execution budget must be finite and no longer than 60 minutes.',
  VERIFICATION_PROFILE_NOT_QUALIFIED:'This repository was recognized, but its contained offline verification runner has not yet been owner-qualified in this build.',
  REVIEW_CONTEXT_INCOMPLETE:'The bounded review context was incomplete. Prior findings remain unresolved and completion was blocked.',
  EXPORT_NOT_APPROVED:'Approve the independently verified candidate before exporting it.',
  EXPORT_EVIDENCE_REJECTED:'The approved workspace or approval record changed after verification. Export was blocked.',
  EXPORT_DESTINATION_EXISTS:'The export destination already exists. Choose a new empty path; DAKZO will not overwrite it.',
  EXPORT_PATH_REJECTED:'Choose a new absolute export path outside the original source repository.'
 };
 return diagnostic||(Object.hasOwn(messages,code)?messages[code]:'The AI development request was rejected. Review the repository, model, and retained workflow status before retrying.');
}

// Request both stops immediately. An IPC acknowledgement does not prove exit.
type StopRequest = (()=>Promise<void>) | undefined;
async function requestStop(send:StopRequest):Promise<'acknowledged'|'unknown'|'unavailable'>{
 if(!send)return 'unavailable';
 let timer:ReturnType<typeof setTimeout>|undefined;
 const timeout=new Promise<'unknown'>(resolve=>{timer=setTimeout(()=>resolve('unknown'),5000)});
 try{
  return await Promise.race([send().then(()=> 'acknowledged' as const),timeout]);
 }catch{return 'unknown'}
 finally{if(timer!==undefined)clearTimeout(timer)}
}

export async function requestEmergencyStops(controllerStop:StopRequest,developmentCancel:StopRequest){
 const [controller,development]=await Promise.all([
  requestStop(controllerStop),
  requestStop(developmentCancel),
 ]);
 return {controller,development};
}

// An ordinary startup denial also sets the latch; it is not evidence of an emergency.
// This confirms the controller's reported stop only, not worker termination.
export function controllerStopConfirmed(status:{stop_state?:string;stop_latched:boolean;dispatch_allowed:boolean}):boolean{
 return status.stop_state==='EMERGENCY_STOPPED'&&status.stop_latched===true&&status.dispatch_allowed===false;
}
