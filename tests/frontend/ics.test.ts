import test from 'node:test';
import assert from 'node:assert/strict';
import {choices,moment,readCalendar,writeCalendar} from '../../src/app/ics.ts';

const wrap=(...lines:string[])=>['BEGIN:VCALENDAR','VERSION:2.0',...lines,'END:VCALENDAR',''].join('\r\n');
const iso=(ms:number)=>new Date(ms).toISOString();
test('a calendar file of another program is read with its zones, texts and exceptions',()=>{
 const r=readCalendar(wrap('BEGIN:VTIMEZONE','TZID:W. Europe Standard Time','BEGIN:STANDARD','DTSTART:16010101T030000','RRULE:FREQ=YEARLY;BYDAY=-1SU;BYMONTH=10','END:STANDARD','END:VTIMEZONE',
  'BEGIN:VEVENT','UID:a','DTSTART;TZID="W. Europe Standard Time":20260706T090000','DTEND;TZID=W. Europe Standard Time:20260706T100000','SUMMARY:Team\\, weekly','DESCRIPTION:One\\ntwo thr',' ee','RRULE:FREQ=WEEKLY;BYDAY=MO,WE;COUNT=5','EXDATE;TZID=W. Europe Standard Time:20260708T090000','BEGIN:VALARM','TRIGGER:-PT15M','DESCRIPTION:not the note','END:VALARM','END:VEVENT',
  'BEGIN:VEVENT','UID:a','RECURRENCE-ID;TZID=W. Europe Standard Time:20260713T090000','DTSTART;TZID=W. Europe Standard Time:20260713T140000','DURATION:PT30M','SUMMARY:Team moved','END:VEVENT',
  'BEGIN:VEVENT','UID:b','DTSTART;VALUE=DATE:20261224','SUMMARY:Holiday','END:VEVENT',
  'BEGIN:VEVENT','UID:c','DTSTART;TZID=Mars/Base:20260101T100000','RRULE:FREQ=MONTHLY;BYDAY=2TU','SUMMARY:Odd','END:VEVENT',
  'BEGIN:VEVENT','UID:d','DTSTART:20260101T100000Z','STATUS:CANCELLED','SUMMARY:Gone','END:VEVENT'),'Europe/Berlin');
 // The changed date belongs to its series.
 const [a,b,c]=r.events,moved=a.moved![0];
 assert.equal(r.events.length,3);
 assert.deepEqual([a.title,a.note,iso(a.start_ms),a.end_ms-a.start_ms,a.remind,a.repeat],['Team, weekly','One\ntwo three','2026-07-06T07:00:00.000Z',3_600_000,15,{every:'week',interval:1,count:5,until_ms:null,days:[0,2]}]);
 assert.deepEqual([a.except.map(iso),iso(moved.at_ms),moved.title],[['2026-07-08T07:00:00.000Z'],'2026-07-13T07:00:00.000Z','Team moved']);
 const again=readCalendar(writeCalendar(r.events,0,'Europe/Berlin'),'Europe/Berlin').events[0];
 assert.deepEqual([again.moved,again.except],[a.moved,a.except]);
 assert.deepEqual([iso(moved.start_ms),moved.end_ms-moved.start_ms],['2026-07-13T12:00:00.000Z',1_800_000]);
 assert.deepEqual([b.all_day,iso(b.start_ms),b.end_ms-b.start_ms],[true,'2026-12-23T23:00:00.000Z',86_400_000]);
 assert.deepEqual([c.repeat,r.rules,r.zones,r.skipped],[null,1,['Mars/Base'],1]);
});
test('what is written is read back the same, also across a change of clocks and in Arabic',()=>{
 for(const zone of ['Europe/Paris','Asia/Riyadh','UTC']){
  const start=moment(Date.UTC(2026,2,27,9),zone),e={uid:'x@dakzo',title:'اجتماع; مع, فريق '+'طويل '.repeat(15).trim(),start_ms:start,end_ms:start+3_600_000,all_day:false,place:'Room 1',note:'a\\b\nc',remind:0,repeat:{every:'week' as const,interval:2,count:null,until_ms:start+90*86_400_000,days:[4]},except:[moment(Date.UTC(2026,3,10,9),zone)]};
  const day={...e,uid:'y',all_day:true,start_ms:moment(Date.UTC(2026,11,24),zone),end_ms:moment(Date.UTC(2026,11,26),zone),repeat:null,except:[],remind:null,place:'',note:''};
  const text=writeCalendar([e,day],0,zone);assert.deepEqual(readCalendar(text,zone),{events:[e,day],zones:[],rules:0,skipped:0});
  assert.ok(text.split('\r\n').every(l=>new TextEncoder().encode(l).length<=75));
 }
});
test('something that is no calendar is refused',()=>{assert.throws(()=>readCalendar('hello'),/CALENDAR_FILE_REJECTED/);assert.equal(readCalendar(wrap('BEGIN:VEVENT','DTSTART:20260231T100000Z','END:VEVENT')).skipped,1)});
test('invalid calendar dates never silently roll into another date or time',()=>{
 for(const start of ['20261301T100000Z','20260001T100000Z','20260229T100000Z','20261201T006000Z','20261201T000060Z','20261201T240000Z']){
  const r=readCalendar(wrap('BEGIN:VEVENT',`DTSTART:${start}`,'END:VEVENT'),'UTC');
  assert.deepEqual([r.events.length,r.skipped],[0,1],start);
 }
 const r=readCalendar(wrap('BEGIN:VEVENT','DTSTART:20240229T235959Z','END:VEVENT'),'UTC');
 assert.equal(iso(r.events[0].start_ms),'2024-02-29T23:59:59.000Z');
});
test('an invalid explicit end is not replaced with a silent default',()=>{
 for(const end of ['DTEND:20261201T106000Z','DTEND:not-a-date','DURATION:not-a-duration','DTEND;VALUE=DATE:20261202']){
  const r=readCalendar(wrap('BEGIN:VEVENT','DTSTART:20261201T100000Z',end,'END:VEVENT'),'UTC');
  assert.deepEqual([r.events.length,r.skipped],[0,1],end);
 }
 const r=readCalendar(wrap('BEGIN:VEVENT','DTSTART:20261201T100000Z','DTEND:20261201T110000Z','END:VEVENT'),'UTC');
 assert.equal(r.events[0].end_ms-r.events[0].start_ms,3_600_000);
});
test('days inside a month are read, written and offered',()=>{
 const zone='UTC',one=(start:string,rule:string)=>readCalendar(['BEGIN:VCALENDAR','BEGIN:VEVENT','UID:x',`DTSTART:${start}T150000Z`,`RRULE:${rule}`,'SUMMARY:x','END:VEVENT','END:VCALENDAR'].join('\r\n'),zone);
 for(const [start,rule,want] of [
  ['20260113','FREQ=MONTHLY;BYDAY=2TU',{on:[[2,1]]}],['20260113','FREQ=MONTHLY;BYDAY=TU;BYSETPOS=2',{on:[[2,1]]}],['20260130','FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1',{on:[[0,0],[0,1],[0,2],[0,3],[0,4]],pos:[-1]}],
  ['20260131','FREQ=MONTHLY;BYMONTHDAY=-1',{dates:[-1]}],['20260115','FREQ=MONTHLY;BYMONTHDAY=1,15',{dates:[1,15]}],['20261126','FREQ=YEARLY;BYMONTH=11;BYDAY=4TH',{on:[[4,3]],months:[11]}],['20260115','FREQ=MONTHLY;BYMONTHDAY=15',{}],['20260115','FREQ=YEARLY;BYMONTH=1;BYMONTHDAY=15',{}]] as const){
  const r=one(start,rule);assert.equal(r.rules,0,rule);const {every:_,interval:__,count:___,until_ms:____,days,...rest}=r.events[0].repeat!;assert.deepEqual([days,rest],[[],want],rule);
  assert.deepEqual(readCalendar(writeCalendar(r.events,0,zone),zone).events,r.events,rule);
 }
 for(const [start,rule] of [['20260114','FREQ=MONTHLY;BYDAY=2TU'],['20260113','FREQ=MONTHLY;BYDAY=7TU'],['20260113','FREQ=YEARLY;BYDAY=2TU'],['20260113','FREQ=MONTHLY;BYSETPOS=1'],['20260113','FREQ=DAILY;BYDAY=TU'],['20260113','FREQ=MONTHLY;BYMONTHDAY=0,13']])assert.equal(one(start,rule).rules,1,rule);
 assert.deepEqual(choices(new Date(2026,0,13).getTime()).map(c=>c.key),['date','2']);assert.deepEqual(choices(new Date(2026,5,30).getTime()).map(c=>c.key),['date','-1','end']);assert.deepEqual(choices(new Date(2026,1,24).getTime()).map(c=>c.key),['date','4','-1']);
});

