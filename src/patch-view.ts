// Check the native patch dashboard wire shape before rendering or enabling actions.
const record=(v:unknown):v is Record<string,unknown>=>typeof v==='object'&&v!==null&&!Array.isArray(v);
const str=(v:unknown)=>typeof v==='string';
const bool=(v:unknown)=>typeof v==='boolean';
const nullableString=(v:unknown)=>v===null||str(v);
const i32=(v:unknown)=>typeof v==='number'&&Number.isInteger(v)&&v>=-2147483648&&v<=2147483647;
const validation=(v:unknown)=>record(v)&&str(v.status)&&bool(v.syntax_ok)&&i32(v.exit_code)&&
 typeof v.elapsed_ms==='number'&&Number.isSafeInteger(v.elapsed_ms)&&v.elapsed_ms>=0&&str(v.evidence_sha256)&&
 Array.isArray(v.tests)&&v.tests.every(t=>record(t)&&str(t.name)&&bool(t.passed));
const summary=(v:unknown)=>record(v)&&['proposal_run_id','proposal_sha256','original_failed_sha256','prior_validation_sha256',
 'approval_sha256','plan_sha256','target','unified_diff','preimage_sha256','postimage_sha256','current_manifest_sha256'].every(k=>str(v[k]))&&
 nullableString(v.apply_sha256)&&nullableString(v.rollback_sha256)&&(v.validation===null||validation(v.validation));
export function requirePatchView<T>(view:T):T{
 if(!record(view)||!str(view.run_id)||!str(view.status)||!nullableString(view.error)||
  !['review_only','authorization_closed','can_apply','can_validate','can_rollback'].every(k=>bool(view[k]))||
  !(view.summary===null||summary(view.summary)))throw new Error('Patch dashboard response malformed');
 return view;
}

// An action-only checkbox must not transfer consent to a replacement run,
// approval, workspace, controller incarnation or stop generation.
export type PatchConsentAction='apply'|'validate'|'rollback';
export type PatchConsentBinding={action:PatchConsentAction,scope:string};
export function patchConsentScope(view:unknown,supervisor:unknown,action:PatchConsentAction):string|null{
 if(!record(view)||!record(supervisor)||view.review_only!==false||view.authorization_closed!==false||
  supervisor.stop_state!=='STARTUP_DENY'||supervisor.stop_latched!==true||supervisor.dispatch_allowed!==false||
  !Number.isSafeInteger(supervisor.controller_pid)||!Number.isSafeInteger(supervisor.stop_generation)||
  (action==='apply'?view.can_apply:action==='validate'?view.can_validate:view.can_rollback)!==true||
  !record(view.summary)||!summary(view.summary)||!str(view.run_id)||!str(view.status))return null;
 const s=view.summary;
 return JSON.stringify([action,supervisor.controller_pid,supervisor.stop_generation,view.run_id,view.status,
  s.proposal_run_id,s.proposal_sha256,s.original_failed_sha256,s.prior_validation_sha256,s.approval_sha256,s.plan_sha256,
  s.target,s.unified_diff,s.preimage_sha256,s.postimage_sha256,s.current_manifest_sha256,s.apply_sha256,s.rollback_sha256,
  record(s.validation)?s.validation.evidence_sha256:null]);
}
export function currentPatchConsent(binding:PatchConsentBinding|null,view:unknown,supervisor:unknown):PatchConsentAction|null{
 return binding&&patchConsentScope(view,supervisor,binding.action)===binding.scope?binding.action:null;
}
