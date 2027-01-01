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
 if(!Number.isFinite(now)||(elapsed!==null&&(!Number.isFinite(elapsed)||elapsed<0))||!Number.isFinite(staleAfterMs)||staleAfterMs<0){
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

// A render may lag behind the last poll, invalidation or elapsed wall clock.
// Only the exact still-current dashboard observation can enable a UI mutation.
export type ControllerObservation<T>={value:T;observedAt:number};
export function controllerActionCurrent<T>(latest:ControllerObservation<T>|null,rendered:T|null,renderedAt:number|null,now:number):boolean{
 return latest!==null&&rendered!==null&&latest.value===rendered&&latest.observedAt===renderedAt&&
  connectionHealth({controllerAvailable:true,lastSuccessAt:renderedAt,controllerError:false,now}).current;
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

// Freshness alone is not safety readiness. The preview starts with dispatch
// denied; only its exact normal supervisor state may permit ordinary UI actions.
// Native admission remains authoritative. Inconsistent or unavailable status
// must not be interpreted as permission, and a controller loss is not a stop.
export function controllerMutationAllowed(supervisor:unknown,development:unknown):boolean{
 if(typeof supervisor!=='object'||supervisor===null||!('stop_state' in supervisor)||
  !('stop_latched' in supervisor)||!('dispatch_allowed' in supervisor)||
  supervisor.stop_state!=='STARTUP_DENY'||supervisor.stop_latched!==true||supervisor.dispatch_allowed!==false)return false;
 if(typeof development!=='object'||development===null||!('error' in development))return false;
 // Native status() overlays BLOCKED for any stop/journal/container recovery denial.
 // Do not reinterpret an unknown denial reason as permission.
 if('status' in development&&development.status==='BLOCKED')return false;
 const error=development.error;
 return error===null||(typeof error==='string'&&!['CONTROLLER_LOST','RECOVERY_BLOCKED',
  'EMERGENCY_STOP_LATCHED','DEVELOPMENT_STATE_UNAVAILABLE',
  'CONTAINER_RECOVERY_PENDING','CONTAINER_RECOVERY_FAILED',
  'ADMITTED_BEFORE_STOP_OUTCOME_UNCERTAIN'].includes(error));
}
