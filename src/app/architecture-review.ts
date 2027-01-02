/** Owner review notes belong to the exact delivery state that was opened. */
export type ReviewSnapshot={commit:string|null;seal:string;problem:string|null;gates:{id:string;state:string}[];review:{notes:Record<string,string>}|null};
export function sameReviewSnapshot(open:ReviewSnapshot,current:ReviewSnapshot):boolean{
 return !!open.commit&&!!open.seal&&!open.problem&&!current.problem&&open.commit===current.commit&&open.seal===current.seal;
}
export function architectureNotes(s:ReviewSnapshot):Record<string,string>{
 const gate=s.gates.find(g=>g.id==='architecture');
 return !s.problem&&!!s.commit&&(gate?.state==='ok'||gate?.state==='failed')?{...s.review?.notes}:{};
}
export function architectureReviewSession(open:ReviewSnapshot){
 let closed=false,busy=false;
 return {
  close(){closed=true},
  async submit(read:()=>Promise<ReviewSnapshot>,write:()=>Promise<boolean>):Promise<boolean>{
   if(closed||busy)return false;
   busy=true;
   try{
    const current=await read();
    if(closed)return false;
    if(!sameReviewSnapshot(open,current))throw Object.assign(new Error('DELIVERY_CHANGED'),{code:'DELIVERY_CHANGED'});
    const saved=await write();
    // Consume this dialog after success, even before React unmounts it.
    if(saved)closed=true;
    return saved;
   }finally{busy=false}
  }
 };
}
