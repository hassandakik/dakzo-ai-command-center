import test from 'node:test';
import assert from 'node:assert/strict';
import {criteriaWriter,validCriterionIds,validVerdictIds,criterionVerdictState} from '../../src/app/criteria-save.ts';

test('one criterion submission owns the editor until the write finishes',async()=>{
 const writer=criteriaWriter();const busy:boolean[]=[];writer.mount(v=>busy.push(v));
 let resolve!:(ok:boolean)=>void,calls=0,closed=0;
 const first=writer.run(()=>{calls++;return new Promise(r=>{resolve=r})},()=>closed++);
 assert.equal(writer.busy,true);
 assert.equal(await writer.run(async()=>{calls++;return true},()=>closed++),false);
 resolve(true);assert.equal(await first,true);
 assert.deepEqual([calls,closed,busy,writer.busy],[1,1,[false,true,false],false]);
});

test('failed or rejected writes keep the editor open and can be retried',async()=>{
 const writer=criteriaWriter(),busy:boolean[]=[];writer.mount(v=>busy.push(v));let closed=0;
 const run=(write:()=>Promise<boolean>)=>writer.run(write,()=>closed++);
 assert.equal(await run(async()=>false),false);
 await assert.rejects(run(async()=>{throw Error('write failed')}),/write failed/);
 assert.equal(closed,0);assert.equal(writer.busy,false);
 assert.equal(await run(async()=>true),true);
 assert.deepEqual([busy,closed],[[false,true,false,true,false,true,false],1]);
});

test('a disposed editor cannot close a new mount or leave its busy state stuck',async()=>{
 const writer=criteriaWriter(),old:boolean[]=[],fresh:boolean[]=[];const dispose=writer.mount(v=>old.push(v));
 let resolve!:(ok:boolean)=>void,closed=0;
 const first=writer.run(()=>new Promise(r=>{resolve=r}),()=>closed++);
 dispose();writer.mount(v=>fresh.push(v));
 assert.equal(await writer.run(async()=>true,()=>closed++),false);
 resolve(true);assert.equal(await first,true);
 assert.deepEqual([old,fresh,closed,writer.busy],[[false,true],[true,false],0,false]);
 assert.equal(await writer.run(async()=>true,()=>closed++),true);
 assert.deepEqual([fresh,closed],[[true,false,true,false],1]);
});

test('draft points permit fresh IDs but reject duplicate and reserved persisted IDs',()=>{
 assert.equal(validCriterionIds([{id:''},{id:''},{id:'first'}],true),true);
 assert.equal(validCriterionIds([{id:'same'},{id:'same'}],true),false);
 assert.equal(validCriterionIds([{id:'tests'}],true),false);
 assert.equal(validCriterionIds([{id:''}]),false);
 assert.equal(validCriterionIds([{id:'é'.repeat(21)}],true),false);
 assert.equal(validCriterionIds([{id:'a'},{id:'b'}]),true);
});

test('duplicate IDs or a forged reserved ID cannot present a completed verdict',()=>{
 const c={id:'same',text:'First point',proof:'owner',path:'',state:'met' as const,by:'owner',why:'',note:''};
 const v={own:true,state:'done' as const,criteria:[c,{...c,text:'Second point'}]};
 assert.equal(validVerdictIds(v),false);
 assert.equal(criterionVerdictState(v),'open');
 assert.equal(criterionVerdictState({...v,own:false,criteria:[{...c,id:'tests'}]}),'open');
 assert.equal(criterionVerdictState({...v,criteria:[{...c,state:'failed'}]}),'failed');
 assert.equal(criterionVerdictState({...v,criteria:[{...c,state:'open'}]}),'open');
 assert.equal(criterionVerdictState({...v,criteria:[]}),'open');
 assert.equal(criterionVerdictState({...v,criteria:[c]}),'done');
});

test('the actual implicit test point remains supported',()=>{
 const c={id:'tests',text:'',proof:'tests',path:'',state:'met' as const,by:'tests',why:'',note:null};
 const v={own:false,state:'done' as const,criteria:[c]};
 assert.equal(validVerdictIds(v),true);
 assert.equal(criterionVerdictState(v),'done');
 assert.equal(criterionVerdictState({...v,own:true}),'open');
 assert.equal(criterionVerdictState({...v,criteria:[{...c,state:'open'}]}),'open');
});