test('all-day defaults end at the next local midnight even on clock-change days',()=>{
 for(const [date,end,hours] of [['20260329','20260330',23],['20261025','20261026',25]] as const){
  const zone='Europe/Paris',r=readCalendar(wrap('BEGIN:VEVENT','UID:day',`DTSTART;VALUE=DATE:${date}`,'END:VEVENT'),zone);
  assert.equal(r.skipped,0);assert.equal(r.events[0].end_ms-r.events[0].start_ms,hours*3_600_000,date);
  const out=writeCalendar(r.events,0,zone);assert.ok(out.includes(`DTEND;VALUE=DATE:${end}`),out);
  assert.deepEqual(readCalendar(out,zone),r);
 }
});
test('all-day day and week durations follow calendar days, not elapsed 24-hour blocks',()=>{
 const zone='Europe/Paris';
 for(const [duration,end,hours] of [['P2D','20260330',47],['P1W','20260404',167]] as const){
  const r=readCalendar(wrap('BEGIN:VEVENT','UID:day','DTSTART;VALUE=DATE:20260328',`DURATION:${duration}`,'END:VEVENT'),zone);
  assert.equal(r.skipped,0);assert.equal(r.events[0].end_ms-r.events[0].start_ms,hours*3_600_000,duration);
  const out=writeCalendar(r.events,0,zone);assert.ok(out.includes(`DTEND;VALUE=DATE:${end}`),out);
  assert.deepEqual(readCalendar(out,zone),r);
 }
});
test('invalid date-event durations and conflicting end specifications are counted as skipped',()=>{
 for(const end of ['DURATION:PT12H','DURATION:P0D','DURATION:-P1D','DURATION:P999999999999999999999999W','DTEND;VALUE=DATE:20260328','DTEND;VALUE=DATE:20260329\r\nDURATION:P1D']){
  const r=readCalendar(wrap('BEGIN:VEVENT','DTSTART;VALUE=DATE:20260328',end,'END:VEVENT'),'Europe/Paris');
  assert.deepEqual([r.events.length,r.skipped],[0,1],end);
 }
});

