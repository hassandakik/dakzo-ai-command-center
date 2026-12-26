import type {Message,Run} from './api';

/** Failures that no other AI would change: the owner or the computer must act. */
const ELSEWHERE=/^EMERGENCY|DISK|STORE|PATH|PERMISSION|MODULE/;
/** Whether a cloud AI is offered after an answer of the local model: it failed, a required point failed, or the owner rated it poor. */
export function offersCloud(m:Pick<Message,'role'|'status'|'error'>,run?:Pick<Run,'cloud'|'feedback'|'verdict'>):boolean{
 if(m.role!=='assistant'||!run||run.cloud||m.status==='streaming'||m.status==='stopped')return false;
 if(m.status==='failed')return !ELSEWHERE.test(m.error??'');
 return run.feedback===-1||run.verdict?.state==='failed';
}

/** A cloud AI that would suit this question better than the one here, with the reason. */
export type Advice={go:boolean;why:'hard'|'none'|'poor'|'picture';change:boolean;to:string;model:string;name:string;model_name:string;most:number};
