import {conversationLoader} from './conversation-load.ts';

type Observation={blocked:string|null;unread:number;quiet?:boolean};
export type LocalStop='pending'|'confirmed'|null;

// A local stop request is not proof of controller acknowledgement. Never let an
// ordinary status response clear it, even if a previously dispatched read returns late.
export function shellBlocked(observed:string|null,local:LocalStop):string|null{
 if(local==='confirmed'||observed==='EMERGENCY_STOP_LATCHED')return 'EMERGENCY_STOP_LATCHED';
 return local==='pending'?(observed??'STATUS_UNAVAILABLE'):observed;
}

export function shellStatusPoll<S extends Observation,N extends {id:number;read:number}>(
 read:()=>Promise<S>,notices:()=>Promise<N[]>,apply:(value:S)=>void,unavailable:()=>void,
 quiet:()=>boolean,notify:(notice:N)=>void){
 let live=true,unread=-1,pending=0,noticeEpoch=0,observedQuiet=false;
 const delivered=new Set<number>();
 const suppressed=()=>!live||quiet()||observedQuiet;
 // Notice delivery is best effort. A stalled notice RPC must never hold the
 // status queue. Keep at most one in-flight notice read and one pending batch.
 const noticeLoader=conversationLoader(async()=>{
  const count=pending,epoch=noticeEpoch;
  pending=0;
  if(!count||suppressed())return;
  const news=await notices();
  if(suppressed()||epoch!==noticeEpoch)return;
  const selected=new Map<number,N>();
  for(const n of news){
   if(!n.read&&!delivered.has(n.id)&&!selected.has(n.id))selected.set(n.id,n);
   if(selected.size>=count)break;
  }
  for(const n of [...selected.values()].reverse()){
   if(suppressed()||epoch!==noticeEpoch)return;
   delivered.add(n.id);
   if(delivered.size>256)delivered.delete(delivered.values().next().value!);
   notify(n);
  }
 },()=>{},()=>{});
 const loader=conversationLoader(read,s=>{
  if(!live)return;
  apply(s);
  const previous=unread;
  unread=s.unread;
  observedQuiet=!!s.quiet;
  if(suppressed()||unread===0){pending=0;noticeEpoch++;return}
  pending=Math.min(pending,unread);
  if(previous<0||unread<=previous)return;
  pending=Math.min(unread,pending+unread-previous);
  void noticeLoader.load();
 },unavailable);
 return {poll:loader.load,close(){live=false;pending=0;loader.close();noticeLoader.close()}};
}
