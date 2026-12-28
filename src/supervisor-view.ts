// A fresh dashboard reply is not a valid observation unless the supervisor
// wire fields are safe to render and complete. Native admission is separate.
export function requireSupervisorView<T>(view:T):T{
 const count=(v:unknown)=>typeof v==='number'&&Number.isSafeInteger(v)&&v>=0;
 if(typeof view!=='object'||view===null||Array.isArray(view))throw new Error('Supervisor response malformed');
 const v=view as Record<string,unknown>;
 if((v.stop_state!=='STARTUP_DENY'&&v.stop_state!=='EMERGENCY_STOPPED')||
  typeof v.stop_latched!=='boolean'||typeof v.dispatch_allowed!=='boolean'||
  !count(v.stop_generation)||!count(v.active_leases)||!count(v.unresolved_operations)||
  typeof v.controller_pid!=='number'||!Number.isInteger(v.controller_pid)||v.controller_pid<=0||v.controller_pid>0xffffffff||
  !(v.incident===null||typeof v.incident==='string'))throw new Error('Supervisor response malformed');
 return view;
}
