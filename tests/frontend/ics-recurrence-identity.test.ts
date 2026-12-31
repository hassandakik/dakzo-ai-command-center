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
test('malformed recurrence identity parameters cannot disappear or select a duplicate',()=>{
 for(const identity of ['RECURRENCE-ID;RANGE:20261202T100000Z','RECURRENCE-ID;RANGE =THISANDFUTURE:20261202T100000Z','RECURRENCE-ID; TZID=Unknown/Zone:20261202T100000','RECURRENCE-ID;VALUE=DATE-TIME;VALUE=DATE-TIME:20261202T100000Z','RECURRENCE-ID;VALUE="DATE-TIME:20261202T100000Z']){
  const r=readCalendar(wrap(...master,...override(identity,'DTSTART:20261202T120000Z')),'UTC');
  assert.equal(r.skipped,1,identity);assert.equal(r.events.length,1);assert.deepEqual(r.events[0].except,[]);assert.equal(r.events[0].moved,undefined);
 }
});
test('explicit date value types must agree with their values',()=>{
 for(const identity of ['RECURRENCE-ID;VALUE=DATE:20261202T100000Z','RECURRENCE-ID;VALUE=DATE-TIME:20261202','RECURRENCE-ID;VALUE=TEXT:20261202T100000Z']){
  const r=readCalendar(wrap(...master,...override(identity,'STATUS:CANCELLED')),'UTC');
  assert.deepEqual(r.events[0].except,[],identity);assert.equal(r.skipped,1);
 }
 const r=readCalendar(wrap(...override('DTSTART;VALUE=DATE:20261202T100000Z')),'UTC');assert.equal(r.events.length,0);assert.equal(r.skipped,1);
});
test('unknown or contradictory recurrence time zones must not move or cancel a guessed instant',()=>{
 for(const identity of ['RECURRENCE-ID;TZID=Unknown/Zone:20261202T100000','RECURRENCE-ID;TZID=Europe/Paris:20261202T100000Z','RECURRENCE-ID;TZID=:20261202T100000']){
  const r=readCalendar(wrap(...master,...override(identity,'STATUS:CANCELLED')),'UTC');assert.deepEqual(r.events[0].except,[],identity);assert.equal(r.skipped,1);
 }
 const r=readCalendar(wrap(...master,...override('RECURRENCE-ID;TZID=Unknown/Zone:20261202T100000','DTSTART:20261202T120000Z')),'UTC');
 assert.deepEqual(r.zones,['Unknown/Zone']);assert.equal(r.events.length,1);assert.equal(r.events[0].moved,undefined);
});
test('explicit supported date values and quoted known recurrence time zones are retained',()=>{
 const r=readCalendar(wrap(...master,...override('RECURRENCE-ID;VALUE=DATE-TIME;TZID="Europe/London":20261202T100000','STATUS:CANCELLED')),'UTC');assert.deepEqual(r.events[0].except,[at]);
 const date=readCalendar(wrap(...override('DTSTART;VALUE=DATE:20261202')),'UTC');assert.equal(date.events[0].all_day,true);
});

