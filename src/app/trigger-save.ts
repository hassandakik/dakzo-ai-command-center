/** A trigger create has no ID yet; repeated submissions must not create duplicates. */
export function triggerWriter(){
 let busy=false;
 return {
  get busy(){return busy},
  async run(write:()=>Promise<void>):Promise<boolean>{
   if(busy)return false;
   busy=true;
   try{await write();return true}finally{busy=false}
  }
 };
}
/** A row toggle or an older submission must not discard a newer editor draft. */
export function afterTriggerSave<T>(current:T|null,saved:T,editor:boolean):T|null{
 return editor&&current===saved?null:current;
}
