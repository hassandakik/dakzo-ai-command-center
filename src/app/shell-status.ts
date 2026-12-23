import {conversationLoader} from './conversation-load.ts';

type Observation={blocked:string|null;unread:number;quiet?:boolean};
export type LocalStop='pending'|'confirmed'|null;

// A local stop request is not proof of controller acknowledgement. Never let an
// ordinary status response clear it, even if a previously dispatched read returns late.
export function shellBlocked(observed:string|null,local:LocalStop):string|null{
 if(local==='confirmed'||observed==='EMERGENCY_STOP_LATCHED')return 'EMERGENCY_STOP_LATCHED';
 return local==='pending'?(observed??'STATUS_UNAVAILABLE'):observed;
}

export function shellStatusPoll<S extends Observation,N extends {read:number}>(
 read:()=>Promise<S>,notices:()=>Promise<N[]>,apply:(value:S)=>void,unavailable:()=>void,
 quiet:()=>boolean,notify:(notice:N)=>void){
 let live=true,unread=-1;
 const loader=conversationLoader(async()=>{
  const s=await read();
  if(!live)return;
  apply(s);
  const previous=unread;
  unread=s.unread;
  if(previous<0||s.unread<=previous||quiet()||s.quiet)return;
  // Notice delivery is best effort, not a controller health observation.
  let news:N[];
  try{news=(await notices()).slice(0,s.unread-previous).filter(n=>!n.read)}catch{return}
  if(!live||quiet())return;
  for(const n of news.reverse()){if(!live||quiet())return;notify(n)}
 },()=>{},unavailable);
 return {poll:loader.load,close(){live=false;loader.close()}};
}
