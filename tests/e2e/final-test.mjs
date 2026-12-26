// Checks the final-test program end to end: page protection, isolated start, crash recovery and results file.
// Usage: node tests/e2e/final-test.mjs <dakzo-final-test> <isolated dakzo-foundation build> [screenshot-directory]
// CHECKS=<test build of dakzo-foundation> also runs DAKZO's own checks through the page.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {spawn,execFileSync} from 'node:child_process';
import {copyFileSync,chmodSync,existsSync,mkdirSync,mkdtempSync,readdirSync,readFileSync,rmSync,writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {basename,dirname,join,resolve} from 'node:path';
const [tool,app]=process.argv.slice(2,4).map(p=>resolve(p)),win=process.platform==='win32',shots=process.argv[4];
const dir=mkdtempSync(join(tmpdir(),'dakzo-final-')),exe=win?'dakzo-foundation.exe':'dakzo-foundation',program=join(dir,basename(tool));
mkdirSync(join(dir,'app'));copyFileSync(tool,program);copyFileSync(app,join(dir,'app',exe));
// Only a build with the GNU tools has the loader beside the program.
if(win){const l=join(dirname(app),'WebView2Loader.dll');if(existsSync(l))copyFileSync(l,join(dir,'app','WebView2Loader.dll'))}else{chmodSync(program,0o755);chmodSync(join(dir,'app',exe),0o755)}
const checks=process.env.CHECKS;if(checks){mkdirSync(join(dir,'checks'));const to=join(dir,'checks',win?'dakzo-checks.exe':'dakzo-checks');copyFileSync(checks,to);chmodSync(to,0o755)}
writeFileSync(join(dir,'BUILD.txt'),'test build');
const sums=()=>writeFileSync(join(dir,'SHA256SUMS'),readdirSync(join(dir,'app')).map(f=>`${createHash('sha256').update(readFileSync(join(dir,'app',f))).digest('hex')}  app/${f}\n`).join(''));sums();
// An owner may sign every commit; here signing always fails, and the throwaway project must not depend on it.
const signing=join(dir,'signing.gitconfig');writeFileSync(signing,'[commit]\n\tgpgsign = true\n[gpg]\n\tprogram = dakzo-no-such-signer\n');
const child=spawn(program,[],{env:{...process.env,FINAL_TEST_NO_BROWSER:'1',GIT_CONFIG_NOSYSTEM:'1',GIT_CONFIG_GLOBAL:signing},stdio:['ignore','pipe','inherit']});
let failed=false;
const post=body=>fetch(url+'do',{method:'POST',body:JSON.stringify(body)}).then(r=>r.json());
let url='';
try{
 url=await new Promise((ok,no)=>{let t='';child.stdout.on('data',d=>{t+=d;const m=t.match(/http:\/\/\S+/);if(m)ok(m[0])});child.on('exit',()=>no(Error('program ended')));setTimeout(()=>no(Error('no address')),10_000)});
 assert.equal((await fetch(url.replace(/[0-9a-f]{48}/,'0'.repeat(48))+'state')).status,403);
 assert.equal((await fetch(url.replace('127.0.0.1','localhost')+'state').catch(()=>({status:403}))).status,403);
 console.log('ok  other pages are refused');
 let v=await post({op:'check',id:'package'});assert.equal(v.answers.package.measured,'pass',v.answers.package.evidence);
 v=await post({op:'check',id:'computer'});console.log('    ',v.answers.computer.measured,v.answers.computer.evidence);
 v=await post({op:'action',name:'crash'});assert.match(v.error,/not running/);
 if(checks){v=await post({op:'action',name:'inside'});assert.ok(v.working);const from=Date.now();while(v.working){assert.ok(Date.now()-from<600_000);await new Promise(r=>setTimeout(r,1000));v=await fetch(url+'state').then(r=>r.json())}
  console.log('    ',v.answers.inside.evidence);assert.equal(v.answers.inside.measured,'pass');assert.equal(readdirSync(tmpdir()).some(f=>f===`dakzo-t${child.pid}`),false);console.log('ok  the checks inside run beside the page and leave nothing')}
 v=await post({op:'action',name:'open'});assert.equal(v.error,undefined);v=await post({op:'check',id:'start'});assert.equal(v.answers.start.measured,'pass',v.answers.start.evidence);
 assert.ok(existsSync(join(dir,'DAKZO test data','test-project','.git')));console.log('ok  the isolated copy starts beside its own data');
 v=await post({op:'action',name:'crash'});assert.equal(v.error,undefined);v=await post({op:'check',id:'start'});assert.equal(v.answers.start.measured,'pass',v.answers.start.evidence);
 console.log('ok  it restarts after being ended abruptly');
 // The owner's switch is set in the settings here; the real window is tried in app.mjs.
 v=await post({op:'action',name:'again'});assert.match(v.error,/Switch on/);
 if(!win){const db=join(dir,'DAKZO test data','app','dakzo-development-data-v1','assistant','assistant.sqlite');
  execFileSync('python3',['-c','import sqlite3,sys;c=sqlite3.connect(sys.argv[1],timeout=20);c.execute("INSERT OR REPLACE INTO settings(key,value) VALUES(\'guardian\',\'1\')");c.commit()',db]);await new Promise(r=>setTimeout(r,8000));
  const guards=()=>{try{return execFileSync('pgrep',['-fc','DAKZO test data.*--guardian'],{encoding:'utf8'}).trim()}catch{return '0'}};
  assert.equal(guards(),'1');v=await post({op:'action',name:'again'});assert.equal(v.error,undefined);while(v.working){await new Promise(r=>setTimeout(r,1000));v=await fetch(url+'state').then(r=>r.json())}
  assert.equal(v.answers.again.measured,'pass',v.answers.again.evidence);assert.equal(v.answers.again.details.opened,true);
  await new Promise(r=>setTimeout(r,7000));v=await post({op:'action',name:'restart'});assert.equal(v.error,undefined);await new Promise(r=>setTimeout(r,6000));
  assert.equal(execFileSync('pgrep',['-fc','DAKZO test data/app/dakzo-foundation$'],{encoding:'utf8'}).trim(),'1','no second copy beside the reopened one');
  console.log('ok ',v.answers.again.evidence)}
 if(win){v=await post({op:'check',id:'network'});assert.equal(v.answers.network.measured,'pass',v.answers.network.evidence);console.log('ok  no port is open to other computers')}
 // One button runs what needs nobody; without a real AI model it must not pass, and each part keeps its own result.
 v=await post({op:'action',name:'automatic'});assert.equal(v.error,undefined);const since=Date.now();while(v.working){assert.ok(Date.now()-since<(checks?900_000:150_000));await new Promise(r=>setTimeout(r,1000));v=await fetch(url+'state').then(r=>r.json())}
 const parts=v.steps.filter(s=>s.together);assert.ok(parts.length>5&&parts.every(s=>v.answers[s.id]?.measured),JSON.stringify(v.answers));
 assert.equal(v.answers.package.measured,'pass');assert.equal(v.answers.automatic.measured,parts.every(s=>v.answers[s.id].measured==='pass')?'pass':'fail');console.log('ok  one button runs the automatic checks:',parts.map(s=>`${s.id} ${v.answers[s.id].measured}`).join(', '));
 v=await post({op:'check',id:'edit'});assert.equal(v.answers.edit.measured,'fail');
 const user=process.env.USERNAME??process.env.USER??'root';
 await post({op:'answer',id:'edit',answer:'pass',note:`by a@b.example, key ghp_abcdefghij, in ${process.env.USERPROFILE??process.env.HOME}`});
 await post({op:'answer',id:'stop',answer:'pass',note:''});
 v=await post({op:'action',name:'results'});assert.equal(v.error,undefined);assert.equal(v.answers.stop.measured,'fail','an unchecked step is checked before saving');
 const file=join(dir,'DAKZO test data',v.answers.results.file);
 const out=win?execFileSync(join(process.env.SystemRoot,'System32','tar.exe'),['-xOf',file,'results.json'],{encoding:'utf8',cwd:dirname(file)}):execFileSync('unzip',['-p',file,'results.json'],{encoding:'utf8'});
 const all=JSON.parse(out);assert.ok(Array.isArray(all.tasks)&&Array.isArray(all.models));
 const edit=all.results.find(r=>r.id==='edit');assert.equal(edit.outcome,'failed');assert.equal(edit.note.includes('ghp_')||edit.note.includes('b.example')||(user.length>3&&edit.note.includes(user)),false,edit.note);
 console.log('ok  results are sanitized and a measured failure stays a failure');
 if(shots){
  const {chromium}=await import('playwright').catch(()=>import(join(execFileSync('npm',['root','-g'],{encoding:'utf8'}).trim(),'playwright/index.mjs')));
  const b=await chromium.launch(),p=await b.newPage({viewport:{width:1100,height:760}});
  for(const [text,name] of [['On battery','battery'],['Automatic checks','automatic'],['Results','results']]){await p.goto(url);await p.locator('nav button',{hasText:text}).last().click();await p.mouse.move(1000,5);await p.waitForTimeout(300);await p.screenshot({path:join(shots,`final-${name}.png`)})}
  await b.close();
 }
}catch(e){failed=true;console.error(`FAILED  ${e.stack}`)}
finally{
 // The isolated copy is a child of the test program; end both.
 if(win)try{execFileSync('taskkill',['/PID',String(child.pid),'/T','/F'],{stdio:'ignore'})}catch{}
 else{try{execFileSync('pkill',['-9','-f',join(dir,'DAKZO test data')])}catch{}child.kill()}
 await new Promise(r=>setTimeout(r,800));rmSync(dir,{recursive:true,force:true,maxRetries:10,retryDelay:300});
}
process.exit(failed?1:0);