test('recurrence identities must match the series DATE or DATE-TIME type',()=>{
 const midnight=master.map(x=>x==='DTSTART:20261201T100000Z'?'DTSTART:20261201T000000Z':x);
 const day=master.map(x=>x==='DTSTART:20261201T100000Z'?'DTSTART;VALUE=DATE:20261201':x);
 for(const [series,identity] of [[midnight,'RECURRENCE-ID;VALUE=DATE:20261202'],[day,'RECURRENCE-ID:20261202T000000Z']] as const){
  for(const fields of [['STATUS:CANCELLED'],['DTSTART:20261202T120000Z','SUMMARY:Invalid move']]){
   for(const events of [[...series,...override(identity,...fields)],[...override(identity,...fields),...series]]){
    const r=readCalendar(wrap(...events),'UTC');assert.equal(r.events.length,1);assert.equal(r.skipped,1);assert.deepEqual(r.events[0].except,[]);assert.equal(r.events[0].moved,undefined);
   }
  }
 }
});
test('matching all-day identity can move an occurrence to a timed event',()=>{
 const day=master.map(x=>x==='DTSTART:20261201T100000Z'?'DTSTART;VALUE=DATE:20261201':x);
 const r=readCalendar(wrap(...day,...override('RECURRENCE-ID;VALUE=DATE:20261202','DTSTART:20261202T120000Z','SUMMARY:Moved')),'UTC');
 assert.equal(r.events.length,1);assert.equal(r.events[0].moved?.[0].at_ms,Date.parse('2026-12-02T00:00:00Z'));assert.equal(r.events[0].moved?.[0].all_day,false);assert.equal(r.skipped,0);
 assert.deepEqual(readCalendar(writeCalendar(r.events,0,'UTC'),'UTC'),r);
});
test('unknown, contradictory or wrong-type exclusions cannot hide an occurrence',()=>{
 const midnight=master.map(x=>x==='DTSTART:20261201T100000Z'?'DTSTART:20261201T000000Z':x);
 for(const exclusion of ['EXDATE;TZID=Unknown/Zone:20261202T000000','EXDATE;TZID=Europe/Paris:20261202T000000Z','EXDATE;TZID=:20261202T000000','EXDATE;VALUE=DATE:20261202','EXDATE;TZID=Unknown/Zone;TZID=UTC:20261202T000000','EXDATE;TZID:20261202T000000']){
  const r=readCalendar(wrap(...midnight.slice(0,-1),exclusion,'EXDATE:20261203T000000Z','END:VEVENT'),'UTC');assert.deepEqual(r.events[0].except,[Date.parse('2026-12-03T00:00:00Z')],exclusion);assert.equal(r.rules,1,exclusion);
 }
 const r=readCalendar(wrap(...master.slice(0,-1),'EXDATE;TZID=Unknown/Zone:20261202T100000','END:VEVENT'),'UTC');assert.deepEqual(r.zones,['Unknown/Zone']);
});
test('valid exclusion lists retain known local dates and count only lossy exclusions',()=>{
 const r=readCalendar(wrap(...master.slice(0,-1),'EXDATE;TZID=Europe/London:20261202T100000,20261203T100000,invalid','END:VEVENT'),'UTC');
 assert.deepEqual(r.events[0].except,[at,Date.parse('2026-12-03T10:00:00Z')]);assert.equal(r.rules,1);
 const day=master.map(x=>x==='DTSTART:20261201T100000Z'?'DTSTART;VALUE=DATE:20261201':x);
 const good=readCalendar(wrap(...day.slice(0,-1),'EXDATE;VALUE=DATE:20261202','END:VEVENT'),'UTC');assert.deepEqual(good.events[0].except,[Date.parse('2026-12-02T00:00:00Z')]);assert.equal(good.rules,0);
});
test('duplicate or conflicting status cannot silently cancel an occurrence',()=>{
 for(const statuses of [['STATUS:CANCELLED','STATUS:CONFIRMED'],['STATUS:CONFIRMED','STATUS:CANCELLED'],['STATUS:CANCELLED','STATUS:CANCELLED']]){
  const r=readCalendar(wrap(...master,...override('RECURRENCE-ID:20261202T100000Z',...statuses,'DTSTART:20261202T120000Z')),'UTC');assert.equal(r.events.length,1);assert.equal(r.skipped,1);assert.deepEqual(r.events[0].except,[]);assert.equal(r.events[0].moved,undefined);
 }
});

test('duplicate moved overrides preserve the original occurrence instead of creating two moves',()=>{
 const first=override('RECURRENCE-ID:20261202T100000Z','DTSTART:20261202T120000Z','SUMMARY:First');
 const second=override('RECURRENCE-ID;TZID=Europe/London:20261202T100000','DTSTART:20261202T130000Z','SUMMARY:Second');
 for(const pair of [[first,second],[second,first],[first,first]]){
  const r=readCalendar(wrap(...master,...pair.flat()),'UTC');
  assert.equal(r.events.length,1);assert.equal(r.skipped,2);assert.deepEqual(r.events[0].except,[]);assert.equal(r.events[0].moved,undefined);
 }
});
test('a move conflicting with a cancellation cannot depend on component order',()=>{
 const change=override('RECURRENCE-ID:20261202T100000Z','DTSTART:20261202T120000Z','SUMMARY:Moved');
 const cancel=override('RECURRENCE-ID:20261202T100000Z','STATUS:CANCELLED');
 for(const pair of [[change,cancel],[cancel,change]]){
  const r=readCalendar(wrap(...master,...pair.flat()),'UTC');
  assert.equal(r.events.length,1);assert.equal(r.skipped,2);assert.deepEqual(r.events[0].except,[]);assert.equal(r.events[0].moved,undefined);
 }
});
test('ambiguous detached overrides cannot produce duplicate standalone event identities',()=>{
 const a=override('RECURRENCE-ID:20261202T100000Z','DTSTART:20261202T120000Z');
 const b=override('RECURRENCE-ID:20261202T100000Z','DTSTART:20261202T130000Z');
 const r=readCalendar(wrap(...a,...b),'UTC');assert.equal(r.events.length,0);assert.equal(r.skipped,2);
});
test('duplicate cancellation components are reported without modifying the master',()=>{
 const cancel=override('RECURRENCE-ID:20261202T100000Z','STATUS:CANCELLED');
 const r=readCalendar(wrap(...master,...cancel,...cancel),'UTC');assert.equal(r.events.length,1);assert.equal(r.skipped,2);assert.deepEqual(r.events[0].except,[]);
});
test('different dates, different series and incompatible identity types do not collide',()=>{
 const a=override('RECURRENCE-ID:20261202T100000Z','DTSTART:20261202T120000Z');
 const b=override('RECURRENCE-ID:20261203T100000Z','STATUS:CANCELLED');
 const wrong=override('RECURRENCE-ID;VALUE=DATE:20261202','STATUS:CANCELLED');
 const secondMaster=master.map(x=>x==='UID:series'?'UID:other':x);
 const other=a.map(x=>x==='UID:series'?'UID:other':x);
 const r=readCalendar(wrap(...master,...secondMaster,...a,...b,...wrong,...other),'UTC');
 assert.equal(r.events.length,2);assert.equal(r.skipped,2);assert.deepEqual(r.events[0].except,[Date.parse('2026-12-03T10:00:00Z')]);assert.equal(r.events[0].moved?.length,1);assert.equal(r.events[1].moved?.length,1);
});

