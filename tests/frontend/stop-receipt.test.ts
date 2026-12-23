import assert from 'node:assert/strict';
import test from 'node:test';
import {interpretStopReceipt} from '../../src/stop-receipt.ts';

const stopped={stop_state:'EMERGENCY_STOPPED',stop_latched:true,dispatch_allowed:false};
const unknown={confirmed:false,storage:'unknown',saved:'unknown'};
test('exact native receipts distinguish persisted storage from controller acknowledgement',()=>{
 for(const storage of ['both','journal'])assert.deepEqual(interpretStopReceipt({saved:storage,status:stopped}),{confirmed:true,storage,saved:'yes'});
 assert.deepEqual(interpretStopReceipt({saved:'marker',status:null}),{confirmed:false,storage:'marker',saved:'yes'});
 assert.deepEqual(interpretStopReceipt({saved:'none',status:null}),{confirmed:false,storage:'none',saved:'no'});
});
test('malformed and contradictory receipts cannot claim acknowledgement or persistence',()=>{
 for(const receipt of [null,undefined,{},'both',{saved:'future',status:stopped},{saved:'journal',status:null},{saved:'both',status:null},{saved:'marker',status:stopped},{saved:'none',status:stopped},{saved:'marker'},{saved:'both',status:{...stopped,stop_state:'STARTUP_DENY'}},{saved:'journal',status:{...stopped,dispatch_allowed:true}},{saved:'both',status:{...stopped,stop_latched:1}},{saved:'journal',status:{...stopped,dispatch_allowed:0}}])assert.deepEqual(interpretStopReceipt(receipt),unknown);
});
