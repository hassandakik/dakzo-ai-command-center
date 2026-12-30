import test from 'node:test';
import assert from 'node:assert/strict';
import {readCalendar,writeCalendar} from '../../src/app/ics.ts';

const wrap=(...lines:string[])=>['BEGIN:VCALENDAR','VERSION:2.0',...lines,'END:VCALENDAR',''].join('\r\n');
const master=['BEGIN:VEVENT','UID:series','DTSTART:20261201T100000Z','SUMMARY:Original','RRULE:FREQ=DAILY;COUNT=5','END:VEVENT'];
const override=(...fields:string[])=>['BEGIN:VEVENT','UID:series',...fields,'END:VEVENT'];
const at=Date.parse('2026-12-02T10:00:00Z');

test('an invalid explicit recurrence identity cannot become a second series master',()=>{
 for(const identity of ['RECURRENCE-ID:garbage','RECURRENCE-ID:20260230T100000Z','RECURRENCE-ID:']){
  const r=readCalendar(wrap(...master,...override(identity,'DTSTART:20261202T120000Z','SUMMARY:Broken override')),'UTC');
  assert.equal(r.skipped,1,identity);assert.equal(r.events.length,1,identity);assert.equal(r.events[0].title,'Original');assert.equal(r.events[0].repeat?.count,5);assert.deepEqual(r.events[0].except,[]);
 }
});
test('duplicate recurrence identities cannot silently select the first',()=>{
 const r=readCalendar(wrap(...master,...override('RECURRENCE-ID:20261202T100000Z','RECURRENCE-ID:20261203T100000Z','DTSTART:20261202T120000Z')),'UTC');
 assert.equal(r.skipped,1);assert.equal(r.events.length,1);assert.equal(r.events[0].moved,undefined);assert.deepEqual(r.events[0].except,[]);
});
test('a recurrence range is not representable as one moved occurrence',()=>{
 const r=readCalendar(wrap(...master,...override('RECURRENCE-ID;RANGE=THISANDFUTURE:20261202T100000Z','DTSTART:20261202T120000Z')),'UTC');
 assert.equal(r.skipped,1);assert.equal(r.events.length,1);assert.equal(r.events[0].moved,undefined);assert.deepEqual(r.events[0].except,[]);
});
test('a malformed noncancelled override cannot silently cancel its original occurrence',()=>{
 for(const fields of [[],['DTSTART:garbage']]){
  const r=readCalendar(wrap(...master,...override('RECURRENCE-ID:20261202T100000Z',...fields)),'UTC');
  assert.equal(r.skipped,1);assert.equal(r.events.length,1);assert.deepEqual(r.events[0].except,[]);
 }
});
test('explicit cancellation without a start and valid moved dates remain supported',()=>{
 const cancelled=readCalendar(wrap(...master,...override('RECURRENCE-ID:20261202T100000Z','STATUS:CANCELLED')),'UTC');
 assert.deepEqual(cancelled.events[0].except,[at]);assert.equal(cancelled.skipped,1);
 const moved=readCalendar(wrap(...master,...override('RECURRENCE-ID:20261202T100000Z','DTSTART:20261202T120000Z','SUMMARY:Moved')),'UTC');
 assert.equal(moved.events.length,1);assert.equal(moved.events[0].moved?.[0].at_ms,at);assert.equal(moved.events[0].moved?.[0].title,'Moved');assert.equal(moved.skipped,0);
 assert.deepEqual(readCalendar(writeCalendar(moved.events,0,'UTC'),'UTC'),moved);
});