test('duplicate master UID groups cannot create order-dependent recurrence associations',()=>{
 const second=master.map(x=>x==='SUMMARY:Original'?'SUMMARY:Other master':x);
 const change=override('RECURRENCE-ID:20261202T100000Z','DTSTART:20261202T120000Z');
 const cancel=override('RECURRENCE-ID:20261203T100000Z','STATUS:CANCELLED');
 const unrelated=master.map(x=>x==='UID:series'?'UID:unrelated':x);
 for(const group of [[master,second,change,cancel],[cancel,change,second,master],[master,master,change,cancel]]){
  const r=readCalendar(wrap(...group.flat(),...unrelated),'UTC');
  assert.deepEqual(r.events.map(e=>e.uid),['unrelated']);assert.equal(r.skipped,4);
  assert.deepEqual(r.events[0].except,[]);assert.equal(r.events[0].moved,undefined);
 }
});
test('duplicate standalone masters are reported, not silently deduplicated',()=>{
 const a=override('DTSTART:20261201T100000Z');const b=override('DTSTART:20261202T100000Z');
 for(const pair of [[a,b],[b,a],[a,a]]){
  const r=readCalendar(wrap(...pair.flat()),'UTC');assert.equal(r.events.length,0);assert.equal(r.skipped,2);
 }
});
test('a malformed or cancelled competing master still makes its UID ambiguous',()=>{
 for(const competing of [override('DTSTART:garbage'),override('STATUS:CANCELLED')]){
  const change=override('RECURRENCE-ID:20261202T100000Z','DTSTART:20261202T120000Z');
  const r=readCalendar(wrap(...master,...competing,...change),'UTC');assert.equal(r.events.length,0);assert.equal(r.skipped,3);
 }
});
test('unique independent masters and detached occurrence imports remain supported',()=>{
 const detached=override('RECURRENCE-ID:20261202T100000Z','DTSTART:20261202T120000Z').map(x=>x==='UID:series'?'UID:detached':x);
 const r=readCalendar(wrap(...master,...detached),'UTC');assert.deepEqual(r.events.map(e=>e.uid),['series',`detached#${at}`]);assert.equal(r.skipped,0);
});

test('duplicate or malformed competing UID properties cannot cancel or move a series',()=>{
 for(const other of ['UID:unrelated','UID:series','UID;VALUE:unrelated']){
  for(const fields of [['STATUS:CANCELLED'],['DTSTART:20261202T120000Z']]){
   const r=readCalendar(wrap(...master,...override(other,'RECURRENCE-ID:20261202T100000Z',...fields)),'UTC');
   assert.equal(r.events.length,1,other);assert.equal(r.skipped,1,other);assert.deepEqual(r.events[0].except,[]);assert.equal(r.events[0].moved,undefined);
  }
 }
});
test('detached occurrence identity cannot collide with an explicit standalone UID',()=>{
 const detached=override('RECURRENCE-ID:20261202T100000Z','DTSTART:20261202T120000Z').map(x=>x==='UID:series'?'UID:detached':x);
 const standalone=override('DTSTART:20261202T140000Z','SUMMARY:Standalone').map(x=>x==='UID:series'?`UID:detached#${at}`:x);
 for(const pair of [[detached,standalone],[standalone,detached]]){
  const r=readCalendar(wrap(...pair.flat()),'UTC');assert.equal(r.events.length,1);assert.equal(r.events[0].title,'Standalone');assert.equal(r.skipped,1);
 }
});
test('derived missing-UID identities cannot receive another source UID cancellation',()=>{
 const unnamed=master.filter(x=>x!=='UID:series');
 const fallback=`${Date.parse('2026-12-01T10:00:00Z')}-Original`;
 const cancel=override('RECURRENCE-ID:20261202T100000Z','STATUS:CANCELLED').map(x=>x==='UID:series'?`UID:${fallback}`:x);
 const r=readCalendar(wrap(...unnamed,...cancel),'UTC');assert.equal(r.events.length,1);assert.deepEqual(r.events[0].except,[]);
});
test('an attached occurrence does not conflict with an unrelated explicit UID',()=>{
 const change=override('RECURRENCE-ID:20261202T100000Z','DTSTART:20261202T120000Z');
 const standalone=override('DTSTART:20261202T140000Z','SUMMARY:Standalone').map(x=>x==='UID:series'?`UID:series#${at}`:x);
 const r=readCalendar(wrap(...master,...change,...standalone),'UTC');assert.equal(r.events.length,2);assert.equal(r.events[0].moved?.length,1);assert.equal(r.skipped,0);
});
test('ambiguous generated standalone identities are rejected without overwriting an explicit event',()=>{
 const unnamed=master.filter(x=>x!=='UID:series');
 const fallback=`${Date.parse('2026-12-01T10:00:00Z')}-Original`;
 const explicit=override('DTSTART:20261202T140000Z','SUMMARY:Standalone').map(x=>x==='UID:series'?`UID:${fallback}`:x);
 const r=readCalendar(wrap(...unnamed,...unnamed,...explicit),'UTC');assert.equal(r.events.length,1);assert.equal(r.events[0].title,'Standalone');assert.equal(r.skipped,2);
 const both=readCalendar(wrap(...unnamed,...unnamed),'UTC');assert.equal(both.events.length,0);assert.equal(both.skipped,2);
});

