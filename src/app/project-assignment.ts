// An existing conversation's project is known only from native readback.
// One mutation at a time prevents project changes racing local send/retry.
export function createProjectAssignment(){
 let project:string|undefined,busy=false;
 const listeners=new Set<()=>void>();
 const notify=()=>{for(const listener of [...listeners])listener()};
 return {
  getBusy:()=>busy,
  subscribe(listener:()=>void){listeners.add(listener);return()=>{listeners.delete(listener)}},
  observe(value:string|null){project=value??''},
  invalidate(){project=undefined},
  matches(value:string){return project===value},
  async run<T>(work:()=>Promise<T>):Promise<T|undefined>{
   if(busy)return undefined;
   busy=true;notify();
   try{return await work()}finally{busy=false;notify()}
  },
 };
}
