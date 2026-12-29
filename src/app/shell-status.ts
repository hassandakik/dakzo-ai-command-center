import {conversationLoader} from './conversation-load.ts';
import {observationNow} from '../status-poll.ts';

type Observation={blocked:string|null;active:string[];unread:number;quiet?:boolean;waiting?:string|null};

// IPC type annotations do not validate the returned JSON. Only an explicit
// null denotes no denial; an absent or malformed field is not a healthy read.
function validObservation(value:unknown):value is Observation{
 if(typeof value!=='object'||value===null||!('blocked' in value)||!('active' in value)||!('unread' in value))return false;
 const {blocked,active,unread}=value;
 return (blocked===null||typeof blocked==='string'&&!!blocked.trim())&&
  Array.isArray(active)&&active.every(id=>typeof id==='string'&&!!id.trim())&&
  typeof unread==='number'&&Number.isSafeInteger(unread)&&unread>=0&&
  (!('quiet' in value)||value.quiet===undefined||typeof value.quiet==='boolean')&&
  (!('waiting' in value)||value.waiting===undefined||value.waiting===null||typeof value.waiting==='string');
}
export type LocalStop='pending'|'confirmed'|null;

// A local stop request is not proof of controller acknowledgement. Never let an
// ordinary status response clear it, even if a previously dispatched read returns late.
export function shellBlocked(observed:string|null,local:LocalStop):string|null{
 if(local==='confirmed'||observed==='EMERGENCY_STOP_LATCHED')return 'EMERGENCY_STOP_LATCHED';
 return local==='pending'?(observed??'STATUS_UNAVAILABLE'):observed;
}

export function shellStatusPoll<S extends Observation,N extends {id:number;read:number}>(
 read:()=>Promise<S>,notices:()=>Promise<N[]>,apply:(value:S,deadline:number)=>void,unavailable:()=>void,
 quiet:()=>boolean,notify:(notice:N)=>void,clock:()=>number=observationNow){
 let live=true,unread=-1,pending=0,noticeEpoch=0,observedQuiet=false;
 // Freshness is measured from dispatch, never from the time IPC returns.
 const maxAge=3000;
 let observedAt:number|undefined,expiry:ReturnType<typeof setTimeout>|undefined;
 const clearExpiry=()=>{clearTimeout(expiry);expiry=undefined;observedAt=undefined};
 const deny=()=>{
  clearExpiry();pending=0;noticeEpoch++;
  if(live)unavailable();
 };
 const checkExpiry=()=>{
  if(!live||observedAt===undefined)return;
  const age=clock()-observedAt;
  if(!Number.isFinite(age)||age<0||age>=maxAge){deny();return}
  clearTimeout(expiry);
  expiry=setTimeout(checkExpiry,Math.ceil(maxAge-age));
 };
 const delivered=new Set<number>();
 const suppressed=()=>!live||quiet()||observedQuiet;
 // Notice delivery is best effort. A stalled notice RPC must never hold the
 // status queue. Keep at most one in-flight notice read and one pending batch.
 const noticeLoader=conversationLoader(async()=>{
  checkExpiry();
  const count=pending,epoch=noticeEpoch;
  pending=0;
  if(!count||suppressed())return;
  const news=await notices();
  checkExpiry();
  if(suppressed()||epoch!==noticeEpoch)return;
  const selected=new Map<number,N>();
  for(const n of news){
   if(!n.read&&!delivered.has(n.id)&&!selected.has(n.id))selected.set(n.id,n);
   if(selected.size>=count)break;
  }
  for(const n of [...selected.values()].reverse()){
   checkExpiry();
   if(suppressed()||epoch!==noticeEpoch)return;
   delivered.add(n.id);
   if(delivered.size>256)delivered.delete(delivered.values().next().value!);
   notify(n);
  }
 },()=>{},()=>{});
 const loader=conversationLoader(async()=>{
  const dispatchedAt=clock();
  if(!Number.isFinite(dispatchedAt))throw Error('STATUS_UNAVAILABLE');
  return {s:await read(),dispatchedAt};
 },({s,dispatchedAt})=>{
  if(!live)return;
  const age=clock()-dispatchedAt;
  if(!Number.isFinite(age)||age<0||age>=maxAge||!validObservation(s)){deny();return}
  // A timer delayed by sleep must not let a fresh reply revive an old notice batch.
  checkExpiry();
  clearExpiry();observedAt=dispatchedAt;
  expiry=setTimeout(checkExpiry,Math.ceil(maxAge-age));
  apply(s,dispatchedAt+maxAge);
  const previous=unread;
  unread=s.unread;
  observedQuiet=!!s.quiet;
  if(suppressed()||unread===0){pending=0;noticeEpoch++;return}
  pending=Math.min(pending,unread);
  if(previous<0||unread<=previous)return;
  pending=Math.min(unread,pending+unread-previous);
  void noticeLoader.load();
 },deny);
 return {poll(){checkExpiry();return loader.load()},close(){live=false;clearExpiry();pending=0;loader.close();noticeLoader.close()}};
}