test('replacement snapshots reject invalid event losses while file imports can remain partial',()=>{
 const input=wrap(...master,...override('RECURRENCE-ID:garbage','DTSTART:20261202T120000Z'));
 assert.equal(readCalendar(input,'UTC').events.length,1);
 assert.throws(()=>readCalendar(input,'UTC',true),/CALENDAR_FILE_REJECTED/);
});
test('replacement snapshots reject ambiguous cancellation instructions',()=>{
 const cancel=override('RECURRENCE-ID:20261202T100000Z','STATUS:CANCELLED');
 for(const input of [wrap(...master,...cancel,...cancel),wrap(...master,...override('RECURRENCE-ID;VALUE=DATE:20261202','STATUS:CANCELLED')),wrap(...master,'BEGIN:VEVENT','STATUS:CANCELLED','END:VEVENT')]){
  assert.throws(()=>readCalendar(input,'UTC',true),/CALENDAR_FILE_REJECTED/);
 }
});
test('replacement snapshots allow valid cancellations, empty calendars and count reminder losses',()=>{
 const cancelled=readCalendar(wrap(...master,...override('RECURRENCE-ID:20261202T100000Z','STATUS:CANCELLED')),'UTC',true);
 assert.deepEqual(cancelled.events[0].except,[at]);
 assert.equal(readCalendar(wrap('BEGIN:VEVENT','UID:gone','STATUS:CANCELLED','END:VEVENT'),'UTC',true).events.length,0);
 assert.equal(readCalendar(wrap(),'UTC',true).events.length,0);
 const alarm=readCalendar(wrap(...master.slice(0,-1),'BEGIN:VALARM','TRIGGER:PT5M','END:VALARM','END:VEVENT'),'UTC',true);
 assert.equal(alarm.alarms,1);assert.equal(alarm.events.length,1);
});
test('replacement snapshots reject invalid exclusion identities and ambiguous master cancellations',()=>{
 for(const input of [wrap(...master.slice(0,-1),'EXDATE:garbage','END:VEVENT'),wrap(...master,...master),wrap(...override('STATUS:CANCELLED'),...override('STATUS:CANCELLED'))]){
  assert.throws(()=>readCalendar(input,'UTC',true),/CALENDAR_FILE_REJECTED/);
 }
});
test('replacement snapshots reject the native event cap instead of silently truncating',()=>{
 const events=Array.from({length:5001},(_,i)=>['BEGIN:VEVENT',`UID:event-${i}`,'DTSTART:20261201T100000Z','END:VEVENT']).flat();
 assert.throws(()=>readCalendar(wrap(...events),'UTC',true),/CALENDAR_FILE_REJECTED/);
 assert.equal(readCalendar(wrap(...events.slice(0,-4)),'UTC',true).events.length,5000);
});

test('replacement snapshots reject cancellations that exceed the combined exclusion cap',()=>{
 const series=master.map(x=>x==='RRULE:FREQ=DAILY;COUNT=5'?'RRULE:FREQ=DAILY;COUNT=2000':x);
 const dates=Array.from({length:1000},(_,i)=>new Date(at+i*86400000).toISOString().replace(/[-:]/g,'').replace('.000',''));
 const last=new Date(at+1000*86400000).toISOString().replace(/[-:]/g,'').replace('.000','');
 const cancel=override(`RECURRENCE-ID:${last}`,'STATUS:CANCELLED');
 const input=(n:number)=>wrap(...series.slice(0,-1),`EXDATE:${dates.slice(0,n).join(',')}`,'END:VEVENT',...cancel);
 assert.equal(readCalendar(input(999),'UTC',true).events[0].except.length,1000);
 assert.throws(()=>readCalendar(input(1000),'UTC',true),/CALENDAR_FILE_REJECTED/);
 const partial=readCalendar(input(1000),'UTC');assert.equal(partial.events[0].except.length,1000);assert.equal(partial.rules,1);
});

