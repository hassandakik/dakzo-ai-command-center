export type DevelopmentStatus=
 'IDLE'|'READY'|'COPYING'|'BASELINE_TEST'|'PLANNING'|'IMPLEMENTING'|'TESTING'|
 'DIAGNOSING'|'REPAIRING'|'VERIFYING'|'COMPLETED'|'ROLLED_BACK'|'FAILED'|'CANCELLING'|'CANCELLED';

export type DevelopmentControls={canStart:boolean;canCancel:boolean;canRecover:boolean};

const ACTIVE=new Set<DevelopmentStatus>([
 'COPYING','BASELINE_TEST','PLANNING','IMPLEMENTING','TESTING','DIAGNOSING','REPAIRING','VERIFYING','CANCELLING'
]);

export function developmentControls(status:string,authorized:boolean,objective:string):DevelopmentControls{
 const active=ACTIVE.has(status as DevelopmentStatus);
 return {
  canStart:status==='READY'&&authorized&&objective.trim().length>0,
  canCancel:active&&status!=='CANCELLING',
  canRecover:(status==='FAILED'||status==='CANCELLED')&&authorized&&objective.trim().length>0
 };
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

export function selectDevelopmentModel(models:readonly InstalledDevelopmentModel[],current:string):string{
 if(models.some(model=>model.name===current))return current;
 return models[0]?.name??'';
}

export function developmentErrorMessage(error:unknown):string{
 const code=typeof error==='object'&&error!==null&&'code' in error&&typeof (error as {code?:unknown}).code==='string'?(error as {code:string}).code:'';
 const messages:Record<string,string>={
  MODEL_UNAVAILABLE:'The selected Ollama model is not installed. Refresh the installed model list and select an available model.',
  LOCAL_SERVER_UNAVAILABLE:'Local Ollama is unavailable at 127.0.0.1:11434. Start Ollama, then refresh installed models.',
  MODEL_LIST_REJECTED:'Ollama returned an invalid or oversized installed model list. No model was selected.',
  MODEL_REJECTED:'The selected model name is invalid.',
  PROMPT_LIMIT:'The targeted repository context exceeded the safe model prompt budget.'
 };
 return messages[code]??'The AI development request was rejected. Review the repository, model, and retained workflow status before retrying.';
}
