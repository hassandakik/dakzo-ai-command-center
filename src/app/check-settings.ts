export type CheckSettings={every:number;online:boolean;max_lines:number};

// A closed view cannot cancel an IPC write already dispatched. Keep its
// reservation until settlement so a remount of the same project reads afterward.
const projectWrites=new Map<string|symbol,Promise<void>>();
// Keep a revision only while a display read is active, so a completed write
// cannot disappear from the queue unnoticed by an older IPC response.
const projectReads=new Map<string|symbol,{revision:number;count:number}>();

// The native save operation replaces all three fields. Read the current settings
// before changing one field, and never dispatch a write for a closed view.
export function checkSettingsSession(read:()=>Promise<CheckSettings>,write:(settings:CheckSettings)=>Promise<unknown>,scope:string|symbol=Symbol()){
 let closed=false,busy=false;
 return {
  async change(patch:Partial<CheckSettings>):Promise<boolean>{
   if(closed||busy)return false;
   busy=true;
   const prior=projectWrites.get(scope);
   let release!:()=>void;
   const reservation=new Promise<void>(resolve=>{release=resolve});
   projectWrites.set(scope,reservation);
   const readers=projectReads.get(scope);
   if(readers)readers.revision++;
   try{
    if(prior)await prior;
    if(closed)return false;
    const current=await read();
    if(closed)return false;
    await write({every:current.every,online:current.online,max_lines:current.max_lines,...patch});
    return !closed;
   }catch(error){if(!closed)throw error;return false}
   finally{
    busy=false;
    if(projectWrites.get(scope)===reservation)projectWrites.delete(scope);
    release();
   }
  },
  get busy(){return busy},
  get closed(){return closed},
  close(){closed=true},
 };
}

// A remounted or reloaded view must not display a snapshot from before a
// previous settings write. Follow reservations added while waiting, too.
export async function readCheckSettings<T>(scope:string|symbol,read:()=>Promise<T>):Promise<T>{
 const readers=projectReads.get(scope)??{revision:0,count:0};
 projectReads.set(scope,readers);readers.count++;
 try{
  for(;;){
   let pending:Promise<void>|undefined;
   while((pending=projectWrites.get(scope)))await pending;
   const revision=readers.revision;
   try{
    const value=await read();
    if(revision===readers.revision)return value;
   }catch(error){if(revision===readers.revision)throw error}
  }
 }finally{if(--readers.count===0)projectReads.delete(scope)}
}

export function checkShowsNoFindings(s:{checked_ms:number|null;findings:readonly unknown[];error:string|null;online_error:string|null;running:boolean},state:{loading:boolean;error:string},busy:boolean,hidden:boolean){
 return !!s.checked_ms&&!s.findings.length&&!s.error&&!s.online_error&&!s.running&&!state.loading&&!state.error&&!busy&&!hidden;
}

export type PracticeFixState={git:boolean;branch:string;head:string;protected:boolean;fix:{id:string;files:readonly string[]}|null};
// Confirmation is for the branch, revision and exact fix displayed, not a later
// snapshot. A closed view must not dispatch a newly authorized IPC operation.
export async function confirmPracticeFix(shown:PracticeFixState,confirm:()=>Promise<boolean>,read:()=>Promise<PracticeFixState>,live:()=>boolean):Promise<boolean>{
 if(!live())return false;
 const fix=shown.fix;
 if(!shown.git||shown.protected||!shown.branch||!shown.head||!fix||!fix.id||!fix.files.length)throw Error('CI_OUTDATED');
 const {branch,head}=shown,{id,files}=fix,paths=[...files];
 if(!await confirm()||!live())return false;
 const current=await read();
 if(!live())return false;
 if(!current.git||current.protected||current.branch!==branch||current.head!==head||current.fix?.id!==id||
  current.fix.files.length!==paths.length||current.fix.files.some((path,i)=>path!==paths[i]))throw Error('CI_OUTDATED');
 return true;
}
