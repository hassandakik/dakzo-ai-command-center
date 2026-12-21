export type ConnectionState='connecting'|'connected'|'stale'|'unavailable';

export type ConnectionHealthInput={
 controllerAvailable:boolean;
 lastSuccessAt:number|null;
 controllerError:boolean;
 now:number;
 staleAfterMs?:number;
};

export type ConnectionHealth={
 state:ConnectionState;
 current:boolean;
 ageMs:number|null;
 label:string;
};

const DEFAULT_STALE_AFTER_MS=3_000;

export function connectionHealth(input:ConnectionHealthInput):ConnectionHealth{
 const {controllerAvailable,lastSuccessAt,controllerError,now}=input;
 const elapsed=lastSuccessAt===null?null:now-lastSuccessAt;
 const staleAfterMs=input.staleAfterMs??DEFAULT_STALE_AFTER_MS;
 if(!Number.isFinite(now)||(elapsed!==null&&!Number.isFinite(elapsed))||!Number.isFinite(staleAfterMs)||staleAfterMs<0){
  return {state:'unavailable',current:false,ageMs:null,label:'Unavailable'};
 }
 if(controllerError){
  return {state:'unavailable',current:false,ageMs:elapsed===null?null:Math.max(0,elapsed),label:'Unavailable'};
 }
 if(!controllerAvailable||lastSuccessAt===null){
  return {state:'connecting',current:false,ageMs:null,label:'Connecting'};
 }
 const ageMs=Math.max(0,now-lastSuccessAt);
 if(ageMs>staleAfterMs){
  return {state:'stale',current:false,ageMs,label:'Status stale'};
 }
 return {state:'connected',current:true,ageMs,label:'Connected'};
}

// The native cancel command may resolve with a state-lock failure instead of rejecting.
// Acknowledgement is not termination evidence; an idle or retained terminal view is valid.
const CANCELLATION_ACK_STATES=new Set(['IDLE','READY','BLOCKED','INTERRUPTED','COMPLETED','ROLLED_BACK','FAILED','CANCELLED','CANCELLING']);
export async function requestDevelopmentCancellation<T>(request:()=>Promise<T>):Promise<T>{
 const view=await request();
 if(typeof view!=='object'||view===null||!('status' in view)||!('error' in view)||
  typeof view.status!=='string'||!CANCELLATION_ACK_STATES.has(view.status)||
  (view.error!==null&&typeof view.error!=='string')||view.error==='DEVELOPMENT_STATE_UNAVAILABLE'){
  throw new Error('Development cancellation acknowledgement unavailable');
 }
 return view;
}