test('replacement snapshots reject moves that exceed the attached occurrence cap',()=>{
 const series=master.map(x=>x==='RRULE:FREQ=DAILY;COUNT=5'?'RRULE:FREQ=DAILY;COUNT=2000':x);
 const stamp=(ms:number)=>new Date(ms).toISOString().replace(/[-:]/g,'').replace('.000','');
 const changes=Array.from({length:1001},(_,i)=>override(`RECURRENCE-ID:${stamp(at+i*86400000)}`,`DTSTART:${stamp(at+i*86400000+3600000)}`));
 const input=(n:number)=>wrap(...series,...changes.slice(0,n).flat());
 assert.equal(readCalendar(input(1000),'UTC',true).events[0].moved?.length,1000);
 assert.throws(()=>readCalendar(input(1001),'UTC',true),/CALENDAR_FILE_REJECTED/);
 const partial=readCalendar(input(1001),'UTC');assert.equal(partial.events[0].moved?.length,1000);assert.equal(partial.rules,1);
 assert.deepEqual(partial.events[0].except,[at+1000*86400000]);assert.equal(partial.events.length,2);
});

test('replacement snapshots cannot overwrite stored instants using guessed time zones',()=>{
 for(const fields of [['DTSTART;TZID=Unknown/Zone:20261202T100000'],['DTSTART:20261202T100000Z','DTEND;TZID=Unknown/Zone:20261202T120000']]){
  const input=wrap(...override(...fields));assert.deepEqual(readCalendar(input,'UTC').zones,['Unknown/Zone']);assert.throws(()=>readCalendar(input,'UTC',true),/CALENDAR_FILE_REJECTED/);
 }
 const known=wrap(...override('DTSTART;TZID=Europe/London:20261202T100000'));assert.equal(readCalendar(known,'UTC',true).events[0].start_ms,at);
});

test('a full exclusion list does not prevent an independently representable move',()=>{
 const series=master.map(x=>x==='RRULE:FREQ=DAILY;COUNT=5'?'RRULE:FREQ=DAILY;COUNT=2000':x);
 const stamp=(ms:number)=>new Date(ms).toISOString().replace(/[-:]/g,'').replace('.000','');
 const dates=Array.from({length:1000},(_,i)=>stamp(at+i*86400000));
 const last=at+1000*86400000;
 const input=wrap(...series.slice(0,-1),`EXDATE:${dates.join(',')}`,'END:VEVENT',...override(`RECURRENCE-ID:${stamp(last)}`,`DTSTART:${stamp(last+3600000)}`));
 const r=readCalendar(input,'UTC',true);assert.equal(r.events.length,1);assert.equal(r.events[0].except.length,1000);assert.equal(r.events[0].moved?.[0].at_ms,last);
});

test('replacement snapshots reject ambiguous or malformed core event properties',()=>{
 const fields=[['DTSTART:20261202T100000Z'],['DTEND:20261201T110000Z','DTEND:20261201T120000Z'],['DURATION:PT1H','DURATION:PT2H'],['DTEND;VALUE:20261201T110000Z'],['DURATION;VALUE:PT1H'],['STATUS;VALUE:CANCELLED'],['STATUS:UNKNOWN']];
 for(const extra of fields){
  const input=wrap(...master.slice(0,-1),...extra,'END:VEVENT');
  assert.throws(()=>readCalendar(input,'UTC',true),/CALENDAR_FILE_REJECTED/,extra.join('|'));
  assert.equal(readCalendar(input,'UTC').skipped,1,extra.join('|'));
 }
});
test('core date parameters cannot silently select a contradictory time',()=>{
 for(const start of ['DTSTART;TZID=Europe/Paris:20261201T100000Z','DTSTART;VALUE=DATE;TZID=Europe/Paris:20261201','DTSTART;TZID=:20261201T100000','DTSTART;TZID=UTC;TZID=Europe/Paris:20261201T100000','DTSTART;VALUE=DATE-TIME;VALUE=DATE:20261201T100000Z']){
  const input=wrap('BEGIN:VEVENT','UID:one',start,'END:VEVENT');
  assert.throws(()=>readCalendar(input,'UTC',true),/CALENDAR_FILE_REJECTED/,start);
  assert.equal(readCalendar(input,'UTC').skipped,1,start);
 }
 const good=wrap('BEGIN:VEVENT','UID:one','DTSTART;TZID=Europe/Paris:20261201T100000','DTEND;TZID=Europe/Paris:20261201T110000','STATUS:CONFIRMED','END:VEVENT');
 assert.equal(readCalendar(good,'UTC',true).events[0].start_ms,Date.parse('2026-12-01T09:00:00Z'));
});
test('malformed recurrence fields are counted instead of disappearing',()=>{
 const input=wrap('BEGIN:VEVENT','UID:one','DTSTART:20261201T100000Z','RRULE;VALUE:FREQ=DAILY','END:VEVENT');
 const r=readCalendar(input,'UTC');assert.equal(r.events.length,1);assert.equal(r.rules,1);
});