test('duplicate and malformed recurrence parts are reported instead of silently normalized',()=>{
 for(const rule of ['FREQ=DAILY;FREQ=WEEKLY','FREQ=DAILY;INTERVAL=2;INTERVAL=3','FREQ=DAILY;COUNT=','FREQ=DAILY;COUNT=3=4','FREQ=DAILY;;COUNT=3']){
  const r=readCalendar(wrap('BEGIN:VEVENT','UID:recur','DTSTART:20261201T100000Z',`RRULE:${rule}`,'END:VEVENT'),'UTC');
  assert.deepEqual([r.events.length,r.events[0].repeat,r.rules,r.skipped],[1,null,1,0],rule);
 }
});
test('COUNT and UNTIL cannot both limit one recurrence',()=>{
 const r=readCalendar(wrap('BEGIN:VEVENT','UID:recur','DTSTART:20261201T100000Z','RRULE:FREQ=DAILY;COUNT=2;UNTIL=20261205T100000Z','END:VEVENT'),'UTC');
 assert.deepEqual([r.events.length,r.events[0].repeat,r.rules,r.skipped],[1,null,1,0]);
});
test('year-wide positional recurrence cannot silently become a per-month selection',()=>{
 const one=(start:string,rule:string)=>readCalendar(wrap('BEGIN:VEVENT','UID:recur',`DTSTART:${start}T100000Z`,`RRULE:${rule}`,'END:VEVENT'),'UTC');
 for(const [start,rule] of [['20260105','FREQ=YEARLY;BYMONTH=1,2;BYDAY=MO;BYSETPOS=1'],['20261228','FREQ=YEARLY;BYMONTH=11,12;BYDAY=MO;BYSETPOS=-1']]){
  const r=one(start,rule);assert.deepEqual([r.events.length,r.events[0].repeat,r.rules,r.skipped],[1,null,1,0],rule);
 }
 for(const rule of ['FREQ=YEARLY;BYMONTH=1;BYDAY=MO;BYSETPOS=1','FREQ=MONTHLY;BYMONTH=1,2;BYDAY=MO;BYSETPOS=1']){
  const r=one('20260105',rule);assert.equal(r.rules,0,rule);assert.deepEqual(r.events[0].repeat?.on,[[1,0]],rule);
  assert.deepEqual(readCalendar(writeCalendar(r.events,0,'UTC'),'UTC').events,r.events,rule);
 }
});

test('recurrence numeric values must use calendar integer syntax, not JavaScript coercion',()=>{
 for(const rule of ['FREQ=DAILY;INTERVAL=1e1','FREQ=DAILY;COUNT=0x2','FREQ=DAILY;COUNT=2.0','FREQ=DAILY;INTERVAL=+2','FREQ=DAILY;COUNT= 2','FREQ=MONTHLY;BYMONTHDAY=1e0','FREQ=MONTHLY;BYMONTH=0x1','FREQ=MONTHLY;BYMONTH=+1','FREQ=MONTHLY;BYDAY=TH;BYSETPOS=1.0']){
  const r=readCalendar(wrap('BEGIN:VEVENT','UID:recur','DTSTART:20260101T100000Z',`RRULE:${rule}`,'END:VEVENT'),'UTC');
  assert.deepEqual([r.events.length,r.events[0].repeat,r.rules,r.skipped],[1,null,1,0],rule);
 }
});
test('invalid frequency, weekday list and week start cannot become a supported recurrence',()=>{
 for(const rule of ['FREQ=constructor','FREQ=toString','FREQ=WEEKLY;BYDAY=TH,','FREQ=WEEKLY;BYDAY=,TH','FREQ=MONTHLY;BYDAY=TH,,FR','FREQ=DAILY;BYDAY=,','FREQ=WEEKLY;WKST=ZZ','FREQ=WEEKLY;BYDAY=FR']){
  const r=readCalendar(wrap('BEGIN:VEVENT','UID:recur','DTSTART:20260101T100000Z',`RRULE:${rule}`,'END:VEVENT'),'UTC');
  assert.deepEqual([r.events.length,r.events[0].repeat,r.rules,r.skipped],[1,null,1,0],rule);
 }
});
test('valid decimal integers, signed month days and aligned weekly rules are retained',()=>{
 for(const rule of ['FREQ=DAILY;INTERVAL=02;COUNT=003','FREQ=MONTHLY;BYMONTHDAY=+01,-1','FREQ=MONTHLY;BYMONTH=01;BYDAY=TH;BYSETPOS=+001','FREQ=WEEKLY;BYDAY=TH,FR;WKST=MO','FREQ=WEEKLY;BYDAY=TH;WKST=SU']){
  const r=readCalendar(wrap('BEGIN:VEVENT','UID:recur','DTSTART:20260101T100000Z',`RRULE:${rule}`,'END:VEVENT'),'UTC');
  assert.equal(r.rules,0,rule);assert.ok(r.events[0].repeat,rule);
  assert.deepEqual(readCalendar(writeCalendar(r.events,0,'UTC'),'UTC').events,r.events,rule);
 }
});

test('all-day recurrence UNTIL ends on its named local day across clock changes',()=>{
 const zone='Europe/Paris';
 for(const [date,next] of [['20260329','20260330'],['20261025','20261026']]){
  const r=readCalendar(wrap('BEGIN:VEVENT','UID:day',`DTSTART;VALUE=DATE:${date}`,`RRULE:FREQ=DAILY;UNTIL=${date}`,'END:VEVENT'),zone);
  assert.equal(r.rules,0,date);
  const [y,m,d]=[+next.slice(0,4),+next.slice(4,6),+next.slice(6,8)];
  assert.equal(r.events[0].repeat?.until_ms,moment(Date.UTC(y,m-1,d),zone)-1000,date);
  const out=writeCalendar(r.events,0,zone);assert.ok(out.includes(`RRULE:FREQ=DAILY;UNTIL=${date}`),out);
  assert.deepEqual(readCalendar(out,zone),r);
 }
});
test('recurrence end must match the start value type and include the first occurrence',()=>{
 for(const [start,end] of [['DTSTART;VALUE=DATE:20260329','20260329T230000Z'],['DTSTART:20260329T100000Z','20260329'],['DTSTART:20260329T100000Z','20260328T100000Z']]){
  const r=readCalendar(wrap('BEGIN:VEVENT','UID:recur',start,`RRULE:FREQ=DAILY;UNTIL=${end}`,'END:VEVENT'),'UTC');
  assert.deepEqual([r.events.length,r.events[0].repeat,r.rules,r.skipped],[1,null,1,0],`${start} ${end}`);
 }
 const r=readCalendar(wrap('BEGIN:VEVENT','UID:recur','DTSTART:20260329T100000Z','RRULE:FREQ=DAILY;UNTIL=20260329T100000Z','END:VEVENT'),'UTC');
 assert.equal(r.events[0].repeat?.until_ms,r.events[0].start_ms);assert.equal(r.rules,0);
});

