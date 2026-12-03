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