test('a non-owner verdict can only describe the single native implicit test point',()=>{
 const c={id:'first',text:'Owner point',proof:'owner',path:'',state:'met' as const,by:'owner',why:'',note:''};
 const v={own:false,state:'done' as const,criteria:[c]};
 for(const criteria of [[c],[c,{...c,id:'second'}],[{...c,proof:'tests'}]]){
  assert.equal(validVerdictIds({...v,criteria}),false);
  assert.equal(criterionVerdictState({...v,criteria}),'open');
 }
 assert.equal(criterionVerdictState({...v,own:true}),'done');
 assert.equal(criterionVerdictState({...v,criteria:[{...c,state:'failed'}]}),'failed');
});

test('an explicit completion must identify the actual evidence for its proof',()=>{
 const c={id:'first',text:'Owner point',proof:'owner',path:'',state:'met' as const,by:'owner',why:'',note:''};
 const v={own:true,state:'done' as const,criteria:[c]};
 for(const bad of [{...c,proof:'invented'},{...c,by:'tests'},{...c,by:''},{...c,why:'TESTS_MISSING'},{...c,text:''},{...c,proof:'file',by:'file'},{...c,proof:'report',path:'report.xml',by:'owner',note:''}]){
  assert.equal(criterionVerdictState({...v,criteria:[bad]}),'open',JSON.stringify(bad));
 }
 assert.equal(criterionVerdictState(v),'done');
 for(const proof of ['tests','review','file','report']){
  const point={...c,proof,path:['file','report'].includes(proof)?'evidence.txt':'',by:proof,note:null};
  assert.equal(criterionVerdictState({...v,criteria:[point]}),'done');
  assert.equal(criterionVerdictState({...v,criteria:[{...point,by:'owner',note:'Inspected the result'}]}),'done');
 }
});

test('malformed native verdict records cannot crash or advertise completion',()=>{
 const c={id:'first',text:'Owner point',proof:'owner',path:'',state:'met' as const,by:'owner',why:'',note:''};
 const v={own:true,state:'done' as const,criteria:[c]};
 for(const criteria of [null,{},[null],[42],[{...c,id:null}],[{...c,text:{}}],[{...c,note:{}}]] as unknown as typeof v.criteria[]){
  const bad={...v,criteria};
  assert.equal(validVerdictIds(bad),false);
  assert.equal(criterionVerdictState(bad),'open');
 }
 assert.equal(criterionVerdictState({...v,state:'unknown' as 'done'}),'open');
 assert.equal(criterionVerdictState({...v,criteria:[{...c,state:'failed'}]}),'failed');
});

test('only an admitted write refreshes its active editor, including failure',async()=>{
 const writer=criteriaWriter();writer.mount(()=>{});let finish!:(ok:boolean)=>void,saved=0,settled=0;
 const run=(write:()=>Promise<boolean>)=>writer.run(write,()=>saved++,()=>settled++);
 const first=run(()=>new Promise(r=>{finish=r}));
 assert.equal(await run(async()=>true),false);assert.deepEqual([saved,settled],[0,0]);
 finish(false);assert.equal(await first,false);assert.deepEqual([saved,settled],[0,1]);
 await assert.rejects(run(async()=>{throw Error('offline')}));assert.deepEqual([saved,settled],[0,2]);
 assert.equal(await run(async()=>true),true);assert.deepEqual([saved,settled],[1,3]);
});

test('a completed feature write cannot refresh or clear a disposed project editor',async()=>{
 const writer=criteriaWriter(),dispose=writer.mount(()=>{});let finish!:(ok:boolean)=>void,saved=0,settled=0;
 const first=writer.run(()=>new Promise(r=>{finish=r}),()=>saved++,()=>settled++);
 dispose();writer.mount(()=>{});finish(true);assert.equal(await first,true);
 assert.deepEqual([saved,settled],[0,0]);
 assert.equal(await writer.run(async()=>true,()=>saved++,()=>settled++),true);assert.deepEqual([saved,settled],[1,1]);
});