test('an overlong source UID cannot cancel or move a different valid prefix UID',()=>{
 const uid='u'.repeat(400),base=master.map(x=>x==='UID:series'?`UID:${uid}`:x);
 for(const fields of [['STATUS:CANCELLED'],['DTSTART:20261202T120000Z']]){
  const change=override('RECURRENCE-ID:20261202T100000Z',...fields).map(x=>x==='UID:series'?`UID:${uid}suffix`:x);
  const input=wrap(...base,...change),r=readCalendar(input,'UTC');
  assert.equal(r.skipped,1);assert.equal(r.events.length,1);assert.equal(r.events[0].uid,uid);
  assert.deepEqual(r.events[0].except,[]);assert.equal(r.events[0].moved,undefined);
  assert.throws(()=>readCalendar(input,'UTC',true),/CALENDAR_FILE_REJECTED/);
 }
});
test('unrepresentable UID bytes cannot silently replace a stored snapshot',()=>{
 for(const uid of ['é'.repeat(201),'bad\u0000id']){
  const input=wrap('BEGIN:VEVENT',`UID:${uid}`,'DTSTART:20261201T100000Z','END:VEVENT');
  assert.equal(readCalendar(input,'UTC').skipped,1);
  assert.throws(()=>readCalendar(input,'UTC',true),/CALENDAR_FILE_REJECTED/);
 }
 const uid='é'.repeat(200),input=wrap('BEGIN:VEVENT',`UID:${uid}`,'DTSTART:20261201T100000Z','END:VEVENT');
 assert.equal(readCalendar(input,'UTC',true).events[0].uid,uid);
});
test('a cancellation with a malformed supplied date cannot suppress the original occurrence',()=>{
 for(const fields of [['DTSTART:garbage'],['DTEND:garbage'],['DURATION:garbage'],['DTEND:20261202T110000Z','DURATION:PT1H']]){
  const input=wrap(...master,...override('RECURRENCE-ID:20261202T100000Z','STATUS:CANCELLED',...fields));
  assert.deepEqual(readCalendar(input,'UTC').events[0].except,[]);
  assert.throws(()=>readCalendar(input,'UTC',true),/CALENDAR_FILE_REJECTED/);
 }
 const valid=wrap(...master,...override('RECURRENCE-ID:20261202T100000Z','STATUS:CANCELLED','DTSTART:20261202T100000Z'));
 assert.deepEqual(readCalendar(valid,'UTC',true).events[0].except,[at]);
});

test('an explicitly malformed UID cannot become a generated standalone identity',()=>{
 for(const field of ['UID:','UID:   ','UID;VALUE:broken','UID;VALUE=TEXT;VALUE=TEXT:one','UID;VALUE=DATE:one','UID:\tone','UID:one\t','UID:one\u0085']){
  const input=wrap('BEGIN:VEVENT',field,'DTSTART:20261201T100000Z','END:VEVENT');
  assert.equal(readCalendar(input,'UTC').skipped,1,field);
  assert.throws(()=>readCalendar(input,'UTC',true),/CALENDAR_FILE_REJECTED/,field);
 }
 const absent=wrap('BEGIN:VEVENT','DTSTART:20261201T100000Z','END:VEVENT');
 assert.equal(readCalendar(absent,'UTC').events.length,1);
});
test('UID whitespace must not identify a different series during cancellation',()=>{
 const spaced=master.map(x=>x==='UID:series'?'UID:series ':x);
 const cancel=override('RECURRENCE-ID:20261202T100000Z','STATUS:CANCELLED');
 const r=readCalendar(wrap(...spaced,...cancel),'UTC');
 assert.equal(r.events[0].uid,'series ');assert.deepEqual(r.events[0].except,[]);
 const both=readCalendar(wrap(...master,...spaced,...cancel),'UTC',true);
 assert.deepEqual(both.events.map(e=>[e.uid,e.except]),[['series',[at]],['series ',[]]]);
});