test('positional recurrence keeps the sole month day as its selection set',()=>{
 for(const rule of ['FREQ=MONTHLY;BYMONTHDAY=15;BYSETPOS=1','FREQ=YEARLY;BYMONTH=1;BYMONTHDAY=15;BYSETPOS=-1']){
  const r=readCalendar(wrap('BEGIN:VEVENT','UID:recur','DTSTART:20260115T100000Z',`RRULE:${rule}`,'END:VEVENT'),'UTC');
  assert.equal(r.rules,0,rule);assert.deepEqual(r.events[0].repeat?.dates,[15],rule);
  assert.deepEqual(readCalendar(writeCalendar(r.events,0,'UTC'),'UTC'),r,rule);
 }
});
test('a position outside the sole selected day cannot become a recurrence',()=>{
 for(const rule of ['FREQ=MONTHLY;BYMONTHDAY=15;BYSETPOS=2','FREQ=YEARLY;BYMONTH=1;BYMONTHDAY=15;BYSETPOS=-2']){
  const r=readCalendar(wrap('BEGIN:VEVENT','UID:recur','DTSTART:20260115T100000Z',`RRULE:${rule}`,'END:VEVENT'),'UTC');
  assert.deepEqual([r.events.length,r.events[0].repeat,r.rules,r.skipped],[1,null,1,0],rule);
 }
});

test('multiple recurrence rule properties are not silently reduced to the first',()=>{
 for(const rules of [['FREQ=DAILY','FREQ=WEEKLY'],['FREQ=DAILY','FREQ=DAILY']]){
  const r=readCalendar(wrap('BEGIN:VEVENT','UID:recur','DTSTART:20260115T100000Z',...rules.map(rule=>`RRULE:${rule}`),'END:VEVENT'),'UTC');
  assert.deepEqual([r.events.length,r.events[0].repeat,r.rules,r.skipped],[1,null,1,0]);
 }
});

test('truncated calendar streams cannot masquerade as empty or partial snapshots',()=>{
 const event=['BEGIN:VEVENT','UID:one','DTSTART:20261201T100000Z','END:VEVENT'];
 for(const parts of [
  ['BEGIN:VCALENDAR'],
  ['BEGIN:VCALENDAR',...event],
  ['BEGIN:VCALENDAR',...event,'BEGIN:VEVENT','UID:two','END:VCALENDAR'],
  ['BEGIN:VCALENDAR','BEGIN:VTIMEZONE','BEGIN:STANDARD','END:VTIMEZONE','END:VCALENDAR'],
  ['BEGIN:VCALENDAR','BEGIN:VEVENT','BEGIN:VALARM','END:VEVENT','END:VCALENDAR'],
 ])assert.throws(()=>readCalendar(parts.join('\r\n'),'UTC'),/CALENDAR_FILE_REJECTED/,parts.join('|'));
});
test('stray and nested calendar or event boundaries are rejected',()=>{
 const event=['BEGIN:VEVENT','UID:one','DTSTART:20261201T100000Z','END:VEVENT'];
 for(const text of [wrap(...event,'END:VEVENT'),wrap('BEGIN:VCALENDAR','END:VCALENDAR'),
  wrap('BEGIN:VEVENT',...event,'END:VEVENT'),wrap('BEGIN:VTIMEZONE',...event,'END:VTIMEZONE'),
  wrap(...event)+'END:VCALENDAR\r\n',event.join('\r\n')+'\r\n'+wrap(),
 ])assert.throws(()=>readCalendar(text,'UTC'),/CALENDAR_FILE_REJECTED/,text);
});
test('complete empty calendars and consecutive complete calendars remain valid',()=>{
 assert.deepEqual(readCalendar(wrap(),'UTC'),{events:[],zones:[],rules:0,skipped:0});
 const first=wrap('BEGIN:VEVENT','UID:one','DTSTART:20261201T100000Z','END:VEVENT');
 const second=wrap('BEGIN:VEVENT','UID:two','DTSTART:20261202T100000Z','END:VEVENT');
 assert.deepEqual(readCalendar(first+second,'UTC').events.map(e=>e.uid),['one','two']);
});

test('malformed component markers cannot disappear and leave an apparently empty feed',()=>{
 const data=['UID:one','DTSTART:20261201T100000Z'];
 for(const [begin,end] of [['BEGIN;BROKEN:VEVENT','END;BROKEN:VEVENT'],['begin VEVENT','end VEVENT'],['BEGIN;X-PARAM=one:VEVENT','END;X-PARAM=one:VEVENT'],['BEGIN:VEVENT!','END:VEVENT!']]){
  assert.throws(()=>readCalendar(wrap(begin,...data,end),'UTC'),/CALENDAR_FILE_REJECTED/,begin);
 }
});
test('case-insensitive markers and valid extension components still work',()=>{
 const r=readCalendar(wrap('begin:X-EXTENSION','X-NOTE:optional','end:X-EXTENSION','begin:VEVENT','UID:one','DTSTART:20261201T100000Z','end:VEVENT'),'UTC');
 assert.deepEqual(r.events.map(e=>e.uid),['one']);
});

test('nested extensions cannot inject event fields or suppress subsequent real fields',()=>{
 const r=readCalendar(wrap('BEGIN:VEVENT','UID:one','BEGIN:X-OUTER','BEGIN:X-INNER','END:X-INNER','DTSTART:20261202T100000Z','SUMMARY:extension','STATUS:CANCELLED','END:X-OUTER','DTSTART:20261201T100000Z','SUMMARY:real event','END:VEVENT'),'UTC');
 assert.equal(r.skipped,0);assert.equal(r.events.length,1);
 assert.deepEqual([r.events[0].title,iso(r.events[0].start_ms)],['real event','2026-12-01T10:00:00.000Z']);
});
test('only direct event alarm properties set the reminder, even with nested extensions',()=>{
 const r=readCalendar(wrap('BEGIN:VEVENT','UID:one','DTSTART:20261201T100000Z','BEGIN:X-OUTER','BEGIN:VALARM','TRIGGER:-PT60M','END:VALARM','END:X-OUTER',
  'BEGIN:VALARM','BEGIN:X-INNER','TRIGGER:-PT45M','END:X-INNER','TRIGGER:-PT15M','END:VALARM','DESCRIPTION:real note','END:VEVENT'),'UTC');
 assert.deepEqual([r.events[0].remind,r.events[0].note],[15,'real note']);
});

