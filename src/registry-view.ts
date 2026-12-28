// Validate native registry replies before passing them to React. A malformed row
// must not take down the Engine Room, including its emergency-stop controls.
const record=(v:unknown):v is Record<string,unknown>=>typeof v==='object'&&v!==null&&!Array.isArray(v);
const str=(v:unknown)=>typeof v==='string';
const integer=(v:unknown)=>typeof v==='number'&&Number.isSafeInteger(v);
const base=(v:unknown):v is Record<string,unknown>=>record(v)&&str(v.id)&&str(v.state);

export function requireTaskRows<T>(rows:T):T{
 if(!Array.isArray(rows)||!rows.every(row=>base(row)&&(row.blocker===null||str(row.blocker))&&integer(row.version)))
  throw new Error('Request registry response malformed');
 return rows;
}
export function requireIntegrationRows<T>(rows:T):T{
 if(!Array.isArray(rows)||!rows.every(row=>base(row)&&(row.file_count===null||(typeof row.file_count==='number'&&Number.isInteger(row.file_count)&&row.file_count>=0&&row.file_count<=0xffffffff))&&typeof row.evidence_verified==='boolean'))
  throw new Error('Integration history response malformed');
 return rows;
}
