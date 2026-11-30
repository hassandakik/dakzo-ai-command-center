// Phase 11F: bounded test of the locked release controller.
// Never launches the GUI, real app DB, model, Git, or a worker.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import {createHash, randomUUID} from 'node:crypto';
const [binaryArg,rootArg,expectedHash,run]=process.argv.slice(2);
assert.equal(process.argv.length,6);
assert.match(run,/^[0-9a-f]{32}$/);assert.match(expectedHash,/^[0-9a-f]{64}$/);
assert(path.isAbsolute(binaryArg)&&path.isAbsolute(rootArg));
const binary=fs.realpathSync(binaryArg),root=path.resolve(rootArg);
assert.equal(path.basename(binary).toLowerCase(),'dakzo-foundation.exe');
assert.equal(path.basename(root),'wire-fixture');assert.equal(path.basename(path.dirname(root)),`D11F-${run}`);
const hash=p=>createHash('sha256').update(fs.readFileSync(p)).digest('hex');
assert.equal(hash(binary),expectedHash);
fs.mkdirSync(root); // must be new
const PROTOCOL=9,MAX=128*1024,DEADLINE=15000;
const encode=value=>frameBytes(Buffer.from(JSON.stringify(value),'utf8'));
function frameBytes(bytes){const h=Buffer.alloc(4);h.writeUInt32LE(bytes.length);return Buffer.concat([h,bytes]);}
function lengthOnly(n){const h=Buffer.alloc(4);h.writeUInt32LE(n);return h;}
const wrap=(session,sequence,payload)=>({protocol:PROTOCOL,session,sequence,payload});
const delay=ms=>new Promise(r=>setTimeout(r,ms));
const results=[];
const children=new Set();
class Pipe {
 constructor(base,db,records,label,extraEnv={}){
  this.records=records;this.label=label;this.session=randomUUID();this.sequence=0;this.incoming=Buffer.alloc(0);this.stderr=Buffer.alloc(0);this.closed=false;this.code=null;this.signal=null;this.fault=null;
  // The child's LOCALAPPDATA is explicitly scoped to the disposable case.
  // No inherited credentials, activation flags, PATH or user profiles.
  const env={LOCALAPPDATA:base,TEMP:base,TMP:base};
  for(const k of ['SystemRoot','WINDIR'])if(process.env[k])env[k]=process.env[k];
  Object.assign(env,extraEnv);
  const child=spawn(binary,['--synthetic-controller',db],{cwd:base,env,windowsHide:true,stdio:['pipe','pipe','pipe']});this.child=child;children.add(child);
  child.on('error',e=>{this.fault=e;});child.stdin.on('error',e=>{this.stdinError=e;});
  child.stdout.on('data',b=>{this.incoming=Buffer.concat([this.incoming,b]);if(this.incoming.length>MAX*2+8){this.fault=new Error('bounded output exceeded');child.kill();}});
  child.stderr.on('data',b=>{this.stderr=Buffer.concat([this.stderr,b]);if(this.stderr.length>MAX){this.fault=new Error('bounded stderr exceeded');child.kill();}});
  child.on('close',(code,signal)=>{this.code=code;this.signal=signal;this.closed=true;children.delete(child);records.push({process:label,event:'exit',code,signal,stderr_sha256:createHash('sha256').update(this.stderr).digest('hex'),stderr_bytes:this.stderr.length});});
 }
 send(bytes){assert(!this.closed);assert(bytes.length<=MAX+4);this.records.push({process:this.label,event:'send',hex:bytes.toString('hex')});this.child.stdin.write(bytes);}
 async until(predicate,what){const end=Date.now()+DEADLINE;while(!predicate()){if(this.fault)throw this.fault;if(Date.now()>=end)throw Error(`timeout ${this.label}: ${what}`);await delay(10);}if(this.fault)throw this.fault;}
 async read(sequence){await this.until(()=>this.incoming.length>=4||this.closed,'response header');assert(this.incoming.length>=4,`unexpected process exit ${this.label}`);const n=this.incoming.readUInt32LE();assert(n>0&&n<=MAX);await this.until(()=>this.incoming.length>=n+4||this.closed,'response body');assert(this.incoming.length>=n+4);const raw=this.incoming.subarray(0,n+4);this.incoming=this.incoming.subarray(n+4);this.records.push({process:this.label,event:'receive',hex:raw.toString('hex')});const v=JSON.parse(raw.subarray(4).toString('utf8'));assert.equal(v.protocol,PROTOCOL);assert.equal(v.session,this.session);assert.equal(v.sequence,sequence);return v.payload;}
 async hello(){this.send(encode({protocol:PROTOCOL,session:this.session}));assert.deepEqual(await this.read(0),{result:'ready'});}
 async request(payload){const seq=++this.sequence;this.send(encode(wrap(this.session,seq,payload)));return this.read(seq);}
 async end(code){this.child.stdin.end();await this.until(()=>this.closed,'exit');assert.equal(this.code,code);assert.equal(this.signal,null);assert.equal(this.incoming.length,0,'unexpected unconsumed output');}
 async rejected(){// A malformed/replayed frame must close the transport with no reply.
  this.child.stdin.end();await this.until(()=>this.closed,'rejected frame exit');assert.equal(this.code,1);assert.equal(this.signal,null);assert.equal(this.incoming.length,0,'rejected frame produced a reply');
 }
}
function status(s,g){assert.equal(s.stop_latched,true);assert.equal(s.dispatch_allowed,false);assert.equal(s.stop_generation,g);assert.equal(s.active_leases,0);assert.equal(s.unresolved_operations,0);assert(Number.isInteger(s.controller_pid)&&s.controller_pid>0);}
async function snapshot(p,g){const r=await p.request({op:'dashboard_snapshot'});assert.equal(r.result,'snapshot');status(r.snapshot.supervisor,g);assert.equal(r.snapshot.dashboard_available,true);for(const k of ['dashboard','model','repository','live','real_source','patch'])assert.equal(r.snapshot[k],null);}
async function registry(p,count){const r=await p.request({op:'list'});assert.equal(r.result,'tasks');assert.equal(r.tasks.length,count);for(const row of r.tasks){assert.equal(row.state,'BLOCKED');assert.equal(row.version,2);assert.equal(row.blocker,'IMPLEMENTATION_AND_CONTAINMENT_GATES_OPEN');}return r.tasks;}
async function test(name,body){
 const base=path.join(root,name);fs.mkdirSync(base);const app=path.join(base,'com.dakzo.releasepreview11f');fs.mkdirSync(app);const db=path.join(app,'synthetic-preview.sqlite');const records=[];
 const open=(label,override=db,extraEnv={})=>new Pipe(base,override,records,label,extraEnv);
 let ok=false;
 try{await body({base,app,db,open});ok=true;results.push({name,passed:true,records:records.length});console.log(`phase11f_wire_case=${name},pass=1`);}
 finally{fs.writeFileSync(path.join(base,'transcript.json'),JSON.stringify({schema:1,run_id:run,name,passed:ok,records},null,2),{flag:'wx'});}
}
const attackRun='12345678123442348234123456789abc';
try{
 await test('unarmed-effects-and-restart',async({open,app})=>{
  const p=open('first');await p.hello();await snapshot(p,0);assert.equal((await registry(p,0)).length,0);
  for(const op of ['dashboard_start','model_start','repository_live_start'])assert.deepEqual(await p.request({op,run_id:attackRun,generation:0}),{result:'rejected'});
  for(const action of ['apply','validate','rollback'])assert.deepEqual(await p.request({op:'patch_action',run_id:attackRun,generation:0,action,approval_sha256:'a'.repeat(64)}),{result:'rejected'});
  const key=randomUUID();const a=await p.request({op:'submit',key});assert.equal(a.result,'submitted');assert.deepEqual(await p.request({op:'submit',key}),a);const rows=await registry(p,1);assert.equal(rows[0].id,a.id);
  const stopped=await p.request({op:'stop'});assert.equal(stopped.result,'supervisor');status(stopped.status,1);await snapshot(p,1);await p.end(0);
  assert(!fs.existsSync(path.join(app,'security-11a-audit-v1')),'unarmed session created an effect journal');
  const q=open('reopen');await q.hello();await snapshot(q,1);assert.deepEqual(await registry(q,1),rows);await q.end(0);
 });
 await test('release-lab-status-denied',async({open})=>{const p=open('first');await p.hello();for(const op of ['dashboard_status','model_status','repository_status','repository_live_status','real_source_status','patch_status'])assert.deepEqual(await p.request({op}),{result:'rejected'});assert.deepEqual(await p.request({op:'integration_history'}),{result:'integration_history',runs:[]});await snapshot(p,0);await registry(p,0);await p.end(0);});
 await test('release-activation-denied',async({open,db})=>{const p=open('bad',db,{DAKZO_MODEL_RUN:attackRun});p.send(encode({protocol:PROTOCOL,session:p.session}));await p.rejected();assert(!fs.existsSync(db));});
 await test('release-webview-override-denied',async({open,db})=>{const p=open('bad',db,{WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:'fixed-inert-test-marker'});p.send(encode({protocol:PROTOCOL,session:p.session}));await p.rejected();assert(!fs.existsSync(db));});
 await test('release-old-app-path-denied',async({open,base,db})=>{const old=path.join(base,'com.dakzo.foundationpreview');fs.mkdirSync(old);const wrong=path.join(old,'synthetic-preview.sqlite');const p=open('bad',wrong);p.send(encode({protocol:PROTOCOL,session:p.session}));await p.rejected();assert(!fs.existsSync(wrong)&&!fs.existsSync(db));});
 await test('wrong-protocol',async({open,db})=>{const p=open('bad');p.send(encode({protocol:PROTOCOL-1,session:p.session}));await p.rejected();assert(!fs.existsSync(db));});
 await test('non-rfc-session',async({open,db})=>{const p=open('bad');p.send(encode({protocol:PROTOCOL,session:'12345678-1234-4234-0234-123456789abc'}));await p.rejected();assert(!fs.existsSync(db));});
 await test('wrong-db-leaf',async({open,app,db})=>{const bad=path.join(app,'not-approved.sqlite');const p=open('bad',bad);p.send(encode({protocol:PROTOCOL,session:p.session}));await p.rejected();assert(!fs.existsSync(bad)&&!fs.existsSync(db));});
 await test('nonfile-sqlite-sidecar',async({open,db})=>{const blocked=db+'-wal';fs.mkdirSync(blocked);fs.writeFileSync(path.join(blocked,'owner.marker'),'fixed nonfile sidecar fixture\n',{flag:'wx'});const p=open('bad');p.send(encode({protocol:PROTOCOL,session:p.session}));await p.rejected();assert(!fs.existsSync(db));assert(fs.statSync(blocked).isDirectory());assert.equal(fs.readFileSync(path.join(blocked,'owner.marker'),'utf8'),'fixed nonfile sidecar fixture\n');assert(!fs.existsSync(path.join(path.dirname(db),'synthetic-preview.controller-lock.sqlite')));});
 await test('replayed-stop',async({open})=>{const p=open('first');await p.hello();const r=await p.request({op:'stop'});assert.equal(r.result,'supervisor');status(r.status,1);p.send(encode(wrap(p.session,1,{op:'stop'})));await p.rejected();const q=open('reopen');await q.hello();await snapshot(q,1);await registry(q,0);await q.end(0);});
 // Fixed malformed inputs, never commands or payloads that could perform real work.
 const bads=[
  ['foreign-session',p=>encode(wrap(randomUUID(),1,{op:'submit',key:randomUUID()}))],
  ['skipped-sequence',p=>encode(wrap(p.session,2,{op:'submit',key:randomUUID()}))],
  ['unknown-operation',p=>encode(wrap(p.session,1,{op:'not_a_registered_operation'}))],
  ['extra-snapshot-field',p=>encode(wrap(p.session,1,{op:'dashboard_snapshot',extra:true}))],
  ['oversized-frame',()=>lengthOnly(MAX+1)],
  ['truncated-frame',()=>Buffer.concat([lengthOnly(100),Buffer.from('{')])],
  ['invalid-utf8',()=>frameBytes(Buffer.from([0xff]))],
  ['duplicate-sequence-field',p=>frameBytes(Buffer.from(`{"protocol":9,"session":"${p.session}","sequence":1,"sequence":2,"payload":{"op":"list"}}`))]
 ];
 for(const [name,make] of bads)await test(name,async({open})=>{const p=open('first');await p.hello();p.send(make(p));await p.rejected();const q=open('reopen');await q.hello();await snapshot(q,0);await registry(q,0);await q.end(0);});
 assert.equal(results.length,18);assert.equal(hash(binary),expectedHash);
 fs.writeFileSync(path.join(root,'results.json'),JSON.stringify({schema:1,run_id:run,executable_sha256:expectedHash,passed:results.length,cases:results,production_effects_authorized:false,all_children_exited:children.size===0},null,2),{flag:'wx'});
 console.log('phase11f_live_pipe_cases=18/18');
}finally{for(const child of children){try{child.stdin.end();child.kill();}catch{}}}
