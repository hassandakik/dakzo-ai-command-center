// Startup status is historical, not a current controller observation or grant.
const failureCodes = new Set([
 'data_directory_unavailable','data_path_rejected','environment_rejected',
 'process_launch_failed','pipe_setup_failed','handshake_failed','handshake_timeout',
 'controller_busy','database_open_failed','database_initialization_failed',
 'recovery_validation_failed','startup_configuration_rejected','review_initialization_failed',
 'dashboard_initialization_failed','model_initialization_failed',
]);
export function requireControllerStartup<T>(view:T):T{
 if(typeof view!=='object'||view===null||Array.isArray(view))throw new Error('Controller startup response malformed');
 const v=view as Record<string,unknown>;
 if(typeof v.message!=='string'||v.message.trim()===''||!(
  (v.available===true&&v.code===null&&v.stop_state===undefined)||
  (v.available===false&&typeof v.code==='string'&&failureCodes.has(v.code)&&v.stop_state==='RECOVERY_BLOCKED')
 ))throw new Error('Controller startup response malformed');
 return view;
}