const wrapAlarm=(...lines:string[])=>['BEGIN:VCALENDAR','VERSION:2.0','BEGIN:VEVENT','UID:one','DTSTART:20261201T100000Z','DTEND:20261201T110000Z',...lines,'END:VEVENT','END:VCALENDAR',''].join('\r\n');
const alarm=(trigger:string)=>['BEGIN:VALARM','ACTION:DISPLAY',trigger,'END:VALARM'];
test('end-relative alarms are never reinterpreted as start-relative reminders',()=>{
 for(const relation of ['END','end','End','"end"','unknown','']){
  const r=readCalendar(wrapAlarm(...alarm(`TRIGGER;RELATED=${relation}:-PT15M`)),'UTC');
  assert.equal(r.events[0].remind,null,relation);
 }
});
test('a supported start alarm is preserved even after an unsupported alarm',()=>{
 for(const trigger of ['TRIGGER;RELATED=end:-PT15M','TRIGGER:PT5M','TRIGGER;VALUE=DATE-TIME:20261201T095000Z','TRIGGER:garbage','TRIGGER;VALUE=DATE-TIME:-PT5M']){
  const r=readCalendar(wrapAlarm(...alarm(trigger),...alarm('TRIGGER;RELATED=start;VALUE=duration:-PT30M')),'UTC');
  assert.equal(r.events[0].remind,30,trigger);
  assert.equal(readCalendar(writeCalendar(r.events,0,'UTC'),'UTC').events[0].remind,30);
 }
});
test('the first supported zero or negative start alarm remains the selected reminder',()=>{
 for(const trigger of ['TRIGGER:-PT0M','TRIGGER;RELATED=START:PT0M','TRIGGER;RELATED="Start";VALUE=DURATION:-PT0M']){
  const r=readCalendar(wrapAlarm(...alarm(trigger),...alarm('TRIGGER:-PT30M')),'UTC');
  assert.equal(r.events[0].remind,0,trigger);
 }
});

const durationCalendar=(...lines:string[])=>['BEGIN:VCALENDAR','VERSION:2.0','BEGIN:VEVENT','UID:duration','DTSTART:20261201T100000Z',...lines,'END:VEVENT','END:VCALENDAR',''].join('\r\n');
const durationAlarm=(v:string)=>['BEGIN:VALARM','ACTION:DISPLAY',`TRIGGER:${v}`,'END:VALARM'];
test('malformed or nonpositive explicit event durations are skipped',()=>{
 for(const v of ['P','PT','P1DT','P1W2D','P1WT2H','PT1H2S','PT0S','-PT0M','-PT1M','P999999999999999999999999W']){
  const r=readCalendar(durationCalendar(`DURATION:${v}`),'UTC');
  assert.deepEqual([r.events.length,r.skipped],[0,1],v);
 }
});
test('malformed reminder durations do not mask subsequent valid reminders',()=>{
 for(const v of ['-P','-PT','-P1DT','-P1W2D','-P1WT2H','-PT1H2S']){
  const r=readCalendar(durationCalendar(...durationAlarm(v),...durationAlarm('-PT15M')),'UTC');
  assert.equal(r.events[0].remind,15,v);
 }
});
test('valid duration forms and explicit zero reminders retain their values',()=>{
 for(const [v,seconds] of [['P1W',604800],['P2D',172800],['P1DT2H',93600],['PT1H0M2S',3602],['PT2M3S',123],['PT30S',30],['+PT1H',3600],['pt15m',900]] as const){
  const r=readCalendar(durationCalendar(`DURATION:${v}`,...durationAlarm('-PT0M')),'UTC');
  assert.equal(r.skipped,0,v);assert.equal(r.events[0].end_ms-r.events[0].start_ms,seconds*1000,v);assert.equal(r.events[0].remind,0,v);
  assert.deepEqual(readCalendar(writeCalendar(r.events,0,'UTC'),'UTC'),r,v);
 }
});
test('case-insensitive date duration retains local day semantics across clock changes',()=>{
 const r=readCalendar(durationCalendar('DURATION:p2d').replace('DTSTART:20261201T100000Z','DTSTART;VALUE=DATE:20260328'),'Europe/Paris');
 assert.equal(r.skipped,0);assert.equal(r.events[0].end_ms-r.events[0].start_ms,47*3600000);
});

