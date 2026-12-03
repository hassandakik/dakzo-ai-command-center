import assert from 'node:assert/strict';
import test from 'node:test';
import {connectionHealth} from '../../src/command-center.ts';
import {boundedDevelopmentLogs,developmentControls,developmentPollError} from '../../src/development.ts';

test('reports connecting before the first controller observation',()=>{
 const health=connectionHealth({controllerAvailable:false,lastSuccessAt:null,controllerError:false,now:10_000});
 assert.equal(health.state,'connecting');
 assert.equal(health.current,false);
});

test('reports a recent controller observation as connected',()=>{
 const health=connectionHealth({controllerAvailable:true,lastSuccessAt:8_500,controllerError:false,now:10_000});
 assert.equal(health.state,'connected');
 assert.equal(health.current,true);
 assert.equal(health.ageMs,1_500);
});

test('marks an old observation stale so command controls fail closed',()=>{
 const health=connectionHealth({controllerAvailable:true,lastSuccessAt:6_999,controllerError:false,now:10_000,staleAfterMs:3_000});
 assert.equal(health.state,'stale');
 assert.equal(health.current,false);
 assert.equal(health.ageMs,3_001);
});

test('reports a rejected controller poll as unavailable',()=>{
 const health=connectionHealth({controllerAvailable:false,lastSuccessAt:9_900,controllerError:true,now:10_000});
 assert.equal(health.state,'unavailable');
 assert.equal(health.current,false);
});

test('does not treat a backwards wall clock adjustment as stale',()=>{
 const health=connectionHealth({controllerAvailable:true,lastSuccessAt:10_100,controllerError:false,now:10_000});
 assert.equal(health.state,'connected');
 assert.equal(health.ageMs,0);
});

test('development start requires a prepared authorization and meaningful objective',()=>{
 assert.deepEqual(developmentControls('READY',false,'Implement the feature'),{canStart:false,canCancel:false,canRecover:false});
 assert.deepEqual(developmentControls('READY',true,'   '),{canStart:false,canCancel:false,canRecover:false});
 assert.deepEqual(developmentControls('READY',true,'Implement the feature'),{canStart:true,canCancel:false,canRecover:false});
});

test('active development can only be cancelled',()=>{
 for(const status of ['COPYING','BASELINE_TEST','PLANNING','IMPLEMENTING','TESTING','DIAGNOSING','REPAIRING','VERIFYING']){
  assert.deepEqual(developmentControls(status,true,'objective'),{canStart:false,canCancel:true,canRecover:false});
 }
});

test('failed and cancelled development runs recover into a fresh run',()=>{
 assert.deepEqual(developmentControls('FAILED',true,'objective'),{canStart:false,canCancel:false,canRecover:true});
 assert.deepEqual(developmentControls('CANCELLED',true,'objective'),{canStart:false,canCancel:false,canRecover:true});
 assert.deepEqual(developmentControls('COMPLETED',true,'objective'),{canStart:false,canCancel:false,canRecover:false});
});

test('development logs retain only the newest bounded entries',()=>{
 assert.deepEqual(boundedDevelopmentLogs(['one','two','three','four'],3),['two','three','four']);
 assert.deepEqual(boundedDevelopmentLogs(['one'],0),[]);
});

test('successful status polling preserves action errors but clears a recovered poll error',()=>{
 const unavailable=developmentPollError('',false);
 assert.match(unavailable,/status is unavailable/i);
 assert.equal(developmentPollError('Project preparation was rejected.',true),'Project preparation was rejected.');
 assert.equal(developmentPollError(unavailable,true),'');
});
