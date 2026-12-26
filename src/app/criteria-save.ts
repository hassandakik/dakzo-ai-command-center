/** Serialize criterion edits and never close an editor that did not initiate the write. */
export function criteriaWriter(){
 let generation=0,active=0,pending=false,notify:((busy:boolean)=>void)|undefined;
 return {
  get busy(){return pending},
  mount(busy:(value:boolean)=>void){
   const at=++generation;active=at;notify=busy;busy(pending);
   return ()=>{if(active===at){active=0;notify=undefined}};
  },
  async run(write:()=>Promise<boolean>,saved:()=>void):Promise<boolean>{
   if(!active||pending)return false;
   const at=active;pending=true;notify?.(true);
   let ok=false;
   try{ok=await write();return ok}finally{
    pending=false;notify?.(false);
    if(ok&&active===at)saved();
   }
  }
 };
}

/** A saved ID must identify exactly one point. Empty IDs are allowed only
 * in a draft, where the native writer assigns fresh ones. */
export function validCriterionIds(all:readonly {id:string}[],draft=false):boolean{
 const seen=new Set<string>();
 for(const {id} of all){
  if(draft&&id==='')continue;
  if(typeof id!=='string'||!id||id==='tests'||new TextEncoder().encode(id).length>40||seen.has(id))return false;
  seen.add(id);
 }
 return true;
}
type CriterionState='met'|'open'|'failed';
type VerdictState='done'|'open'|'failed';
type IdentityVerdict={own:boolean;state:VerdictState;criteria:readonly {id:string;text:string;proof:string;path:string;state:CriterionState}[]};
/** The native implicit test point alone may use the reserved ID. */
export function validVerdictIds(v:IdentityVerdict):boolean{
 const [c]=v.criteria;
 if(v.own===false)return v.criteria.length===1&&c.id==='tests'&&c.text===''&&c.proof==='tests'&&c.path==='';
 return v.own===true&&v.criteria.length>0&&validCriterionIds(v.criteria);
}
/** Do not advertise completion from ambiguous or inconsistent evidence. */
export function criterionVerdictState(v:IdentityVerdict):VerdictState{
 if(v.state==='failed'||v.criteria.some(c=>c.state==='failed'))return 'failed';
 if(!validVerdictIds(v)||v.criteria.some(c=>c.state!=='met'))return 'open';
 return v.state;
}
