/** Serialize criterion edits and never close an editor that did not initiate the write. */
export function criteriaWriter(){
 let generation=0,active=0,pending=false,notify:((busy:boolean)=>void)|undefined;
 return {
  get busy(){return pending},
  mount(busy:(value:boolean)=>void){
   const at=++generation;active=at;notify=busy;busy(pending);
   return ()=>{if(active===at){active=0;notify=undefined}};
  },
  async run(write:()=>Promise<boolean>,saved:()=>void,settled?:()=>void):Promise<boolean>{
   if(!active||pending)return false;
   const at=active;pending=true;notify?.(true);
   let ok=false;
   try{ok=await write();return ok}finally{
    pending=false;notify?.(false);
    if(active===at){if(ok)saved();settled?.()}
   }
  }
 };
}

/** A saved ID must identify exactly one point. Empty IDs are allowed only
 * in a draft, where the native writer assigns fresh ones. */
export function validCriterionIds(all:readonly {id:string}[],draft=false):boolean{
 const seen=new Set<string>();
 if(!Array.isArray(all))return false;
 for(const point of all){
  if(!point||typeof point!=='object')return false;
  const {id}=point;
  if(draft&&id==='')continue;
  if(typeof id!=='string'||!id||id==='tests'||new TextEncoder().encode(id).length>40||seen.has(id))return false;
  seen.add(id);
 }
 return true;
}
type CriterionState='met'|'open'|'failed';
type VerdictState='done'|'open'|'failed';
type EvidencePoint={id:string;text:string;proof:string;path:string;state:CriterionState;by:string;why:string;note:string|null};
type IdentityVerdict={own:boolean;state:VerdictState;criteria:readonly EvidencePoint[]};
const proofs=new Set(['owner','tests','report','file','review']);
/** The native implicit test point alone may use the reserved ID. Also guard the
 * record shape before the verdict UI reads or offers to confirm a point. */
export function validVerdictIds(v:IdentityVerdict):boolean{
 if(!v||!Array.isArray(v.criteria)||!v.criteria.length||!['done','open','failed'].includes(v.state))return false;
 for(const c of v.criteria){
  if(!c||typeof c!=='object'||typeof c.text!=='string'||typeof c.path!=='string'||!proofs.has(c.proof)||!['met','open','failed'].includes(c.state)||typeof c.by!=='string'||typeof c.why!=='string'||c.note!==null&&typeof c.note!=='string')return false;
  if((c.proof==='report'||c.proof==='file')!==!!c.path.trim())return false;
 }
 const [c]=v.criteria;
 if(v.own===false)return v.criteria.length===1&&c.id==='tests'&&c.text===''&&c.proof==='tests'&&c.path==='';
 return v.own===true&&v.criteria.every(c=>!!c.text.trim())&&validCriterionIds(v.criteria);
}
/** A native met point names the proof actually used. Owner confirmation of a
 * different kind of proof requires a recorded reason; never infer it. */
function metEvidence(c:EvidencePoint):boolean{
 if(c.state!=='met'||c.why!=='')return false;
 if(c.by==='owner')return typeof c.note==='string'&&(c.proof==='owner'||!!c.note.trim());
 return c.by===c.proof&&c.note===null;
}
/** Do not advertise completion from ambiguous or inconsistent evidence. */
export function criterionVerdictState(v:IdentityVerdict):VerdictState{
 if(v?.state==='failed'||Array.isArray(v?.criteria)&&v.criteria.some(c=>c?.state==='failed'))return 'failed';
 if(!validVerdictIds(v)||v.criteria.some(c=>!metEvidence(c)))return 'open';
 return v.state==='done'?'done':'open';
}