test('timed nominal durations use the start clock before adding elapsed time',()=>{
 const cases=[
  ['DTSTART;TZID=Europe/Paris:20260328T120000','P1D','UTC','2026-03-29T10:00:00.000Z'],
  ['DTSTART;TZID=Romance Standard Time:20261024T120000','P1D','UTC','2026-10-25T11:00:00.000Z'],
  ['DTSTART;TZID=Europe/Paris:20260328T120000','P1W','UTC','2026-04-04T10:00:00.000Z'],
  ['DTSTART;TZID=Europe/Paris:20260328T120000','P1DT2H','UTC','2026-03-29T12:00:00.000Z'],
  ['DTSTART;TZID=Europe/Paris:20260328T120000','PT24H','UTC','2026-03-29T11:00:00.000Z'],
  ['DTSTART:20260328T120000','P1D','Europe/Paris','2026-03-29T10:00:00.000Z'],
  ['DTSTART:20260328T120000Z','P1D','Europe/Paris','2026-03-29T12:00:00.000Z'],
  ['DTSTART;TZID=Mars/Base:20260328T120000','P1D','Europe/Paris','2026-03-29T10:00:00.000Z'],
  ['DTSTART;TZID=Australia/Lord_Howe:20261003T120000','P1D','UTC','2026-10-04T01:00:00.000Z'],
 ];
 for(const [start,duration,zone,expected] of cases){
  const r=readCalendar(wrap('BEGIN:VEVENT','UID:nominal',start,`DURATION:${duration}`,'END:VEVENT'),zone);
  assert.equal(r.skipped,0,start);assert.equal(iso(r.events[0].end_ms),expected,`${start} ${duration}`);
  assert.deepEqual(readCalendar(writeCalendar(r.events,0,zone),zone).events,r.events);
  if(start.includes('Mars/Base'))assert.deepEqual(r.zones,['Mars/Base']);
 }
});
test('ambiguous local clocks use the first occurrence and nonexistent clocks use the prior offset',()=>{
 for(const [zone,clock,expected] of [
  ['Europe/Paris',Date.UTC(2026,9,25,2,30),'2026-10-25T00:30:00.000Z'],
  ['Europe/Paris',Date.UTC(2026,2,29,2,30),'2026-03-29T01:30:00.000Z'],
  ['America/New_York',Date.UTC(2026,10,1,1,30),'2026-11-01T05:30:00.000Z'],
  ['America/New_York',Date.UTC(2026,2,8,2,30),'2026-03-08T07:30:00.000Z'],
 ] as const)assert.equal(iso(moment(clock,zone)),expected,zone);
 assert.equal(moment(Date.UTC(2026,2,28,12,0,0,123),'Europe/Paris'),Date.UTC(2026,2,28,11,0,0,123));
});
test('nominal days resolve a target gap or fold before exact hours',()=>{
 for(const [start,duration,expected] of [
  ['20260328T023000','P1D','2026-03-29T01:30:00.000Z'],
  ['20261024T023000','P1DT2H','2026-10-25T02:30:00.000Z'],
  ['20261025T023000','PT2H','2026-10-25T02:30:00.000Z'],
 ]){
  const r=readCalendar(wrap('BEGIN:VEVENT','UID:transition',`DTSTART;TZID=Europe/Paris:${start}`,`DURATION:${duration}`,'END:VEVENT'),'UTC');
  assert.equal(r.skipped,0,start);assert.equal(iso(r.events[0].end_ms),expected,start);
 }
});
test('oversized timed nominal durations are skipped without invalid date conversion',()=>{
 for(const duration of ['P1000000000000D','P999999999W','P367D','PT999999999H']){
  const r=readCalendar(wrap('BEGIN:VEVENT','DTSTART;TZID=Europe/Paris:20260328T120000',`DURATION:${duration}`,'END:VEVENT'),'UTC');
  assert.deepEqual([r.events.length,r.skipped],[0,1],duration);
 }
});

const event=(start:string,trigger:string,rule='',later?:string)=>['BEGIN:VCALENDAR','BEGIN:VEVENT','UID:alarm',start,...(rule?[`RRULE:${rule}`]:[]),'BEGIN:VALARM',`TRIGGER:${trigger}`,'END:VALARM',...(later?['BEGIN:VALARM',`TRIGGER:${later}`,'END:VALARM']:[]),'END:VEVENT','END:VCALENDAR'].join('\r\n');
test('one-off nominal alarms preserve their actual instant across clock changes',()=>{
 for(const [start,trigger,want] of [
  ['DTSTART;TZID=Europe/Paris:20260329T120000','-P1D',1380],
  ['DTSTART;TZID=Romance Standard Time:20261025T120000','-P1D',1500],
  ['DTSTART;TZID=Europe/Paris:20260404T120000','-P1W',10020],
  ['DTSTART;TZID=Europe/Paris:20260329T120000','-P1DT2H',1500],
  ['DTSTART;TZID=Australia/Lord_Howe:20261004T120000','-P1D',1410],
  ['DTSTART;VALUE=DATE:20260330','-P1D',1380],
 ] as const){
  const r=readCalendar(event(start,trigger),'Europe/Paris');assert.equal(r.events[0].remind,want,`${start} ${trigger}`);
  assert.equal(readCalendar(writeCalendar(r.events,0,'Europe/Paris'),'Europe/Paris').events[0].remind,want);
 }
});
test('fixed elapsed reminders, including zero, keep their original behavior',()=>{
 for(const [trigger,want] of [['-PT24H',1440],['-PT30M',30],['PT0M',0]] as const){
  const r=readCalendar(event('DTSTART;TZID=Europe/Paris:20260329T120000',trigger),'UTC');assert.equal(r.events[0].remind,want);assert.equal(r.alarms,undefined);
 }
});
test('unrepresentable nominal reminders on a recurring local series are reported, not flattened',()=>{
 const start='DTSTART;TZID=Europe/Paris:20260329T120000';
 for(const rule of ['FREQ=DAILY;COUNT=4','FREQ=WEEKLY']){
  const r=readCalendar(event(start,'-P1D',rule),'Europe/Paris');assert.equal(r.events[0].remind,null);assert.equal(r.alarms,1);assert.equal(r.rules,0);assert.ok(r.events[0].repeat);
  const fallback=readCalendar(event(start,'-P1D',rule,'-PT15M'),'Europe/Paris');assert.equal(fallback.events[0].remind,15);assert.equal(fallback.alarms,1);
 }
});
test('a single-date repeat or UTC recurrence can preserve nominal reminders',()=>{
 const single=readCalendar(event('DTSTART;TZID=Europe/Paris:20260329T120000','-P1D','FREQ=DAILY;COUNT=1'),'Europe/Paris');assert.equal(single.events[0].remind,1380);assert.equal(single.alarms,undefined);
 const utc=readCalendar(event('DTSTART:20260329T120000Z','-P1D','FREQ=DAILY;COUNT=4'),'Europe/Paris');assert.equal(utc.events[0].remind,1440);assert.equal(utc.alarms,undefined);
});
test('nominal alarms outside the native minute range are reported without losing a later supported alarm',()=>{
 for(const trigger of ['-P999999999W','-P28D']){
  const r=readCalendar(event('DTSTART;TZID=Europe/Paris:20261025T120000',trigger,'','-PT5M'),'Europe/Paris');assert.equal(r.events[0].remind,5);assert.equal(r.alarms,1);
 }
});