test('feed replacement cannot treat scheduling messages as complete calendar snapshots',()=>{
 for(const method of ['REQUEST','REPLY','ADD','CANCEL','REFRESH','COUNTER','DECLINECOUNTER','X-UNKNOWN']){
  const input=wrap(`METHOD:${method}`,...master);
  assert.throws(()=>readCalendar(input,'UTC',true),/CALENDAR_FILE_REJECTED/,method);
  assert.equal(readCalendar(input,'UTC').events.length,1,method);
 }
});
test('feed replacement validates the calendar method without changing ordinary imports',()=>{
 for(const fields of [['METHOD:'],['METHOD;VALUE:PUBLISH'],['METHOD;VALUE=TEXT:PUBLISH'],['METHOD:PUBLISH','METHOD:PUBLISH'],['METHOD:PUBLISH','METHOD:CANCEL']]){
  const input=wrap(...fields,...master);
  assert.throws(()=>readCalendar(input,'UTC',true),/CALENDAR_FILE_REJECTED/,fields.join('|'));
  assert.equal(readCalendar(input,'UTC').events.length,1);
 }
 const published=wrap('METHOD:publish',...master);
 assert.deepEqual(readCalendar(published,'UTC',true),readCalendar(wrap(...master),'UTC',true));
 assert.equal(readCalendar(published+wrap('METHOD:PUBLISH',...master.map(x=>x==='UID:series'?'UID:second':x)),'UTC',true).events.length,2);
});

test('quoted multi-valued singleton date parameters cannot select only the first value',()=>{
 for(const start of ['DTSTART;TZID="UTC","Europe/Paris":20261201T100000','DTSTART;VALUE="DATE-TIME","DATE":20261201T100000Z']){
  const input=wrap('BEGIN:VEVENT','UID:one',start,'END:VEVENT');
  assert.throws(()=>readCalendar(input,'UTC',true),/CALENDAR_FILE_REJECTED/,start);
  assert.equal(readCalendar(input,'UTC').skipped,1,start);
 }
 const input=wrap('BEGIN:VEVENT','UID:one','DTSTART;TZID="Europe/Paris":20261201T100000','END:VEVENT');
 assert.equal(readCalendar(input,'UTC',true).events[0].start_ms,Date.parse('2026-12-01T09:00:00Z'));
});
test('multi-valued UID and recurrence identity parameters cannot cancel a valid occurrence',()=>{
 const invalid=override('RECURRENCE-ID;VALUE="DATE-TIME","DATE":20261202T100000Z','STATUS:CANCELLED');
 const input=wrap(...master,...invalid);
 assert.deepEqual(readCalendar(input,'UTC').events[0].except,[]);
 assert.throws(()=>readCalendar(input,'UTC',true),/CALENDAR_FILE_REJECTED/);
 const uid=wrap(...master,...override('RECURRENCE-ID:20261202T100000Z','STATUS:CANCELLED').map(x=>x==='UID:series'?'UID;VALUE="TEXT","DATE":series':x));
 assert.deepEqual(readCalendar(uid,'UTC').events[0].except,[]);
 assert.throws(()=>readCalendar(uid,'UTC',true),/CALENDAR_FILE_REJECTED/);
});

test('malformed recurrence definitions cannot replace a valid saved series with a singleton',()=>{
 for(const field of ['RRULE:','RRULE;VALUE:FREQ=DAILY','RRULE;VALUE=TEXT:FREQ=DAILY','RRULE:COUNT=5','RRULE:FREQ=DAILY;FREQ=WEEKLY','RRULE:FREQ=DAILY;COUNT=5;UNTIL=20261205T100000Z','RRULE:FREQ=DAILY;COUNT=','RRULE:FREQ=DAILY;COUNT=0','RRULE:FREQ=DAILY;INTERVAL=0']){
  const input=wrap(...master.map(x=>x.startsWith('RRULE:')?field:x));
  assert.throws(()=>readCalendar(input,'UTC',true),/CALENDAR_FILE_REJECTED/,field);
  assert.equal(readCalendar(input,'UTC').events.length,1,field);
 }
 const duplicates=wrap(...master.slice(0,-1),'RRULE:FREQ=WEEKLY;COUNT=4','END:VEVENT');
 assert.throws(()=>readCalendar(duplicates,'UTC',true),/CALENDAR_FILE_REJECTED/);
});
test('valid but unsupported recurrence remains counted without rejecting the whole feed',()=>{
 for(const rule of ['FREQ=HOURLY;COUNT=5','FREQ=DAILY;INTERVAL=401','FREQ=DAILY;BYHOUR=9']){
  const input=wrap(...master.map(x=>x.startsWith('RRULE:')?`RRULE:${rule}`:x));
  const r=readCalendar(input,'UTC',true);assert.equal(r.rules,1,rule);assert.equal(r.events.length,1,rule);
 }
 const supported=wrap(...master);assert.equal(readCalendar(supported,'UTC',true).events[0].repeat?.count,5);
});

