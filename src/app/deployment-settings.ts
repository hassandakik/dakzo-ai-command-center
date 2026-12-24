/** Build the exact deployment settings; never silently discard a duplicate row. */
export function deploymentSettings(rows:readonly (readonly [string,string])[]):Record<string,string>|null{
 if(rows.length>20)return null;
 const seen=new Set<string>();
 for(const [name,value] of rows){
  if(!/^[A-Z_][A-Z0-9_]{0,59}$/.test(name)||!value||new TextEncoder().encode(value).length>4000||seen.has(name))return null;
  seen.add(name);
 }
 return Object.fromEntries(rows);
}

/** One request per dialog, even before React has rendered the disabled button. */
export function deploymentSubmission(){
 let pending=false,completed=false;
 return {
  get busy(){return pending},
  async run(prepare:()=>Promise<void>):Promise<boolean>{
   if(pending||completed)return false;
   pending=true;
   try{await prepare();completed=true;return true}finally{pending=false}
  }
 };
}