test('elapsed alarms outside the native range are reported instead of clipped',()=>{
 const start='DTSTART:20261201T100000Z';
 for(const trigger of ['-PT672H1M','-PT999999999H']){
  const alone=readCalendar(event(start,trigger),'UTC');assert.equal(alone.events[0].remind,null,trigger);assert.equal(alone.alarms,1);
  const later=readCalendar(event(start,trigger,'','-PT5M'),'UTC');assert.equal(later.events[0].remind,5,trigger);assert.equal(later.alarms,1);
 }
});
test('sub-minute alarms are reported instead of moved to a different instant',()=>{
 const start='DTSTART;TZID=Europe/Paris:20260329T120000';
 for(const trigger of ['-PT1S','-PT30S','-PT1M1S','-P1DT30S']){
  const alone=readCalendar(event(start,trigger),'UTC');assert.equal(alone.events[0].remind,null,trigger);assert.equal(alone.alarms,1);
  const later=readCalendar(event(start,trigger,'','-PT5M'),'UTC');assert.equal(later.events[0].remind,5,trigger);assert.equal(later.alarms,1);
 }
});
test('exact whole-minute alarms at both native bounds round trip without warnings',()=>{
 for(const [trigger,want] of [['-PT0S',0],['-PT60S',1],['-PT672H',40320],['-P28D',40320]] as const){
  const r=readCalendar(event('DTSTART:20261201T100000Z',trigger),'UTC');assert.equal(r.events[0].remind,want,trigger);assert.equal(r.alarms,undefined);
  assert.deepEqual(readCalendar(writeCalendar(r.events,0,'UTC'),'UTC'),r);
 }
});

test('unsupported direct alarms are counted even without a usable trigger',()=>{
 for(const trigger of ['TRIGGER;RELATED=END:-PT15M','TRIGGER;VALUE=DATE-TIME:20261201T095000Z','TRIGGER:PT5M','TRIGGER:garbage','TRIGGER:-P','TRIGGER;VALUE=TEXT:-PT5M']){
  const r=readCalendar(wrapAlarm(...alarm(trigger)),'UTC');assert.deepEqual([r.events[0].remind,r.alarms],[null,1],trigger);
  const fallback=readCalendar(wrapAlarm(...alarm(trigger),...alarm('TRIGGER:-PT30M')),'UTC');assert.deepEqual([fallback.events[0].remind,fallback.alarms],[30,1],trigger);
 }
});
test('missing or duplicate direct triggers are not mistaken for a single valid alarm',()=>{
 for(const fields of [[],['TRIGGER:-PT5M','TRIGGER:-PT10M'],['TRIGGER:-PT5M','TRIGGER:garbage']]){
  const invalid=['BEGIN:VALARM',...fields,'END:VALARM'];
  const r=readCalendar(wrapAlarm(...invalid),'UTC');assert.deepEqual([r.events[0].remind,r.alarms],[null,1],fields.join('|'));
  const fallback=readCalendar(wrapAlarm(...invalid,...alarm('TRIGGER:-PT30M')),'UTC');assert.deepEqual([fallback.events[0].remind,fallback.alarms],[30,1],fields.join('|'));
 }
});
test('additional direct alarms are reported regardless of order or zero-minute selection',()=>{
 for(const trigger of ['TRIGGER:-PT30M','TRIGGER:garbage','TRIGGER;RELATED=END:-PT15M','TRIGGER:-PT0M']){
  const r=readCalendar(wrapAlarm(...alarm('TRIGGER:-PT0M'),...alarm(trigger),...alarm('TRIGGER:-PT5M')),'UTC');assert.deepEqual([r.events[0].remind,r.alarms],[0,1],trigger);
 }
});
test('nested extension alarms are ignored and do not inflate the omitted-alarm count',()=>{
 const extension=['BEGIN:X-OUTER',...alarm('TRIGGER:-PT60M'),'END:X-OUTER'];
 const none=readCalendar(wrapAlarm(...extension),'UTC');assert.deepEqual([none.events[0].remind,none.alarms],[null,undefined]);
 const single=readCalendar(wrapAlarm(...extension,'BEGIN:VALARM','BEGIN:X-INNER','TRIGGER:-PT45M','END:X-INNER','TRIGGER:-PT0M','END:VALARM'),'UTC');assert.deepEqual([single.events[0].remind,single.alarms],[0,undefined]);
 assert.deepEqual(readCalendar(writeCalendar(single.events,0,'UTC'),'UTC'),single);
});
test('omitted-alarm warnings count affected events, not trigger lines or skipped events',()=>{
 const body=(uid:string,...fields:string[])=>['BEGIN:VEVENT',`UID:${uid}`,'DTSTART:20261201T100000Z',...fields,'END:VEVENT'];
 const r=readCalendar(wrap(...body('one',...alarm('TRIGGER:-PT5M'),...alarm('TRIGGER:-PT10M'),...alarm('TRIGGER:garbage')),...body('two',...alarm('TRIGGER;RELATED=END:-PT5M')),...body('three',...alarm('TRIGGER:-PT0M')),...body('cancelled','STATUS:CANCELLED',...alarm('TRIGGER:garbage'))),'UTC');
 assert.deepEqual([r.events.map(e=>e.remind),r.alarms,r.skipped],[[5,null,0],2,1]);
});