test('malformed recurrence selectors and limits cannot replace an existing series',()=>{
 for(const rule of ['FREQ=WEEKLY;WKST=XX','FREQ=WEEKLY;BYDAY=XX','FREQ=WEEKLY;BYDAY=1TU','FREQ=MONTHLY;BYDAY=0TU','FREQ=YEARLY;BYDAY=54TU','FREQ=MONTHLY;BYMONTHDAY=1,0','FREQ=YEARLY;BYMONTH=13','FREQ=DAILY;BYHOUR=24','FREQ=MINUTELY;BYSECOND=61','FREQ=HOURLY;BYMINUTE=-1','FREQ=YEARLY;BYYEARDAY=367','FREQ=YEARLY;BYWEEKNO=0','FREQ=MONTHLY;BYSETPOS=1','FREQ=WEEKLY;BYMONTHDAY=1','FREQ=DAILY;BYYEARDAY=1','FREQ=MONTHLY;BYWEEKNO=1','FREQ=YEARLY;BYWEEKNO=1;BYDAY=1TU','FREQ=DAILY;UNTIL=20260230T100000Z','FREQ=DAILY;UNTIL=20261205']){
  const input=wrap(...master.map(x=>x.startsWith('RRULE:')?`RRULE:${rule}`:x));
  assert.throws(()=>readCalendar(input,'UTC',true),/CALENDAR_FILE_REJECTED/,rule);
  assert.equal(readCalendar(input,'UTC').events.length,1,rule);
 }
});
test('valid recurrence selectors beyond native capabilities remain counted',()=>{
 for(const rule of ['FREQ=YEARLY;BYDAY=53TU','FREQ=YEARLY;BYWEEKNO=-53;BYDAY=TU','FREQ=YEARLY;BYYEARDAY=-366','FREQ=YEARLY;BYMONTH=12;BYDAY=TU;BYSETPOS=-366','FREQ=MINUTELY;BYSECOND=60','FREQ=HOURLY;BYMINUTE=0','FREQ=DAILY;BYHOUR=0']){
  const input=wrap(...master.map(x=>x.startsWith('RRULE:')?`RRULE:${rule}`:x));
  const r=readCalendar(input,'UTC',true);assert.equal(r.rules,1,rule);assert.equal(r.events.length,1,rule);
 }
});

test('malformed explicit recurrence dates cannot replace a valid feed snapshot',()=>{
 for(const field of ['RDATE:','RDATE;VALUE:broken','RDATE:20260230T100000Z','RDATE:20261202T100000Z,','RDATE;VALUE=DATE:20261202','RDATE;VALUE=TEXT:20261202T100000Z','RDATE;TZID=Mars/Base:20261202T100000','RDATE;VALUE=PERIOD:20261202T100000Z/','RDATE;VALUE=PERIOD:20261202T100000Z/PT0S','RDATE;VALUE=PERIOD:20261202T100000Z/20261202T090000Z','RDATE;VALUE=PERIOD:20261202T100000Z/PT1H/extra']){
  const input=wrap(...master.slice(0,-1),field,'END:VEVENT');
  assert.throws(()=>readCalendar(input,'UTC',true),/CALENDAR_FILE_REJECTED/,field);
  assert.equal(readCalendar(input,'UTC').rules,1,field);
 }
});
test('valid but unsupported recurrence dates are still reported without rejecting the snapshot',()=>{
 for(const field of ['RDATE:20261202T100000Z,20261204T100000Z','RDATE;TZID=Europe/Paris:20261202T100000','RDATE;VALUE=PERIOD:20261202T100000Z/PT1H','RDATE;VALUE=PERIOD:20261202T100000Z/20261202T110000Z']){
  const input=wrap(...master.slice(0,-1),field,'END:VEVENT');
  assert.equal(readCalendar(input,'UTC',true).rules,1,field);
 }
 const allDay=wrap('BEGIN:VEVENT','UID:day','DTSTART;VALUE=DATE:20261201','RDATE;VALUE=DATE:20261202','END:VEVENT');
 assert.equal(readCalendar(allDay,'UTC',true).rules,1);
});

test('a malformed calendar envelope cannot be interpreted as an empty replacement snapshot',()=>{
 const invalid=[wrap().replace('VERSION:2.0\r\n',''),wrap().replace('VERSION:2.0','VERSION:1.0'),wrap('VERSION:2.0'),wrap('VERSION;VALUE:2.0'),wrap('VERSION;VALUE=TEXT:2.0'),wrap('not a calendar property'),wrap('BEGIN:X-EXTENSION','VERSION:2.0','END:X-EXTENSION')];
 for(const input of invalid){
  assert.equal(readCalendar(input,'UTC').events.length,0,'legacy file import');
  assert.throws(()=>readCalendar(input,'UTC',true),/CALENDAR_FILE_REJECTED/,input);
 }
 assert.throws(()=>readCalendar(wrap(...master)+invalid[0],'UTC',true),/CALENDAR_FILE_REJECTED/);
});
test('valid empty snapshots and well-formed extension fields remain supported',()=>{
 assert.equal(readCalendar(wrap('X-CUSTOM;LABEL="a:b":value'),'UTC',true).events.length,0);
 assert.equal(readCalendar(wrap(...master)+wrap(),'UTC',true).events.length,1);
});
