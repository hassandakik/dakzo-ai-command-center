import type {Message,Run} from './api';

/** Only known local-model failures can justify suggesting another model.
 * Unknown, recovery, safety and authorization failures need their own remedy. */
const LOCAL_FAILURES=new Set([
 'ANSWER_UNREADABLE','NO_LOCAL_MODELS','NO_VISION_MODEL','MODEL_UNAVAILABLE',
 'LOCAL_SERVER_UNAVAILABLE','MODEL_OUT_OF_MEMORY','MODEL_TOOLS_UNSUPPORTED',
 'MODEL_USED_NO_TOOL','TIMEOUT','TRANSPORT_ERROR','RESPONSE_INCOMPLETE',
 'EMPTY_RESPONSE','SERVER_REJECTED','INVALID_JSON','RESPONSE_LIMIT',
]);
/** Whether a cloud AI is offered after an answer of the local model: it failed, a required point failed, or the owner rated it poor. */
export function offersCloud(m:Pick<Message,'role'|'status'|'error'>,run?:Pick<Run,'cloud'|'feedback'|'verdict'>):boolean{
 if(m.role!=='assistant'||!run||run.cloud)return false;
 if(m.status==='failed')return LOCAL_FAILURES.has(m.error??'');
 return m.status==='done'&&m.error===null&&(run.feedback===-1||run.verdict?.state==='failed');
}

/** A cloud AI that would suit this question better than the one here, with the reason. */
export type Advice={go:boolean;why:'hard'|'none'|'poor'|'picture';change:boolean;to:string;model:string;name:string;model_name:string;most:number};
