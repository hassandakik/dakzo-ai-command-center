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
