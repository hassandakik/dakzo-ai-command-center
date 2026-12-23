import test from 'node:test';
import assert from 'node:assert/strict';
import {deploymentSettings} from '../../src/app/deployment-settings.ts';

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