test('explicit non-display actions cannot become local display reminders',()=>{
 for(const action of ['EMAIL','AUDIO','PROCEDURE','X-CUSTOM','','DISPLAY,EMAIL']){
  const unsupported=['BEGIN:VALARM',`ACTION:${action}`,'TRIGGER:-PT5M','END:VALARM'];
  const r=readCalendar(wrapAlarm(...unsupported),'UTC');assert.deepEqual([r.events[0].remind,r.alarms],[null,1],action);
  const fallback=readCalendar(wrapAlarm(...unsupported,...alarm('TRIGGER:-PT30M')),'UTC');assert.deepEqual([fallback.events[0].remind,fallback.alarms],[30,1],action);
 }
});
test('duplicate direct actions cannot become a single display alarm',()=>{
 for(const actions of [['ACTION:DISPLAY','ACTION:EMAIL'],['ACTION:DISPLAY','ACTION:DISPLAY']]){
  const r=readCalendar(wrapAlarm('BEGIN:VALARM',...actions,'TRIGGER:-PT5M','END:VALARM'),'UTC');
  assert.deepEqual([r.events[0].remind,r.alarms],[null,1],actions.join('|'));
 }
});
test('the initial reminder of a repeating display alarm is retained with a loss warning',()=>{
 for(const fields of [['REPEAT:2','DURATION:PT5M'],['REPEAT:2'],['DURATION:PT5M'],['REPEAT:-1','DURATION:PT5M'],['REPEAT:0','DURATION:garbage'],['REPEAT:0','DURATION:PT0M'],['REPEAT:0','REPEAT:0','DURATION:PT5M'],['REPEAT:0','DURATION:PT5M','DURATION:PT5M']]){
  const r=readCalendar(wrapAlarm('BEGIN:VALARM','ACTION:DISPLAY','TRIGGER:-PT0M',...fields,'END:VALARM'),'UTC');
  assert.deepEqual([r.events[0].remind,r.alarms],[0,1],fields.join('|'));
 }
});
test('single display reminders, explicit zero repeats and legacy trigger-only alarms are retained',()=>{
 for(const fields of [[],['ACTION:display'],['ACTION:DISPLAY','REPEAT:0','DURATION:PT5M'],['ACTION:DISPLAY','REPEAT:+00','DURATION:PT5M']]){
  const r=readCalendar(wrapAlarm('BEGIN:VALARM','TRIGGER:-PT5M',...fields,'END:VALARM'),'UTC');
  assert.deepEqual([r.events[0].remind,r.alarms],[5,undefined],fields.join('|'));
  assert.deepEqual(readCalendar(writeCalendar(r.events,0,'UTC'),'UTC'),r);
 }
});
test('nested extensions do not inject action or repeat metadata into a direct alarm',()=>{
 const r=readCalendar(wrapAlarm('BEGIN:VALARM','ACTION:DISPLAY','TRIGGER:-PT15M','BEGIN:X-INNER','ACTION:EMAIL','REPEAT:2','DURATION:PT1M','END:X-INNER','END:VALARM'),'UTC');
 assert.deepEqual([r.events[0].remind,r.alarms],[15,undefined]);
});

const recur=(start:string,rule:string,...other:string[])=>wrap('BEGIN:VEVENT','UID:recur',start,`RRULE:${rule}`,...other,'END:VEVENT');
test('foreign and UTC series cannot silently become host-zone recurrences',()=>{
 for(const [start,rule,host,instant] of [
  ['DTSTART:20260327T090000Z','FREQ=DAILY;COUNT=4','Europe/Paris','2026-03-27T09:00:00.000Z'],
  ['DTSTART;TZID=America/New_York:20260306T090000','FREQ=WEEKLY;BYDAY=FR;COUNT=4','Europe/Paris','2026-03-06T14:00:00.000Z'],
  ['DTSTART;TZID=Europe/Paris:20260327T090000','FREQ=MONTHLY;COUNT=4','UTC','2026-03-27T08:00:00.000Z'],
  ['DTSTART;TZID=W. Europe Standard Time:20260706T090000','FREQ=WEEKLY;BYDAY=MO,WE;COUNT=5','Europe/Paris','2026-07-06T07:00:00.000Z'],
 ] as const){
  const r=readCalendar(recur(start,rule),host);assert.equal(r.events.length,1);assert.equal(iso(r.events[0].start_ms),instant);assert.deepEqual([r.events[0].repeat,r.rules,r.skipped],[null,1,0],start);
 }
});
test('source-zone single-date rules preserve the instant even across a host date boundary',()=>{
 const r=readCalendar(recur('DTSTART:20260101T003000Z','FREQ=WEEKLY;BYDAY=TH;COUNT=1'),'America/New_York');
 assert.deepEqual([iso(r.events[0].start_ms),r.events[0].repeat,r.rules],['2026-01-01T00:30:00.000Z',null,0]);
 const until=readCalendar(recur('DTSTART:20260101T003000Z','FREQ=WEEKLY;BYDAY=TH;UNTIL=20260101T003000Z'),'America/New_York');
 assert.deepEqual([iso(until.events[0].start_ms),until.events[0].repeat,until.rules],['2026-01-01T00:30:00.000Z',null,0]);
});
test('unknown explicit time zones do not create a silently assumed recurring schedule',()=>{
 const r=readCalendar(recur('DTSTART;TZID=Mars/Base:20260101T090000','FREQ=DAILY;COUNT=4'),'Europe/Paris');
 assert.deepEqual([r.events[0].repeat,r.rules,r.zones],[null,1,['Mars/Base']]);
});
test('matching zone, recognized aliases, floating and all-day series retain recurrence',()=>{
 for(const [start,host] of [['DTSTART;TZID=W. Europe Standard Time:20260706T090000','Europe/Berlin'],['DTSTART;TZID=US/Eastern:20260706T090000','America/New_York'],['DTSTART:20260706T090000','Asia/Beirut'],['DTSTART;VALUE=DATE:20260706','Asia/Beirut'],['DTSTART:20260706T090000Z','Etc/UTC']]){
  const r=readCalendar(recur(start,'FREQ=WEEKLY;BYDAY=MO;COUNT=5'),host);assert.equal(r.rules,0,start);assert.equal(r.events[0].repeat?.count,5,start);assert.deepEqual(readCalendar(writeCalendar(r.events,0,host),host).events,r.events,start);
 }
});
test('foreign recurrence fallback keeps its first reminder and explicit exception instant',()=>{
 const r=readCalendar(recur('DTSTART;TZID=Europe/Paris:20260329T120000','FREQ=DAILY;COUNT=4','EXDATE;TZID=Europe/Paris:20260329T120000','BEGIN:VALARM','TRIGGER:-P1D','END:VALARM'),'UTC');
 assert.deepEqual([r.events[0].repeat,r.rules,r.events[0].remind,r.events[0].except.map(iso)],[null,1,1380,['2026-03-29T10:00:00.000Z']]);
});
