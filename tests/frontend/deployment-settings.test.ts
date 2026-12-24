import test from 'node:test';
import assert from 'node:assert/strict';
import {deploymentSettings,deploymentSubmission} from '../../src/app/deployment-settings.ts';

test('deployment settings preserve exact values, including whitespace and empty change sets',()=>{
 assert.deepEqual(deploymentSettings([]),{});
 assert.deepEqual(deploymentSettings([['PORT','8080'],['API_KEY',' value ']]),{PORT:'8080',API_KEY:' value '});
});

test('duplicate settings are refused, not silently overwritten even when values agree',()=>{
 assert.equal(deploymentSettings([['PORT','80'],['PORT','8080']]),null);
 assert.equal(deploymentSettings([['API_KEY','one'],['API_KEY','one']]),null);
});

test('deployment settings respect native name, byte length and row count limits',()=>{
 for(const name of ['',' port','port','1PORT','PORT\n','A'.repeat(61),'__proto__'])assert.equal(deploymentSettings([[name,'x']]),null);
 assert.equal(deploymentSettings([['PORT','']]),null);
 assert.equal(deploymentSettings([['A','é'.repeat(2001)]]),null);
 assert.deepEqual(deploymentSettings([['A','é'.repeat(2000)]]),{A:'é'.repeat(2000)});
 assert.equal(deploymentSettings(Array.from({length:21},(_,i)=>[`K${i}`,'x'] as const)),null);
 assert.equal(Object.keys(deploymentSettings(Array.from({length:20},(_,i)=>[`K${i}`,'x'] as const))!).length,20);
});

test('a pending deployment preparation cannot be submitted twice and success is terminal',async()=>{
 const gate=deploymentSubmission();let calls=0,finish!:()=>void;
 const first=gate.run(async()=>{calls++;await new Promise<void>(r=>{finish=r})});
 assert.equal(gate.busy,true);
 assert.equal(await gate.run(async()=>{calls++}),false);
 finish();assert.equal(await first,true);
 assert.equal(gate.busy,false);
 assert.equal(await gate.run(async()=>{calls++}),false);
 assert.equal(calls,1);
});

test('a rejected preparation can be retried without overlapping the original request',async()=>{
 const gate=deploymentSubmission();let calls=0;
 await assert.rejects(gate.run(async()=>{calls++;throw new Error('rejected')}),/rejected/);
 assert.equal(gate.busy,false);
 assert.equal(await gate.run(async()=>{calls++}),true);
 assert.equal(calls,2);
});
