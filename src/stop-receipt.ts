/** Interpret only the exact native stop receipt protocol. A receipt is not proof of worker exit. */
export type StopStorage='both'|'marker'|'journal'|'none'|'unknown';
export type StopReceiptSummary={confirmed:boolean;storage:StopStorage;saved:'yes'|'no'|'unknown'};
export function interpretStopReceipt(receipt:unknown):StopReceiptSummary{
 const unknown:StopReceiptSummary={confirmed:false,storage:'unknown',saved:'unknown'};
 if(typeof receipt!=='object'||receipt===null||!('saved' in receipt)||!('status' in receipt))return unknown;
 const {saved:storage,status}=receipt;
 const confirmed=typeof status==='object'&&status!==null&&'stop_state' in status&&'stop_latched' in status&&'dispatch_allowed' in status&&status.stop_state==='EMERGENCY_STOPPED'&&status.stop_latched===true&&status.dispatch_allowed===false;
 if((storage==='both'||storage==='journal')&&confirmed)return {confirmed:true,storage,saved:'yes'};
 if(storage==='marker'&&status===null)return {confirmed:false,storage,saved:'yes'};
 if(storage==='none'&&status===null)return {confirmed:false,storage,saved:'no'};
 return unknown;
}
