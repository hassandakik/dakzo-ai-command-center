import {invoke} from '@tauri-apps/api/core';
import {requestDevelopmentCancellation} from '../command-center.ts';
import {requestEmergencyStops} from '../development.ts';
import {interpretStopReceipt} from '../stop-receipt.ts';

export type StopReport={confirmed:boolean;saved:'yes'|'no'|'unknown';development:'acknowledged'|'unknown'|'unavailable'};
/** Same two native requests as the Engine room; an acknowledgement is not proof that a process exited. */
export async function emergencyStop():Promise<StopReport>{
 let saved:StopReport['saved']='unknown';
 const result=await requestEmergencyStops(async()=>{
  const receipt=interpretStopReceipt(await invoke<unknown>('supervisor_stop'));
  saved=receipt.saved;
  if(!receipt.confirmed)throw Error('Stop state unconfirmed');
 },async()=>{await requestDevelopmentCancellation(()=>invoke<{status:string;error:string|null}>('development_cancel'))});
 return {confirmed:result.controller==='acknowledged',saved,development:result.development};
}
