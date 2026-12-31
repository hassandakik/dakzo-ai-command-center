// Drives the real desktop binary through WebDriver (tauri-driver with WebKitWebDriver on Linux,
// or the Edge driver named by EDGEDRIVER, or in the folder EDGEWEBDRIVER, on Windows).
// The model is a scripted test double; files, Git, approvals, the database, the
// safety controller and the emergency stop are the real ones in a temporary home.
// Usage: node tests/e2e/app.mjs <path-to-dakzo-foundation> [screenshot-directory]
import assert from 'node:assert/strict';
import {execFileSync,spawn} from 'node:child_process';
import {chmodSync,copyFileSync,existsSync,mkdirSync,mkdtempSync,readFileSync,readdirSync,readlinkSync,realpathSync,renameSync,rmSync,writeFileSync,openSync,writeSync,closeSync} from 'node:fs';
import {createServer} from 'node:http';
import {constants,setPriority,tmpdir} from 'node:os';
import {fileURLToPath} from 'node:url';
import {dirname,join,resolve} from 'node:path';
import {serviceSteps} from './services-steps.mjs';
import {accessibilitySteps} from './a11y.mjs';
import {workSteps} from './work-steps.mjs';

const built=resolve(process.argv[2]??''),shots=process.argv[3]&&resolve(process.argv[3]);
assert.ok(existsSync(built),'Pass the path of the built application');
if(shots)mkdirSync(shots,{recursive:true});
// Windows may name the temporary folder in its short form, which no process list uses.
// A service that starts this at a low priority would hand that on to everything started here.
if(process.platform==='win32')setPriority(constants.priority.PRIORITY_NORMAL);
const home=realpathSync.native(mkdtempSync(join(tmpdir(),'dakzo-e2e-'))),project=join(home,'work','shop');
// Debug builds keep their data beside the executable, so run a private copy.
const win=process.platform==='win32',binary=join(home,win?'dakzo-foundation.exe':'dakzo-foundation');copyFileSync(built,binary);
if(win)for(const f of ['WebView2Loader.dll'])existsSync(join(dirname(built),f))&&copyFileSync(join(dirname(built),f),join(home,f));else chmodSync(binary,0o755);
const env={...process.env,HOME:home,USERPROFILE:home,XDG_DATA_HOME:join(home,'data'),XDG_CONFIG_HOME:join(home,'config'),XDG_CACHE_HOME:join(home,'cache'),LANG:'en_US.UTF-8',GIT_CONFIG_NOSYSTEM:'1',NO_AT_BRIDGE:'1'};
// The safety controller refuses to start beside anything that looks like a key.
delete env.DAKZO_UPDATE_TEST_KEY;
mkdirSync(join(project,'src'),{recursive:true});
// Browsers on Windows look for these below the profile and do not start without them.
if(win)for(const d of ['Local','Roaming'])mkdirSync(join(home,'AppData',d),{recursive:true});
const git=(...a)=>execFileSync('git',['-C',project,...a],{env,encoding:'utf8'}).trim();
writeFileSync(join(project,'src/cart.js'),'export function total(items, rate = 0) {\n  const sum = items.reduce((s, i) => s + i.price, 0);\n  return sum;\n}\n');
writeFileSync(join(project,'package.json'),'{"name":"shop","version":"1.0.0"}\n');
git('init','-q','-b','main');git('config','user.name','E2E');git('config','user.email','e2e@example.invalid');git('add','.');git('commit','-qm','Start');

const children=[];
const start=(cmd,args,options={})=>{const c=spawn(cmd,args,{env,stdio:'ignore',detached:!win,...options});children.push(c);return c};
start(process.execPath,[new URL('./ollama-test-double.mjs',import.meta.url)].map(u=>fileURLToPath(u)));
// On Windows the Edge driver is attached to the window that is already open, as Microsoft describes it for WebView2.
// That needs a copy built with the settings of windows-config.mjs.
if(win)start(process.env.EDGEDRIVER??join(process.env.EDGEWEBDRIVER??'','msedgedriver.exe'),['--port=4444',`--log-path=${join(home,'driver.log')}`]).on('exit',code=>console.log(`The window driver ended: ${code}`));
else start('tauri-driver',['--port','4444','--native-port','4445']);
const pause=ms=>new Promise(r=>setTimeout(r,ms));
let session='';
async function wd(method,path,body){
 // A window that stops answering ends the test here, with the question it did not answer.
 const r=await fetch(`http://127.0.0.1:4444${path}`,{method,body:body&&JSON.stringify(body),signal:AbortSignal.timeout(path==='/session'?30_000:120_000)}).catch(e=>{throw e.name==='TimeoutError'?Error(`The window does not answer: ${method} ${path} ${JSON.stringify(body)?.slice(0,400)}`):e}),v=(await r.json()).value;
 if(!r.ok)throw Error(`${method} ${path}: ${v?.message??r.status}`);
 return v;
}
// Which programs wait where, when a window does not come up. Linux only.
const waiting=()=>{try{return execFileSync('bash',['-c','for p in /proc/[0-9]*; do [ "$(readlink $p/ns/net)" = "$(readlink /proc/self/ns/net)" ] || continue; c=$(tr "\\0" " " <$p/cmdline | cut -c1-120); case "$c" in *dakzo*|*WebKit*|*tauri-driver*) echo "$(basename $p) $(cut -d" " -f4 $p/stat) $c"; for t in $p/task/*; do echo "   $(cat $t/comm) $(cat $t/wchan)"; done | sort | uniq -c | sort -rn | head -12;; esac; done'],{encoding:'utf8',stdio:['ignore','pipe','ignore']})}catch(e){return e.stdout??String(e)}};
let app;
async function openHere(){
 app=start(binary,[],{cwd:home,stdio:['ignore','inherit','inherit'],env:{...env,WEBVIEW2_USER_DATA_FOLDER:join(home,'webview')}});
 let page='';
 for(let i=0;!page&&i<240;i++){await pause(250);const all=await fetch('http://127.0.0.1:9222/json/list',{signal:AbortSignal.timeout(5000)}).then(r=>r.json()).catch(()=>[]);page=all.find(p=>p.type==='page'&&!p.url.startsWith('about:'))?.url??''}
 if(!page){console.log(execFileSync('powershell',['-NoProfile','-Command',"Get-CimInstance Win32_Process|?{$_.Name -match 'webview2|dakzo'}|%{\"$($_.ProcessId) $($_.CommandLine)\"}"],{encoding:'utf8'}).slice(0,6000));throw Error('The window did not open')}
 for(let i=0,why;;i++){why=await fetch('http://127.0.0.1:4444/status',{signal:AbortSignal.timeout(5000)}).then(r=>r.ok?'':`status ${r.status}`,e=>String(e.cause??e));if(!why)break;if(i>120){try{console.log(readFileSync(join(home,'driver.log'),'utf8').slice(-3000))}catch(e){console.log(String(e))}throw Error(`The window driver does not answer: ${why}`)}await pause(250)}
 try{session=(await wd('POST','/session',{capabilities:{alwaysMatch:{browserName:'webview2','ms:edgeOptions':{debuggerAddress:'127.0.0.1:9222'}}}})).sessionId}
 catch(e){try{console.log(readFileSync(join(home,'driver.log'),'utf8').slice(-6000))}catch{}throw e}
}
async function closeHere(){
 try{await wd('DELETE',`/session/${session}`)}catch{}
 try{execFileSync('taskkill',['/PID',String(app.pid),'/T','/F'],{stdio:'ignore'})}catch{}
 for(let i=0;i<40&&await fetch('http://127.0.0.1:9222/json/version').then(()=>true,()=>false);i++)await pause(250);
}
async function open(){
 if(win)return openHere();
 const since=Date.now();
 for(let i=0;;i++){try{session=(await wd('POST','/session',{capabilities:{alwaysMatch:{browserName:'wry','tauri:options':{application:binary}}}})).sessionId;break}catch(e){if(Date.now()-since>20_000)console.log(`Slow start, attempt ${i+1}, ${Date.now()-since} ms: ${e.message}\n${win?'':waiting()}`);if(i>40)throw e;await pause(250)}}
}
const close=()=>win?closeHere():wd('DELETE',`/session/${session}`);
const js=(script,...args)=>wd('POST',`/session/${session}/execute/sync`,{script,args});
// The last clicks, inputs and messages, printed only when a wait fails.
const trace=`window.__trace??=(()=>{const log=[],add=e=>{log.push([Math.round(performance.now()),e.type,document.querySelector('.dz-chat-head h1')?.innerText??'new',e.target.tagName,String(e.target.value??'').slice(0,40)]);if(log.length>24)log.shift()};for(const k of ['click','input'])document.addEventListener(k,add,true);
 new MutationObserver(all=>{for(const m of all)for(const n of m.addedNodes)if(n.classList?.contains('dz-toast')){log.push([Math.round(performance.now()),'message',n.innerText.slice(0,200)]);if(log.length>24)log.shift()}}).observe(document.body,{childList:true,subtree:true});
 return log})();`;
// Whether the program behind the window still answers, and what it has really saved.
const probe=async()=>{await js(`window.__probe='no answer';window.__TAURI_INTERNALS__.invoke('assistant',{request:{op:'bootstrap'}}).then(b=>window.__probe=b.settings,e=>window.__probe=e)`).catch(()=>{});await pause(3000);console.error('Saved settings',JSON.stringify(await js('return window.__probe').catch(e=>String(e))))};
// Schedules and roadmap steps wait on purpose while other programs use the processor heavily.
const waits=()=>js(`return document.body.innerText.includes('because other programs are using the processor heavily')`);
const until=async(what,script,...args)=>{const from=Date.now();for(;;){const v=await js(trace+script,...args);if(v)return v;if(Date.now()-from>(await waits()?240_000:win?60_000:20_000)){await shot('failure');console.error('Trace',JSON.stringify(await js('return [Math.round(performance.now()),window.__trace]')));await probe();throw Error(`Timed out: ${what}\n${await js('return document.body.innerText.slice(0,3000)')}\n[…]\n${await js(`const r=document.querySelector('.dz-record')??document.querySelector('.dz-page'),v=r?.innerText??'';return [...(r?.querySelectorAll('select')??[])].map(s=>s.name+'='+s.value).join(' ')+'\\n'+v.slice(0,700)+'\\n[…]\\n'+v.slice(-1200)`)}`)}await pause(80)}};
const text=(value,selector='body')=>until(`text “${value}”`,'const e=[...document.querySelectorAll(arguments[1])].find(e=>e.innerText.includes(arguments[0]));return !!e',value,selector);
const click=(name,root='body')=>until(`button “${name}”`,`const r=[...document.querySelectorAll(arguments[1])].at(-1);const b=r&&[...r.querySelectorAll('button,summary,label')].find(b=>!b.disabled&&(b.getAttribute('aria-label')===arguments[0]||b.innerText.trim().split('\\n')[0]===arguments[0]));if(!b)return false;b.scrollIntoView({block:'nearest'});b.click();return true`,name,root);
// Text is entered in a task of its own, as a browser does for real typing. A driver script can start while React still
// has a redraw queued; that redraw would then run inside the input event and put the old text back.
const enter=(selector,value)=>wd('POST',`/session/${session}/execute/async`,{args:[selector,value],script:`const [selector,value,done]=arguments;setTimeout(()=>{const e=document.querySelector(selector);if(!e)return done(false);const p=e.tagName==='TEXTAREA'?HTMLTextAreaElement:e.tagName==='SELECT'?HTMLSelectElement:HTMLInputElement;Object.getOwnPropertyDescriptor(p.prototype,'value').set.call(e,value);e.dispatchEvent(new Event(e.tagName==='SELECT'?'change':'input',{bubbles:true}));done(true)},0)`});
const fill=async(selector,value)=>{for(let i=0;i<50;i++){await until(selector,'return !!document.querySelector(arguments[0])',selector);if(await enter(selector,value))return}throw Error(`Could not enter text in ${selector}`)};
const key=(k,more={})=>js(`(document.activeElement??document.body).dispatchEvent(new KeyboardEvent('keydown',{key:arguments[0],bubbles:true,cancelable:true,...arguments[1]}))`,k,more);
const shot=async name=>{if(shots)writeFileSync(join(shots,`${name}.png`),Buffer.from(await wd('GET',`/session/${session}/screenshot`),'base64'))};
const size=(width,height)=>win?wd('POST',`/session/${session}/ms/cdp/execute`,{cmd:'Emulation.setDeviceMetricsOverride',params:{width,height,deviceScaleFactor:1,mobile:false}}):wd('POST',`/session/${session}/window/rect`,{width,height});
const mode=async name=>{await click('Mode','.dz-composer');await until(name,`const b=[...document.querySelectorAll('.dz-composer [role=menuitemradio]')].find(b=>b.innerText.startsWith(arguments[0]));if(b)b.click();return !!b`,name)};
const ask=async value=>{await fill('.dz-composer textarea',value);await click('Send','.dz-composer')};
let failed=false,missed=0;
// GitHub's Windows machine is a long way off, so there one run shows every failure and still counts as failed.
const step=async(name,run)=>{
 const from=Date.now();
 try{await run();console.log(`ok  ${name} (${Date.now()-from} ms)`)}
 catch(e){if(!win||++missed>12)throw e;failed=true;console.error(`FAILED  ${name}: ${e.stack}`);await shot(`failed-${missed}`).catch(()=>{});
  // The next step starts from a fresh page, or from a new start when the window is gone.
  try{await wd('POST',`/session/${session}/refresh`,{});await until('the page is back',`return !!document.querySelector('.dz-side')`)}catch{await close().catch(()=>{});await open();await size(1180,820)}}
};

try{
 await open();await size(1180,820);
 await step('introduction reports the real AI connection',async()=>{
  await text('Welcome to DAKZO');await shot('01-welcome');await click('Next','dialog');await text('Installed models: 1','dialog');await click('Next','dialog');await text('git version','dialog');await click('Next','dialog');await text('Every file edit','dialog');await click('Start chatting','dialog');await until('dialog closed',`return !document.querySelector('dialog')`);await text('What should we work on?');await shot('02-home');
 });
 await step('chat streams, renders Markdown and records activity',async()=>{
  await ask('Give me an overview of the shop');
  await until('streaming',`return document.querySelector('[aria-busy=true] .dz-md')?.innerText.length>5`);
  await text('Emergency stop','.dz-side');
  await until('finished',`return !document.querySelector('[aria-busy=true]')&&!!document.querySelector('.dz-code .tk-k')&&!!document.querySelector('.dz-table td')`);
  assert.equal(await js(`return document.querySelector('.dz-chat-head h1').innerText`),'Give me an overview of the shop');
  await js(`document.querySelector('.dz-rail-head').click()`);await text('Selecting the AI model','.dz-rail');await text('321 in','.dz-usage');await shot('03-chat');
 });
 await step('editing a message keeps both versions',async()=>{
  await click('Edit message','.dz-turn.is-user');await fill('.dz-edit textarea','Give me a shorter overview');await click('Send','.dz-edit');
  await until('second version',`return !document.querySelector('[aria-busy=true]')&&document.querySelector('.is-user .dz-switcher')?.innerText.includes('2/2')`);
  await click('Previous version','.dz-turn.is-user');await until('first version',`return document.querySelector('.dz-bubble').innerText==='Give me an overview of the shop'`);
 });
 await step('a project is added through the folder browser',async()=>{
  await click('Projects','.dz-side');await click('Add a project','.dz-page');await fill('dialog input[dir=ltr]',project);await click('Open','dialog');await text('Git repository found','dialog');await shot('04-folder');await click('Use this folder','dialog');
  await text('Latest commit');await text('src/cart.js');await shot('05-project');
 });
 await step('a protected rule stops direct changes until the owner removes it',async()=>{
  await fill('.dz-page input[placeholder="src/price.js"]','src/cart.js');await fill('.dz-page input[maxlength="500"]','The total is never negative');
  await click('Add rule','.dz-page');await text('The total is never negative','.dz-page');
  // A test in the project can be chosen for the rule, and is missed once it is gone.
  await text('No test uses it yet','.dz-rule-test');await text('Draft a test for this rule','.dz-rule-test');
  const guard=join(project,'src/cart.test.js');writeFileSync(guard,"import {total} from './cart.js';\ntest('never below zero', () => {\n  total([]);\n});\n");
  const again=async()=>{await click('Projects','.dz-side');await click('shop','.dz-page')};
  await again();await fill('.dz-rule-test select[aria-label="Test for this rule"]',JSON.stringify(['src/cart.test.js','never below zero']));
  await text('A test guards this rule','.dz-rule-test');await pause(900);await js(`document.querySelector('.dz-rule-test').scrollIntoView({block:'center'})`);await shot('05-rule');
  rmSync(guard);await again();await text('The chosen test is gone','.dz-rule-test');
  await fill('.dz-rule-test select[aria-label="Test for this rule"]','');await text('No test uses it yet','.dz-rule-test');
  await click('New chat in this project');await mode('Execute');await ask('Apply the discount in the cart');
  await text('Your rules protect this file');await until('the refused task has ended',`const r=[...document.querySelectorAll('.dz-rail')].at(-1);return !!r&&/is-(completed|failed)/.test(r.className)`);assert.match(readFileSync(join(project,'src/cart.js'),'utf8'),/return sum;/);await text('No project file was changed','.dz-unchanged');
  await click('Projects','.dz-side');await click('shop','.dz-page');await until('rule listed',`const b=document.querySelector('.dz-page button[aria-label="Remove rule"]');if(b)b.click();return !!b`);await click('Remove rule','dialog');
  await until('rule removed',`return !document.querySelector('.dz-page button[aria-label="Remove rule"]')`);
 });
 await step('an edit and a commit wait for approval and really happen',async()=>{
  await click('New chat in this project');await mode('Execute');await ask('Apply the discount in the cart');
  await text('Edit src/cart.js','.dz-approval');await shot('06-approval');
  assert.match(readFileSync(join(project,'src/cart.js'),'utf8'),/return sum;/);
  await click('Approve','.dz-approval.is-pending');await text('Commit 1 file(s)','.dz-approval');
  assert.match(readFileSync(join(project,'src/cart.js'),'utf8'),/sum \* \(1 - rate\)/);
  await click('Approve','.dz-approval.is-pending');await text('applied and committed','.dz-md');await text('Not tested in this task','.dz-changes');await shot('07-done');
  assert.match(git('branch','--show-current'),/^dakzo\//);assert.equal(git('log','-1','--format=%s'),'Apply discount rate');assert.equal(git('log','-1','--format=%s','main'),'Start');
 });
 await step('the report of a task names its change, its commit and what is missing, and becomes a file',async()=>{
  await js(`document.querySelector('.dz-chat-head button[aria-label="Chat options"]').click()`);await click('Report of this task','.dz-chat-head');
  for(const x of ['src/cart.js','Apply discount rate','No test result is recorded','Files changed, but no test result is recorded','Commits exist only on this computer'])await text(x,'dialog');await shot('65-report');
  writeFileSync(join(project,'report.xml'),'<testsuite><testcase name="discount applies"/></testsuite>');await click('Read test results','dialog');await text('1 passed, 0 failed','dialog');rmSync(join(project,'report.xml'));
  await click('Save as a file','dialog');await text('Saved to','body');await click('Close','dialog');
 });
 await step('a handover for another AI is checked against the project when it returns',async()=>{
  const open=async()=>{await js(`document.querySelector('.dz-chat-head button[aria-label="Chat options"]').click()`);await click('Hand over to another AI','.dz-chat-head')};
  await open();const given=await until('handover',`return document.querySelector('.dz-handover')?.value`);
  assert.match(given,new RegExp(git('rev-parse','HEAD')));assert.match(given,/- src\/cart\.js/);assert.ok(!given.includes(project));
  await fill('.dz-handover-back',given.replace(/"src\/cart\.js":"\w{64}"/,`"src/cart.js":"${'0'.repeat(64)}"`));await click('Compare with the project','dialog');await text('Different here','dialog');await fill('.dz-handover-back',given.replace(/"checkpoint":"\w{32}"/,`"checkpoint":"${'0'.repeat(32)}"`));await click('Compare with the project','dialog');await text('It does not belong to a handover of this chat.','dialog');
  await fill('.dz-handover-back',given);await click('Compare with the project','dialog');await text('What it names matches your project','dialog');await text('It continues from the commit that was handed over.','dialog');await shot('07-handover');
  await click('Continue here with this answer','dialog');await until('draft',`return document.querySelector('.dz-composer textarea').value.startsWith('Another AI worked on this')`);await fill('.dz-composer textarea','');
 });
 // The smallest Word file: one stored entry, without compression.
  // The three parts every Word file has, packed without compression.
  const word=t=>{let whole=Buffer.alloc(0),list=Buffer.alloc(0);
   const parts=[['[Content_Types].xml','<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>'],
    ['_rels/.rels','<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>'],
    ['word/document.xml',`<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>${t}</w:t></w:r></w:p></w:body></w:document>`]];
   for(const [name,text] of parts){const n=Buffer.from(name),d=Buffer.from(text);let c=-1;for(const b of d){c^=b;for(let i=0;i<8;i++)c=c>>>1^(c&1?0xedb88320:0)}
    const at=Buffer.alloc(26);at.writeUInt16LE(20,0);at.writeInt32LE(~c,10);at.writeUInt32LE(d.length,14);at.writeUInt32LE(d.length,18);at.writeUInt16LE(n.length,22);
    const more=Buffer.alloc(14);more.writeUInt32LE(whole.length,10);
    list=Buffer.concat([list,Buffer.from('PK\x01\x02'),Buffer.from([20,0]),at,more,n]);whole=Buffer.concat([whole,Buffer.from('PK\x03\x04'),at,n,d])}
   const end=Buffer.alloc(18);end.writeUInt16LE(parts.length,4);end.writeUInt16LE(parts.length,6);end.writeUInt32LE(list.length,8);end.writeUInt32LE(whole.length,12);return Buffer.concat([whole,list,Buffer.from('PK\x05\x06'),end]).toString('base64')};
 await step('a document is read by a separate process that comes back after a crash',async()=>{
  const ask=async t=>{await click('New chat','.dz-side');await pause(200);await js(`const d=new DataTransfer();d.items.add(new File([Uint8Array.from(atob(arguments[0]),c=>c.charCodeAt(0))],'guests.docx'));const i=document.querySelector('.dz-composer input[type=file]');i.files=d.files;i.dispatchEvent(new Event('change',{bubbles:true}))`,word(t));
   await until('attached',`return document.querySelectorAll('.dz-composer .dz-chip').length===1`);await fill('.dz-composer textarea',`Who is in the list ${t.length}?`);await js(`document.querySelector('.dz-composer button[type=submit],.dz-composer .dz-send').click()`);
   for(let i=0;i<100;i++){if(JSON.stringify(await (await fetch('http://127.0.0.1:11434/log')).json()).includes(t))return;await pause(100)}assert.fail(`the AI never saw ${t}`)};
  await ask('Seats for Anna');
  if(win)execFileSync('powershell',['-NoProfile','-Command',`Get-CimInstance Win32_Process|?{$_.ExecutablePath -eq '${binary}' -and $_.CommandLine -like '*--document-worker*'}|%{Stop-Process -Id $_.ProcessId -Force}`]);else execFileSync('pkill',['-KILL','-f',`^[^ ]*${home.split('/').at(-1)}/dakzo-foundation --document-worker`]);
  await ask('Seats for Bernard');
  await click('Connected applications','.dz-side');await click('What happened','.dz-reader');await text('It ended unexpectedly','.dz-reader');await click('Test it','.dz-reader');await text('Ready','.dz-reader h2');await js(`document.querySelector('.dz-reader').scrollIntoView()`);await shot('09-reader');
 });
 await step('a chat changes a Word file and keeps the original',async()=>{
  await click('Security','.dz-side');await until('switch',`const r=[...document.querySelectorAll('.dz-perms .dz-perm')].find(r=>r.innerText.includes('Write and change Word and Excel files'));if(r)r.querySelector('[role=switch]').click();return !!r`);await click('Switch on','.dz-dialog');await until('dialog closed',`return !document.querySelector('.dz-dialog')`);
  await click('New chat','.dz-side');await pause(200);await js(`const d=new DataTransfer();d.items.add(new File([Uint8Array.from(atob(arguments[0]),c=>c.charCodeAt(0))],'offer.docx'));const i=document.querySelector('.dz-composer input[type=file]');i.files=d.files;i.dispatchEvent(new Event('change',{bubbles:true}))`,word('Our price is 100 EUR.'));
  await until('attached',`return document.querySelectorAll('.dz-composer .dz-chip').length===1`);await fill('.dz-composer textarea','Raise the price in the offer');await js(`document.querySelector('.dz-composer button[type=submit],.dz-composer .dz-send').click()`);
  await text('The price is 120 EUR now.','.dz-thread');await until('new file',`return document.body.innerText.includes('offer.docx')`);await shot('91-word');
  // A look and a picture go into the file as well.
  await js(`const d=new DataTransfer();const c=document.createElement('canvas');c.width=80;c.height=40;d.items.add(new File([Uint8Array.from(atob(c.toDataURL('image/png').split(',')[1]),x=>x.charCodeAt(0))],'logo.png'));const i=document.querySelector('.dz-composer input[type=file]');i.files=d.files;i.dispatchEvent(new Event('change',{bubbles:true}))`);
  await until('attached',`return document.querySelectorAll('.dz-composer .dz-chip').length>=1`);await fill('.dz-composer textarea','Give the offer a heading');await js(`document.querySelector('.dz-composer button[type=submit],.dz-composer .dz-send').click()`);
  await text('The offer has a heading and a picture now.','.dz-thread');
 });
 await step('limits for processor and memory reach the AI, and a night can be set',async()=>{
  const choose=(at,v)=>fill(at,v);
  const night=()=>js(`const b=[...document.querySelectorAll('.dz-page [role=switch]')].find(b=>(b.closest('label')??b.parentElement).innerText.includes('Work harder at night'));b?.click();return !!b`);
  await click('Settings','.dz-side');await until('budget',`return !!document.querySelector('select.dz-budget')`);await choose('select.dz-budget','gentle');await text('threads on a computer with','.dz-page');await choose('select.dz-reserve','1');
  await until('switch',`return [...document.querySelectorAll('.dz-page [role=switch]')].some(b=>(b.closest('label')??b.parentElement).innerText.includes('Work harder at night'))`);assert(await night());
  await until('hours',`return [...document.querySelectorAll('.dz-night input')].map(i=>i.value).join()==='23:00,07:00'`);await js(`document.querySelector('.dz-night').scrollIntoView({block:'center'})`);await shot('07-night');await night();await until('off',`return !document.querySelector('.dz-night')`);
  // A process with Ollama's name stands for the real one; only its priority changes.
  const {copyFileSync,mkdtempSync,rmSync}=await import('node:fs'),{spawn}=await import('node:child_process'),{tmpdir,getPriority}=await import('node:os');
  const place=mkdtempSync(tmpdir()+'/stand-in-');copyFileSync(win?process.execPath:'/bin/sleep',place+(win?'/ollama.exe':'/ollama'));const stand=spawn(place+(win?'/ollama.exe':'/ollama'),win?['-e','setTimeout(()=>{},300000)']:['300']);
  const nice=()=>getPriority(stand.pid);assert.equal(nice(),0);
  await click('New chat','.dz-side');await pause(200);await fill('.dz-composer textarea','With a gentle limit');await js(`document.querySelector('.dz-composer button[type=submit],.dz-composer .dz-send').click()`);
  let sent;for(let i=0;i<100&&!sent;i++){sent=(await (await fetch('http://127.0.0.1:11434/log')).json()).find(r=>JSON.stringify(r.messages??[]).includes('With a gentle limit'));await pause(100)}
  assert(sent?.options.num_thread>=1);
  for(let i=0;i<50&&nice()===0;i++)await pause(100);assert.equal(nice(),10,'Ollama steps back for other programs');
  await click('Settings','.dz-side');await until('budget',`return !!document.querySelector('select.dz-budget')`);await text('Now: Ollama steps back for other programs.','.dz-behind');await choose('select.dz-budget','');await choose('select.dz-reserve','');await text('Ollama decides by itself','.dz-page');
  const first=()=>js(`const b=[...document.querySelectorAll('.dz-page [role=switch]')].find(b=>(b.closest('label')??b.parentElement).innerText.includes('Other programs come first'));b?.scrollIntoView({block:'center'});b?.click();return !!b`);
  await shot('07-first');assert(await first());await until('changed',`return document.querySelector('.dz-behind').textContent.match(/still steps back|every other program/)`);await first();await text('Now: Ollama steps back','.dz-behind');stand.kill();rmSync(place,{recursive:true,maxRetries:20,retryDelay:100});
 });
 await step('text and files typed first follow the chosen project, and stay with it',async()=>{
  const state=()=>js(`return [document.querySelector('.dz-composer textarea').value,document.querySelectorAll('.dz-composer .dz-chip').length]`);
  const pick=async name=>{await click('Project','.dz-chat');await until(name,`const b=[...document.querySelectorAll('.dz-chat [role=menuitemradio]')].find(b=>b.innerText.trim()===arguments[0]);if(b)b.click();return !!b`,name);await pause(200)};
  await click('New chat','.dz-side');await pause(200);await fill('.dz-composer textarea','typed first');
  await js(`const d=new DataTransfer();d.items.add(new File(['hello'],'note.txt',{type:'text/plain'}));const i=document.querySelector('.dz-composer input[type=file]');i.files=d.files;i.dispatchEvent(new Event('change',{bubbles:true}))`);
  // Chosen at once, so the upload may still be running.
  await pick('shop');await until('file kept',`return document.querySelectorAll('.dz-composer .dz-chip').length===1`);assert.deepEqual(await state(),['typed first',1]);
  await pick('No project');assert.deepEqual(await state(),['',0]);
  await pick('shop');assert.deepEqual(await state(),['typed first',0]);
  await fill('.dz-composer textarea','');await pick('No project');
 });
 await step('tasks keep running in the background and can be cancelled',async()=>{
  await click('New chat','.dz-side');await ask('Write a long text');await text('word5','.dz-md');
  // A file added while an answer is written waits for the next message.
  await js(`const d=new DataTransfer();d.items.add(new File(['later'],'later.txt'));const i=document.querySelector('.dz-composer input[type=file]');i.files=d.files;i.dispatchEvent(new Event('change',{bubbles:true}))`);
  await text('later.txt','.dz-composer .dz-chips');await text('Files go with your next message','.dz-composer');await shot('08-next-file');await click('Remove later.txt','.dz-composer');
  await click('New chat','.dz-side');await ask('write a long text');await text('This task is already running','dialog');await pause(300);await shot('08-same-task');await click('Cancel','dialog');
  await until('text kept',`return document.querySelector('.dz-composer textarea').value==='write a long text'`);
  await ask('Another long text');await text('word3','.dz-md');
  await click('Active tasks','.dz-side');await until('two running',`return [...document.querySelectorAll('.dz-task')].filter(e=>e.innerText.includes('Running')).length===2`);await pause(300);await shot('08-tasks');
  await click('Cancel','.dz-page > .dz-task');await until('one left',`return [...document.querySelectorAll('.dz-task')].filter(e=>e.innerText.includes('Running')).length===1`);
 });
 await step('closing the app during a task reports it as interrupted and keeps its text',async()=>{
  await close();await open();await size(1180,820);await text('What should we work on?');
  await until('row',`const b=[...document.querySelectorAll('.dz-side .dz-chat-row button')].find(b=>/long text/i.test(b.innerText));if(b)b.click();return !!b`);
  await text('word3','.dz-md');
  await click('Active tasks','.dz-side');await text('Interrupted','.dz-task');
 });
 await step('an interrupted task goes on by itself once the owner chose that',async()=>{
  const flip=`const l=[...document.querySelectorAll('.dz-page label, .dz-page .dz-switch')].find(l=>l.innerText.includes('Continue interrupted tasks after a restart'));const b=l?.querySelector('input,button,[role=switch]')??l;if(!b)return false;b.click();return true`;
  await click('Settings','.dz-side');await until('switch',flip);await pause(400);
  await click('New chat','.dz-side');await ask('Write a very long text about restarts');await text('word5','.dz-md');
  await close();await open();
  await until('row again',`const b=[...document.querySelectorAll('.dz-side .dz-chat-row button')].find(b=>/about restarts/i.test(b.innerText));if(b)b.click();return !!b`);
  await until('it goes on',`return document.querySelector('.dz-chat')?.innerText.includes('Cancel')||[...document.querySelectorAll('.dz-chat button')].some(b=>b.innerText==='Cancel')`,40);
  await shot('09-goes-on');
  // It may finish before anybody could cancel it.
  await until('it ended',`const b=[...document.querySelectorAll('.dz-chat button')].find(b=>b.innerText.trim()==='Cancel');b?.click();return !b`);await click('Settings','.dz-side');await until('switch back',flip);
 });
 if(!win)await step('a separate guardian brings DAKZO back after a crash and leaves after a normal end',async()=>{
  const all=()=>readdirSync('/proc').filter(p=>/^\d+$/.test(p)).flatMap(p=>{try{const a=readFileSync(`/proc/${p}/cmdline`,'utf8').split('\0').filter(Boolean);return readlinkSync(`/proc/${p}/exe`)===realpathSync(binary)?[{pid:+p,args:a.slice(1)}]:[]}catch{return[]}});
  const guards=()=>all().filter(p=>p.args[0]==='--guardian'),apps=()=>all().filter(p=>!p.args.length||p.args.includes('--again'));
  const wait=async(what,f)=>{for(let i=0;i<150;i++){const v=f();if(v)return v;await pause(200)}throw Error(`${what}: ${JSON.stringify(all())}`)};
  const flip=`const l=[...document.querySelectorAll('.dz-page label, .dz-page .dz-switch')].find(l=>l.innerText.includes('Start DAKZO again after a crash'));const b=l?.querySelector('input,button,[role=switch]')??l;if(!b)return false;b.click();return true`;
  await click('Settings','.dz-side');await until('switch',flip);await wait('guardian',()=>guards().length===1);
  await until('off',flip);await wait('switched off',()=>!guards().length);await until('on',flip);
  const first=await wait('guardian again',()=>guards()[0]);
  const old=apps();assert.equal(old.length,1);process.kill(old[0].pid,'SIGKILL');try{await close()}catch{}
  const back=await wait('it is back',()=>apps().find(p=>p.pid!==old[0].pid&&p.args.includes('--again')));assert.deepEqual(back.args,['--again','1']);
  const second=await wait('a new guardian',()=>guards().find(p=>p.pid!==first.pid));
  process.kill(second.pid,'SIGKILL');process.kill(back.pid,'SIGKILL');await wait('both gone',()=>!apps().length);
  await open();await click('Notifications','.dz-side');await text('DAKZO ended unexpectedly and started again by itself','.dz-page');
  await wait('it guards',()=>guards()[0]);
  // The driver ends the program by force, so the window is closed as a person does it.
  execFileSync('python3',[fileURLToPath(new URL('./close-window.py',import.meta.url))],{env});await wait('closed',()=>!apps().length);
  await pause(5500);assert.deepEqual(all(),[],'a normal end stays an end');try{await close()}catch{}
  await open();await click('Settings','.dz-side');await until('switch off',flip);await wait('gone',()=>!guards().length);
 });
 await step('closed, DAKZO opens without a window for scheduled work and closes again',async()=>{
  const all=()=>win?JSON.parse(execFileSync('powershell',['-NoProfile','-Command',"ConvertTo-Json -Compress @(Get-CimInstance Win32_Process -Filter \"Name='dakzo-foundation.exe'\"|%{@{pid=$_.ProcessId;line=[string]$_.CommandLine}})"],{encoding:'utf8'})||'[]').filter(p=>p.line.includes(home)).map(p=>({pid:p.pid,args:p.line.replace(/^("[^"]*"|\S+)\s*/,'').split(/\s+/).filter(Boolean)}))
   :readdirSync('/proc').filter(p=>/^\d+$/.test(p)).flatMap(p=>{try{const a=readFileSync(`/proc/${p}/cmdline`,'utf8').split('\0').filter(Boolean);return readlinkSync(`/proc/${p}/exe`)===realpathSync(binary)?[{pid:+p,args:a.slice(1)}]:[]}catch{return[]}});
  const guards=()=>all().filter(p=>p.args[0]==='--guardian'),apps=()=>all().filter(p=>!p.args.length||p.args.includes('--background')&&p.args[0]!=='--guardian');
  const wait=async(what,f)=>{const from=Date.now();for(;;){const v=f();if(v)return v;if(Date.now()-from>(win?120_000:60_000))throw Error(`${what}: ${JSON.stringify(all())}`);await pause(win?500:200)}};
  const flip=`const b=document.querySelector('[role=switch][aria-label="Do scheduled work while DAKZO is closed"]');if(!b)return false;b.click();return true`,is=v=>until(`switch ${v}`,`return document.querySelector('[role=switch][aria-label="Do scheduled work while DAKZO is closed"]')?.getAttribute('aria-checked')===arguments[0]`,String(v));
  const {DatabaseSync}=await import('node:sqlite'),file=join(home,String(readdirSync(home,{recursive:true}).find(f=>/(^|[\\/])assistant\.sqlite$/.test(String(f)))));
  const db=(sql,...a)=>{const d=new DatabaseSync(file,{timeout:20_000});try{const q=d.prepare(sql);return sql.startsWith('SELECT')?q.all(...a):q.run(...a)}finally{d.close()}};
  await click('Settings','.dz-side');await until('switch',flip);await is(true);
  db("INSERT INTO schedules(id,name,prompt,mode,kind,minutes,weekday,catch_up,enabled,next_ms,created_ms) VALUES('closed-work','Work while closed','Say hello','ask','once',0,0,1,1,?,0)",Date.now()+(win?25_000:12_000));
  const old=apps();assert.equal(old.length,1);
  if(win)execFileSync('taskkill',['/PID',String(old[0].pid)],{stdio:'ignore'});else execFileSync('python3',[fileURLToPath(new URL('./close-window.py',import.meta.url))],{env});
  await wait('closed',()=>!apps().some(p=>p.pid===old[0].pid));try{await close()}catch{}
  await wait('it waits',()=>guards().length===1||apps().length===1);
  const back=await wait('opened for the work',()=>apps()[0]);assert.deepEqual(back.args,['--background','--due']);
  await wait('closed again by itself',()=>!apps().length);
  const runs=db("SELECT r.status FROM runs r JOIN schedules s ON s.conversation_id=r.conversation_id WHERE s.id='closed-work'").map(r=>r.status);assert.deepEqual(runs,['completed']);
  await wait('nothing is left to wait for',()=>!all().length);
  // Work far ahead: the small process waits, and leaves when DAKZO is opened.
  db("UPDATE schedules SET enabled=1,next_ms=? WHERE id='closed-work'",Date.now()+7_200_000);
  await open();const now=apps()[0];if(win)execFileSync('taskkill',['/PID',String(now.pid)],{stdio:'ignore'});else execFileSync('python3',[fileURLToPath(new URL('./close-window.py',import.meta.url))],{env});
  await wait('closed',()=>!apps().length);try{await close()}catch{}
  await wait('it waits for later work',()=>guards().length===1);await pause(3000);assert.equal(all().length,1);
  await open();await wait('nobody waits beside an open DAKZO',()=>!guards().length);
  db("DELETE FROM conversations WHERE id=(SELECT conversation_id FROM schedules WHERE id='closed-work')");db("DELETE FROM schedules WHERE id='closed-work'");
  await click('Settings','.dz-side');await until('switch',flip);await is(false);
 });
 await step('the rights of DAKZO and of its reader are what the system says',async()=>{
  await click('Security','.dz-side');await text('Administrator rights','.dz-rights');
  if(win)await text('DAKZO runs','.dz-rights');else await text(process.getuid()?'DAKZO runs without administrator rights.':'DAKZO runs as administrator now.','.dz-rights');
  await text('gave up further rights before it opened anything','.dz-rights');
  if(win){await click('Set up WSL as administrator','.dz-rights');await text('wsl.exe --install --no-distribution','dialog');await click('Cancel','dialog')}else await text('On Windows one single step','.dz-rights');
  await js(`document.querySelector('.dz-rights').scrollIntoView({block:'center'})`);await pause(400);assert.ok(await js(`const r=document.querySelector('.dz-rights').getBoundingClientRect();return r.top>=0&&r.top<innerHeight`),'the section is in view');await shot('131-rights');
  await click('Settings','.dz-side');
  if(win){await fill('.dz-cap','50');await until('saved',`return document.querySelector('.dz-cap')?.value==='50'`);await fill('.dz-cap','')}else await text('An exact limit in percent is available on Windows only.','.dz-page');
 });
 await step('every page opens',async()=>{
  for(const [name,expected] of [['History','Search titles'],['Scheduled tasks','No scheduled tasks'],['Files & artifacts','Report Apply the discount'],['Connected applications','127.0.0.1:11434'],['Memory','Nothing remembered yet'],['Notifications','Interrupted work'],['Dashboard','Recent chats'],['Settings','Accent colour']]){await click(name,'.dz-side');await text(expected,'.dz-page');await pause(150);await shot(`09-${name.toLowerCase().replace(/\W+/g,'-')}`)}
 });
 await step('an app on this computer is tested in a real browser after approval',async()=>{
  const app=createServer((q,r)=>r.setHeader('content-type','text/html').end('<title>Greeter</title><body style="font:20px sans-serif;padding:40px"><label>Name <input></label> <button onclick="out.textContent=\'Hello \'+document.querySelector(\'input\').value">Greet</button><p id=out></p>'));
  await new Promise(done=>app.listen(0,'127.0.0.1',done));
  try{
   await click('Projects','.dz-side');await click('shop','.dz-page');await click('New chat in this project','.dz-page');
   await mode('Execute');await ask(`Test the page http://127.0.0.1:${app.address().port}/`);
   await text('2. Click “Greet”','.dz-approval');await shot('25-browser-approval');await click('Approve','.dz-approval.is-pending');
   await text('The form works.','.dz-md');await text('browser-test.png','.dz-changes');await shot('26-browser-done');
   await click('browser-test.png','.dz-changes');await until('screenshot shown',`return [...document.querySelectorAll('.dz-page img')].some(i=>i.naturalWidth>1000)`);await shot('27-browser-shot');
  }finally{app.close()}
 });
 await step('a critical commit shows the second review and says that independent ones are missing',async()=>{
  await click('Projects','.dz-side');await click('shop','.dz-page');await click('New chat in this project','.dz-page');await mode('Execute');await ask('Add a login check');
  await click('Approve','.dz-approval.is-pending');await text('Second look: critical change','.dz-review');await text('Any password is accepted.','.dz-review');await text('not independent','.dz-review');await text('Independent reviews still missing: 2','.dz-review');
  await js(`document.querySelector('.dz-review').scrollIntoView({block:'center'})`);await shot('28-review');
  const head=git('rev-parse','HEAD');await click('Reject','.dz-approval.is-pending');await text('I will correct it.','.dz-md');assert.equal(git('rev-parse','HEAD'),head);
  git('reset','-q');rmSync(join(project,'src/login.js'));
 });
 await step('a schedule and a memory are saved',async()=>{
  await click('Scheduled tasks','.dz-side');await click('New schedule','.dz-page');await fill('dialog input[maxlength]','Evening review');await fill('dialog textarea','Review my changes');await click('Save','dialog');await text('Every day at 09:00');
  await click('Memory','.dz-side');await click('Add memory','.dz-page');await fill('dialog textarea','I prefer short answers');await click('Save','dialog');await text('I prefer short answers');
 });
 await step('a roadmap runs its steps in order',async()=>{
  await click('Roadmaps','.dz-side');await click('New roadmap','.dz-page');await fill('dialog input[maxlength]','Release check');await click('Add step','dialog');await fill('dialog fieldset .dz-step-check','The parts are named');
  for(const [n,name,work] of [[0,'Look','Give me an overview'],[1,'Summarise','Give me a summary']]){await fill(`dialog fieldset:nth-of-type(${n+1}) input[maxlength]`,name);await fill(`dialog fieldset:nth-of-type(${n+1}) textarea`,work)}
  await shot('16-roadmap-edit');await click('Save','dialog footer');await text('Not started','.dz-goal');await click('Start','.dz-goal');await text('2 of 2 steps done','.dz-goal');await shot('17-roadmap');
  const first='.dz-goal:not(.dz-goal ~ .dz-goal)';await click('Open check','.dz-goal');await text('Check whether a finished piece of work','.dz-thread');await click('Roadmaps','.dz-side');
  await click('Options','.dz-goal');await click('Use again','.dz-goal');await fill('dialog input[maxlength]','Next release');await click('Save','dialog footer');await text('Next release','.dz-goal');
  await click('Options',first);await click('Priority, deadline and repeats',first);await fill('dialog select','1');await fill('dialog .dz-retries','3');await fill('dialog input[type=datetime-local]','2020-01-02T10:00');await shot('17-urgency');await click('Save','dialog footer');await text('High','.dz-goal');await text('due','.dz-goal');
  await click('Options',first);await click('Edit',first);await fill('dialog input[maxlength]','Second release');await click('Save','dialog footer');await text('Second release','.dz-goal');
  await click('Options',first);await click('Earlier versions',first);await text('Next release','dialog');await shot('17-versions');await click('Use this version','dialog');await until('the earlier name in the editor',`return document.querySelector('dialog input[maxlength]')?.value==='Next release'`);await click('Cancel','dialog footer');await shot('17-roadmaps');
 });
 await step('chats are imported once, with secrets hidden',async()=>{
  mkdirSync(join(home,'Downloads'),{recursive:true});
  writeFileSync(join(home,'Downloads','claude-export.json'),JSON.stringify([{uuid:'a',name:'Trip to Lisbon',created_at:'2025-05-01T10:00:00Z',updated_at:'2025-05-01T10:01:00Z',chat_messages:[{sender:'human',text:'My token is ghp_abcdefghijklmnopqrstuvwxyz0123',created_at:'2025-05-01T10:00:00Z'},{sender:'assistant',text:'Pack light.',created_at:'2025-05-01T10:01:00Z'}]}]));
  await click('History','.dz-side');await click('Import chats','.dz-page');await click('claude-export.json','dialog');await text('Secrets will be hidden','dialog');await shot('19-import');await click('Import','dialog footer');await text('Chats imported: 1','.dz-toasts');
  await click('Import chats','.dz-page');await click('claude-export.json','dialog');await text('Already imported','dialog');assert.ok(await js(`return [...document.querySelectorAll('dialog footer button')].at(-1).disabled`));await key('Escape');await js(`document.querySelector('dialog')?.dispatchEvent(new Event('cancel',{cancelable:true}))`);
  await click('Trip to Lisbon','.dz-page');await text('Pack light.','.dz-thread');await text('Imported from Claude','.dz-thread');
  assert.ok(!(await js(`return document.querySelector('.dz-thread').innerText`)).includes('ghp_abc'));
 });
 await step('files inside an export come along',async()=>{
  writeFileSync(join(home,'Downloads','with-files.json'),JSON.stringify([{uuid:'f1',name:'Recipe with a list',chat_messages:[{sender:'human',text:'Read my list',attachments:[{file_name:'shopping.md',extracted_content:'# Flour and salt'}],files:[{file_name:'cake.png'}]},{sender:'assistant',text:'Two things.'}]}]));
  await click('History','.dz-side');await click('Import chats','.dz-page');await click('with-files.json','dialog');await text('Files that come along: 1','dialog');await text('Files that are not in the export: 1','dialog');await click('Import','dialog footer');await text('Chats imported: 1, with 1 files','.dz-toasts');
  await click('Recipe with a list','.dz-page');await text('shopping.md','.dz-thread');await text('[File not imported: cake.png]','.dz-thread');await shot('108-import-files');
 });
 await step('contradicting memories wait for a choice and a changed file is flagged',async()=>{
  const add=async(value,file)=>{await click('Add memory','.dz-page');await fill('dialog textarea',value);if(file){await js(`const s=document.querySelectorAll('dialog select')[1];s.dataset.scope='';`);await fill('dialog select[data-scope]',await js(`return [...document.querySelectorAll('dialog select')[1].options].find(o=>o.text==='shop').value`));await fill('dialog .dz-paths',file)}await click('Save','dialog');await text(value,'.dz-page')};
  await click('Memory','.dz-side');await add('VAT is 19 percent');await add('VAT is 21 percent','package.json');await text('These may contradict each other','.dz-page');await pause(250);await shot('20-memory-conflict');
  await js(`[...document.querySelectorAll('.dz-conflict .dz-list-row')].find(r=>r.innerText.includes('21 percent')).querySelector('button').click()`);await text('Replaced (1)','.dz-page');
  const before=readFileSync(join(project,'package.json'));writeFileSync(join(project,'package.json'),'{"name":"shop","version":"2.0.0"}\n');
  await click('History','.dz-side');await click('Memory','.dz-side');await text('May be outdated. Changed since saving: package.json','.dz-page');await pause(250);await shot('21-memory-stale');await click('Still right','.dz-page');await text('Reliable: its files are unchanged','.dz-page');
  await add('In Python always use tabs');await add('Use tabs in Python');await text('These say the same','.dz-page');await shot('29-memory-twins');await click('Keep this one','.dz-page');await until('joined',`return !document.querySelector('.dz-page').innerText.includes('These say the same')`);
  await until('flag cleared',`return !document.querySelector('.dz-page').innerText.includes('May be outdated')`);writeFileSync(join(project,'package.json'),before);
 });
 await step('rules clash by what they are about, a past rule rests, and a lesson keeps its cause',async()=>{
  const add=async(kind,sentence,more)=>{await click('Add memory','.dz-page');await fill('dialog textarea',sentence);await fill('dialog select',kind);if(kind==='rule')await js(`document.querySelector('dialog .dz-more').open=true`);for(const [k,v] of Object.entries(more))await fill(`dialog .dz-more-${k}`,v)};
  await add('rule','Couriers are paid weekly',{about:'Courier payment',value:'weekly',origin:'Contract of 2024',until:'2020-12-31'});await pause(250);await shot('30-rule-details');await click('Save','dialog');await text('No longer in force, so it is not used.','.dz-page');
  await add('rule','Drivers get their money each month',{about:'Courier payment'});await click('Save','dialog');await text('Say both what the rule is about and its value','.dz-toasts');await fill('dialog .dz-more-value','monthly');await click('Save','dialog');await text('Drivers get their money each month','.dz-page');
  assert.equal(await js(`return document.querySelector('.dz-page').innerText.includes('These may contradict each other')`),false);
  await add('rule','Riders receive wages daily',{about:'The courier payment',value:'daily'});await click('Save','dialog');await text('These may contradict each other','.dz-page');await shot('30-rule-conflict');
  await js(`[...document.querySelectorAll('.dz-conflict .dz-list-row')].find(r=>r.innerText.includes('each month')).querySelector('.dz-btn,button').click()`);await until('settled',`return !document.querySelector('.dz-page').innerText.includes('These may contradict each other')`);
  await add('lesson','Start the server before the page tests',{problem:'Page tests found nothing',cause:'The server was not running',tries:'Waiting longer\nAnother browser'});await click('Save','dialog');await text('Start the server before the page tests','.dz-page');
  await js(`document.querySelectorAll('.dz-page .dz-list-row .dz-more').forEach(d=>d.open=true)`);await text('Waiting longer · Another browser','.dz-page');await text('Contract of 2024','.dz-page');await shot('30-lesson');
 });
 await step('a project check finds a seeded problem and hands it to a chat',async()=>{
  writeFileSync(join(project,'src','config.js'),'// settings\nexport const password = "hunter2hunter2";\n');writeFileSync(join(project,'src','use.js'),"import {password} from './config';\nimport {total} from './cart';\nfunction leftOver() {}\n");
  await click('Projects','.dz-side');await click('shop','.dz-page');await click('Check now','.dz-page');await text('Possible password or key in a file','.dz-findings');await text('src/config.js:2','.dz-findings');await text('Probably unused: leftOver','.dz-findings');await text('src/use.js:3','.dz-findings');
  assert.ok(!(await js(`return document.body.innerText`)).includes('hunter2'));await js(`document.querySelector('.dz-findings').scrollIntoView({block:'center'})`);await shot('23-check');await click('Options','.dz-findings .dz-list-row');await click('Ignore','.dz-findings [role=menu]');await text('Ignored: 1','.dz-page');rmSync(join(project,'src','use.js'));
  await click('Options','.dz-findings .dz-list-row');await click('Ask DAKZO about it','.dz-findings [role=menu]');await until('question ready',`return document.querySelector('.dz-composer textarea')?.value.includes('src/config.js:2')`);await fill('.dz-composer textarea','');
  await click('Projects','.dz-side');await click('shop','.dz-page');await click('Options','.dz-findings .dz-list-row');await click('Ignore','.dz-findings [role=menu]');await text('Ignored: 2','.dz-page');
  assert.equal(await js(`return [...document.querySelectorAll('.dz-page')].some(e=>e.innerText.includes('No problems found'))`),false,'Ignored findings must not look like a clean check');
  await click('Ignored: 2','.dz-page');await text('src/config.js:2','.dz-findings');await text('src/use.js:3','.dz-findings');
  assert.equal(await js(`return [...document.querySelectorAll('.dz-page')].some(e=>e.innerText.includes('No problems found'))`),false,'The ignored findings view must not look like a clean check');
  await click('Back to open problems','.dz-page');rmSync(join(project,'src','config.js'));
 });
 await step('the daily summary counts recorded work',async()=>{
  await click('Dashboard','.dz-side');await text('Files changed','.dz-day');
  const facts=()=>js(`return Object.fromEntries([...document.querySelectorAll('.dz-day>div')].map(d=>[d.children[0].innerText,+d.children[1].innerText]))`),f=await facts();
  assert.ok(f.Completed>3&&f['Files changed']===2&&f.Commits===1&&f['Rejected by you']===1&&f['Not finished']>=1,JSON.stringify(f));await shot('22-summary');
  await click('Previous day','.dz-page');await text('No finished tasks on this day','.dz-page');await click('Next day','.dz-page');await until('today again',`return [...document.querySelectorAll('.dz-day>div')].some(d=>d.innerText.startsWith('Completed')&&!d.innerText.endsWith('0'))`);
 });
 await step('a power profile is chosen, explained and kept',async()=>{
  await click('Settings','.dz-side');const pick=async v=>{await js(`const e=[...document.querySelectorAll('.dz-page select')].find(e=>[...e.options].some(o=>o.value==='saver'));e.dataset.pick='power';e.scrollIntoView({block:'center'})`);await fill('[data-pick=power]',v)};
  await until('profile',`return [...document.querySelectorAll('.dz-page option')].some(o=>o.value==='saver')`);await pick('unattended');await text('No Windows power setting is changed.','.dz-page');await text('Pause when the computer gets this hot','.dz-page');await pause(300);await shot('29-power');
  await pick('saver');await text('wait until you plug in','.dz-page');await click('Dashboard','.dz-side');await click('Settings','.dz-side');await text('wait until you plug in','.dz-page');await pick('');await text('sleeps as usual','.dz-page');
 });
 await step('two corrections become a suggestion that changes nothing until accepted',async()=>{
  const answered=n=>until('answer',`const b=[...document.querySelectorAll('.dz-chat button[aria-label="Regenerate"]')].at(-1);return !!b&&!b.disabled&&!document.querySelector('.dz-chat .is-streaming')`);
  const chosen=n=>until('understood',`return [...document.querySelectorAll('.dz-chat')].some(e=>e.innerText.includes('Automatic mode chose')||e.querySelector('button[aria-label="Regenerate"]:not(:disabled)'))`);
  for(const what of ['Sketch the start page','Please sketch the footer']){
   await click('New chat','.dz-side');await mode('Automatic');await ask(what);await chosen();await answered();
   await mode('Plan');await js(`[...document.querySelectorAll('.dz-chat button[aria-label="Regenerate"]')].at(-1).click()`);await pause(300);await answered();
  }
  const learned='.dz-idea';await click('Settings','.dz-side');await click('Compare versions now','.dz-page');await text('begin with “sketch”',learned);await text('Fixed examples: 59 of 59, before 59',learned);
  await text('Do whole tasks turn out better?','.dz-whole');await text('Questions, plans and reviews','.dz-whole');await text('asked again (','.dz-whole');await js(`document.querySelector('.dz-whole').scrollIntoView({block:'center'})`);await pause(300);await shot('112-whole-tasks');
  await js(`document.querySelector('.dz-idea').scrollIntoView({block:'center'})`);await pause(400);await shot('23-learning');
  await click('Accept',learned);await until('accepted',`return !document.querySelector('.dz-idea')&&!!document.querySelector('button[aria-label="Forget “sketch”"]')`);
  await click('New chat','.dz-side');await mode('Automatic');await ask('Sketch the menu');await text('Automatic mode chose Plan','.dz-chat');await answered();
 });
 await step('a saved prompt is inserted and a backup restores a deleted chat',async()=>{
  await click('New chat','.dz-side');await click('Saved prompts','.dz-composer');await click('New prompt','dialog');await fill('dialog input','Greeting');await fill('dialog textarea','Prompt text here');await click('Save','dialog');await click('Insert','dialog');
  await until('inserted',`return document.querySelector('.dz-composer textarea').value==='Prompt text here'`);await fill('.dz-composer textarea','');
  await click('Settings','.dz-side');await click('Back up now','.dz-page');await text('Made by you','.dz-page');await text('free on this disk','.dz-page');await js(`[...document.querySelectorAll('.dz-settings h2')].find(h=>h.innerText==='Startup and background work').scrollIntoView()`);await shot('18-system');
  await until('copy menu',`const r=[...document.querySelectorAll('.dz-list-row')].find(r=>r.innerText.includes('Made by you'));const b=r?.querySelector('[aria-haspopup]');b?.click();return !!b`);await click('Copy to Downloads','.dz-page [role=menu]');
  await fill('dialog .dz-password','correct horse');await shot('24-protect');await fill('dialog .dz-again','correct horse');await click('Copy','dialog footer');await text('Protected by a password','.dz-page');
  await click('Memory','.dz-side');await until('memory menu',`const r=[...document.querySelectorAll('.dz-list-row')].find(r=>r.innerText.includes('I prefer short answers'));const b=r?.querySelector('[aria-haspopup]');b?.click();return !!b`);await click('Forget','.dz-page [role=menu]');await click('Forget','dialog footer');
  await until('memory gone',`return !document.querySelector('.dz-page').innerText.includes('I prefer short answers')`);
  await click('Settings','.dz-side');await until('restore menu',`const r=[...document.querySelectorAll('.dz-list-row')].find(r=>r.innerText.includes('Protected by a password'));const b=r?.querySelector('[aria-haspopup]');b?.click();return !!b`);await click('Restore','.dz-page [role=menu]');await fill('dialog input[type=password]','wrong password');await click('Restore','dialog footer');await text('The password is wrong','.dz-toasts');await fill('dialog input[type=password]','correct horse');await click('Restore','dialog footer');await text('Backup restored','.dz-toasts');
  await click('Memory','.dz-side');await text('I prefer short answers','.dz-page');
 });
 await step('every backup also goes to a second place, sealed, and comes back from there',async()=>{
  const usb=join(home,'usb');mkdirSync(usb);
  const when=async(what,check)=>{for(let n=0;n<200;n++){if(check())return;await pause(100)}throw Error(`Timed out: ${what}`)};
  await click('Settings','.dz-side');await click('Choose a folder','.dz-outside');await fill('dialog [aria-label="Folder path"]',usb);await click('Open','dialog');await text('No subfolders here','dialog');await click('Use this folder','dialog');
  await fill('dialog .dz-password','a long password');await fill('dialog .dz-again','a long password');await shot('24-outside-password');await click('Start copying','dialog');await text('Copies go to','.dz-outside');
  const all=()=>readdirSync(join(usb,'DAKZO backups'));assert.equal(all().length,1);assert.equal(readFileSync(join(usb,'DAKZO backups',all()[0])).subarray(0,12).toString(),'DAKZO-SEAL-1');
  await click('Back up now','.dz-page');await until('two backups',`return [...document.querySelectorAll('.dz-list-row')].filter(r=>r.innerText.includes('Made by you')).length>=2`);await click('Copy now','.dz-outside');await when('the new one is there too',()=>all().length===2);await text('In the second place','.dz-page');
  await js(`document.querySelector('.dz-outside').scrollIntoView({block:'center'})`);await shot('24-outside');
  renameSync(usb,usb+'-away');const made=()=>js(`return [...document.querySelectorAll('.dz-list-row')].filter(r=>r.innerText.includes('Made by you')).length`),before=await made();await click('Back up now','.dz-page');await until('another backup',`return [...document.querySelectorAll('.dz-list-row')].filter(r=>r.innerText.includes('Made by you')).length>arguments[0]`,before);await click('Copy now','.dz-outside');await text('cannot be reached','.dz-outside');renameSync(usb+'-away',usb);await click('Copy now','.dz-outside');await until('the warning is gone',`return !document.querySelector('.dz-outside').innerText.includes('cannot be reached')`);
  await click('Stop copying','.dz-outside');await click('Stop copying','dialog footer');await text('Choose a folder','.dz-outside');assert.equal(all().length,3);
 });
 await step('storage names models and a project moves to another place as one sealed file',async()=>{
  const moved=join(home,'moved');mkdirSync(moved);
  await click('Settings','.dz-side');await text('AI models','.dz-space');await text('Last used','.dz-models');await click('Remove model','.dz-models');await text('Other programs that use it lose it too','dialog');await click('Cancel','dialog');
  await js(`document.querySelector('.dz-moving').scrollIntoView()`);await click('Save as a file','.dz-moving');await text('sealed with a password','dialog');await fill('dialog .dz-password','moving password');await fill('dialog .dz-again','moving password');await click('Save as a file','dialog footer');
  await until('saved',`const d=[...document.querySelectorAll('dialog')].at(-1);if(d?.innerText.includes('Continue without them'))[...d.querySelectorAll('button')].find(b=>b.innerText==='Continue without them').click();return document.querySelector('.dz-moving')?.innerText.includes('Open a project file as a new project')&&!d`);
  await shot('12-moving');
  renameSync(join(home,'Downloads','shop.dakzo-project'),join(home,'Downloads','shop two.dakzo-project'));await click('Memory','.dz-side');await click('Settings','.dz-side');
  await click('Open a project file as a new project','.dz-moving');await until('the file is offered',`return document.querySelector('dialog select')?.value==='shop two.dakzo-project'`);await fill('dialog .dz-password','moving password');await click('Choose a folder','dialog');await text('Parent folder','dialog');
  await fill('dialog [aria-label="Folder path"]',moved);await click('Open','dialog');await until('listed',`return document.querySelector('dialog .dz-browser')?.innerText.includes('No subfolders here')`);await click('Use this folder','dialog');await text('A new folder is made in','dialog');await click('Open','dialog footer');
  await until('closed',`return !document.querySelector('dialog')`);await until('two projects',`return document.querySelectorAll('.dz-moving .dz-list-row').length===2`);
  const log=dir=>execFileSync('git',['-C',dir,'log','--format=%H'],{env,encoding:'utf8'});assert.equal(log(join(moved,'shop two')),log(project));
  await js(`document.querySelector('.dz-moving').scrollIntoView()`);await shot('12-moved');
 });
 await step('a cancelled answer is continued from its records',async()=>{
  await click('New chat','.dz-side');await ask('Tell me one long tale');await text('word5 ','.dz-chat');await click('Cancel','.dz-chat');await text('Continue','.dz-stopped');await pause(500);await shot('27-stopped');await click('Continue','.dz-stopped');await text('I went on from where it stopped.','.dz-chat');
 });
 await step('the model was loaded ahead when typing began',async()=>{assert.ok(await (await fetch('http://127.0.0.1:11434/loads')).json()>=1)});
 await step('a chat is summarised and found by its summary',async()=>{
  await click('New chat','.dz-side');await ask('Give me an overview once more');await until('answered',`return !document.querySelector('[aria-busy=true]')&&!!document.querySelector('.dz-code .tk-k')`);
  await click('Chat options','.dz-chat-head');await click('Summarise','.dz-chat-head');await text('You asked for an overview of the shop.','.dz-summary');await until('the summary is in view',`const r=document.querySelector('.dz-summary').getBoundingClientRect(),s=document.querySelector('.dz-scroll').getBoundingClientRect();return r.top>=s.top&&r.bottom<=s.bottom`);await shot('25-summary');
  await click('History','.dz-side');await fill('.dz-search','You asked for');await text('You asked for an overview of the shop.','.dz-row-summary');await until('only the matching chat',`return document.querySelectorAll('.dz-page .dz-chat-row').length===1`);await fill('.dz-history-project','-');await text('You asked for an overview','.dz-row-summary');await shot('26-history');
  const toggle=()=>js(`const b=document.querySelector('.dz-page [role=switch][aria-label="Find by meaning"]');b.scrollIntoView({block:'center'});b.click()`);
  await click('Settings','.dz-side');await text('embed-double:latest is used.','.dz-meaning');await toggle();await until('it is off',`return !document.querySelector('.dz-meaning')`);await toggle();await until('everything was read',`const e=document.querySelector('.dz-meaning');return !!e&&!e.innerText.includes('Reading')&&!/ 0 parts/.test(e.innerText)`);await until('how much of each project was read',`return /\\d+ of \\d+ files read/.test(document.querySelector('.dz-page').innerText)`);await shot('29-meaning-setting');
  await click('History','.dz-side');await fill('.dz-search','A holiday in Portugal');await text('Trip to Lisbon','.dz-related');await shot('28-meaning');
 });
 await step('Arabic is right to left, French and dark theme apply',async()=>{
  await click('Settings','.dz-side');await click('العربية','.dz-page');await until('rtl',`return document.documentElement.dir==='rtl'`);await click('داكن','.dz-page');
  await click('محادثة جديدة','.dz-side');await fill('.dz-composer textarea','مرحبا كيف حالك؟');await click('إرسال','.dz-composer');await text('رد تجريبي','.dz-md');await pause(500);await shot('10-arabic-dark');
  await click('الإعدادات','.dz-side');await click('Français','.dz-page');await text('Réglages','.dz-page');await click('English','.dz-page');await click('Light','.dz-page');
 });
 await step('search, shortcuts and narrow layout',async()=>{
  await key('k',{ctrlKey:true});await until('search field focused',`return document.activeElement?.getAttribute('role')==='combobox'`);await fill('dialog input','discount');await text('Apply the discount','.dz-results');await shot('11-palette');await key('Enter');await text('applied and committed','.dz-md');
  await size(430,800);await key('b',{ctrlKey:true});await until('drawer closed',`return !document.querySelector('.dz-side')`);await pause(300);await shot('12-narrow');
  assert.equal(await js('return document.documentElement.scrollWidth<=window.innerWidth'),true);await size(1180,820);await key('b',{ctrlKey:true});
 });
 await serviceSteps({step,click,text,until,js,fill,shot,pause,project,git,home});
 await workSteps({step,click,text,until,js,fill,shot,pause,project,git,home,ask,mode,open,close,key});
 await accessibilitySteps({step,js,wd:(m,path,body)=>wd(m,`/session/${session}${path}`,body),click,until,size,pause,key,ask,mode,shot,project});
 await step('requirement status lists all 235',async()=>{
  await click('Settings','.dz-side');await click('Requirement status','.dz-page');await until('rows',`return document.querySelectorAll('.dz-req').length===235`);await fill('.dz-page input[type=search]','R06-04');await until('one row',`return document.querySelectorAll('.dz-req').length===1`);await js(`document.querySelector('.dz-req').open=true`);await shot('19-quality');
 });
 await step('the original dashboard still works as the Engine room',async()=>{
  await click('Settings','.dz-side');await click('Open Engine room','.dz-page');await text('v0.2.0 · controlled development','.engine-room');await text('Connected','.engine-room');await pause(400);assert.equal(await js(`return getComputedStyle(document.querySelector('.development-panel input')).backgroundColor`),'rgb(15, 25, 40)');await shot('13-engine');
 });
 await step('a damaged chat file is rescued with its chats',async()=>{
  await close();await pause(500);
  const file=execFileSync(process.execPath,['-e',`const {readdirSync}=require('node:fs'),{join}=require('node:path');const f=readdirSync(process.argv[1],{recursive:true}).filter(f=>/(^|[\\\\/])assistant\\.sqlite$/.test(f));if(f.length!==1)throw Error('found '+f);process.stdout.write(join(process.argv[1],f[0]))`,home],{encoding:'utf8'});
  // The page of one index is overwritten, as a bad disk sector would do.
  const {DatabaseSync}=await import('node:sqlite'),db=new DatabaseSync(file);db.exec('PRAGMA wal_checkpoint(TRUNCATE)');const page=db.prepare(`SELECT rootpage FROM sqlite_schema WHERE name='messages_conversation'`).get().rootpage,size=db.prepare('PRAGMA page_size').get().page_size,chats=db.prepare('SELECT COUNT(*) AS n FROM conversations').get().n;db.close();
  const disk=openSync(file,'r+');writeSync(disk,Buffer.alloc(size,0xAA),0,size,(page-1)*size);closeSync(disk);
  await open();await text('Save what can still be read','.dz-rescue');await text('Go back to the backup of','.dz-rescue');await shot('28-rescue');
  await click('Go on','.dz-boot');await text('Everything could be read.','.dz-toasts');await until('chats are back',`return document.querySelectorAll('.dz-side a,.dz-side button').length>12`);
  const after=new DatabaseSync(file,{readOnly:true});assert.equal(after.prepare('SELECT COUNT(*) AS n FROM conversations').get().n,chats);after.close();
  await click('Notifications','.dz-side');await text('Saved data was rescued','.dz-page');
 });
 await step('encryption hides the saved data, opens by itself and needs the code under another account',async()=>{
  const {readdirSync,readFileSync,statSync,unlinkSync}=await import('node:fs'),{join,basename,dirname}=await import('node:path');
  const all=readdirSync(home,{recursive:true}).map(f=>join(home,String(f))),data=dirname(all.find(f=>basename(f)==='assistant.sqlite'));
  const plain=()=>readdirSync(data,{recursive:true}).map(f=>join(data,String(f))).filter(f=>statSync(f).isFile()&&/overview of the shop|SQLite format 3/.test(readFileSync(f,'latin1'))).map(f=>basename(f));
  assert.ok(plain().includes('assistant.sqlite'));const chats=await js(`return document.querySelectorAll('.dz-side .dz-chat-row').length`);assert.ok(chats>0);
  await click('Settings','.dz-side');await click('Turn on encryption','.dz-vault');await text('Write down the recovery code for your data','.dz-dialog');const code=await js(`return document.querySelector('.dz-code-once').innerText.trim()`);await shot('29-encryption-code');
  await click('I have written it down','.dz-dialog');await fill('.dz-dialog input','AAAA-BBBB');await click('Encrypt now','.dz-dialog');await text('That is not the right recovery code','.dz-dialog');
  await fill('.dz-dialog input',code.toLowerCase());await click('Encrypt now','.dz-dialog');await text('Encryption is on','.dz-vault');assert.deepEqual(plain(),[]);await js(`document.querySelector('.dz-vault').scrollIntoView()`);await shot('30-encryption-on');
  await click('New chat','.dz-side');await ask('Say something new after encryption');await until('answered',`return !document.querySelector('.dz-rail.is-running')`);
  await close();await pause(500);assert.deepEqual(plain(),[]);await open();await until('opens as usual',`return document.querySelectorAll('.dz-side .dz-chat-row').length>=${chats}`);
  // Taking away the stand-in for the Windows account is a new computer; on Windows itself, a key it cannot open.
  await close();await pause(500);if(win)for(const f of [join(data,'vault.json'),join(data,'saves','vault.json')])writeFileSync(f,JSON.stringify({...JSON.parse(readFileSync(f,'utf8')),account:Buffer.from('of another account').toString('base64')}));else unlinkSync(join(data,"stand-in-account"));await open();await text('Windows does not recognise the account','.dz-boot');await text('I no longer have the code','.dz-boot');await pause(500);await shot('31-encryption-locked');
  await click('I no longer have the code','.dz-boot');await text('moved aside and kept','.dz-boot');await click('Cancel','.dz-boot');
  await fill('.dz-boot input','WRONG-CODE-1234');await click('Open my data','.dz-boot');await text('That is not the right recovery code','.dz-boot');
  await fill('.dz-boot input',code);await click('Open my data','.dz-boot');await until('chats are back',`return document.querySelectorAll('.dz-side .dz-chat-row').length>=${chats}`);
  await click('Settings','.dz-side');await click('Turn off encryption','.dz-vault');await click('Turn off encryption','dialog');await text('Turn on encryption','.dz-vault');assert.ok(plain().includes('assistant.sqlite'));
  await until('chats stay',`return document.querySelectorAll('.dz-side .dz-chat-row').length>=${chats}`);
 });
 await step('settings list only correctly signed update files',async()=>{
  const key=process.env.DAKZO_UPDATE_TEST_KEY,down=join(home,'Downloads');mkdirSync(down,{recursive:true});
  if(!key){await click('Settings','.dz-side');await text('This build has no update key','.dz-renewal');return}
  const setup=join(home,'setup.exe'),tool=fileURLToPath(new URL('../../tools/update/sign.mjs',import.meta.url));writeFileSync(setup,'setup');
  execFileSync(process.execPath,[tool,'sign',key,setup,'9.1.0','Faster','start']);const good=readFileSync(join(home,'DAKZO-9.1.0.dakzo-update'));writeFileSync(join(down,'DAKZO-9.1.0.dakzo-update'),good);
  const other=join(home,'other.pem');execFileSync(process.execPath,[tool,'key',other]);execFileSync(process.execPath,[tool,'sign',other,setup,'9.2.0']);copyFileSync(join(home,'DAKZO-9.2.0.dakzo-update'),join(down,'DAKZO-9.2.0.dakzo-update'));
  assert.throws(()=>execFileSync(process.execPath,[tool,'key',fileURLToPath(new URL('./key.pem',import.meta.url))],{stdio:'ignore'}));
  await click('Settings','.dz-side');await click('Look again','.dz-renewal');await text('Faster start','.dz-renewal');await text('This file is not signed with your update key.','.dz-renewal');
  assert.equal(await js(`return [...document.querySelectorAll('.dz-renewal .dz-list button')].map(b=>b.innerText+b.disabled).join()`),win?'Updatefalse':'Updatetrue');await js(`document.querySelector('.dz-renewal').scrollIntoView()`);await shot('96-updates');
  for(const v of ['9.1.0','9.2.0'])rmSync(join(down,`DAKZO-${v}.dakzo-update`));
 });
 await step('the lock hides everything, survives a restart and lets work continue',async()=>{
  await click('Settings','.dz-side');await click('Set a passcode','.dz-page');await fill('.dz-dialog .dz-field:nth-of-type(1) input','open sesame');await fill('.dz-dialog .dz-field:nth-of-type(2) input','open sesame');await click('Save','.dz-dialog');
  await text('Write down your recovery code','.dz-dialog');const code=await js(`return document.querySelector('.dz-code-once').innerText.trim()`);assert.match(code,/^([A-Z2-9]{4}-){5}[A-Z2-9]{4}$/);await click('I have written it down','.dz-dialog');
  await click('New chat','.dz-side');await fill('.dz-composer textarea','my unsent draft');await js(`window.dispatchEvent(new KeyboardEvent('keydown',{key:'l',ctrlKey:true,bubbles:true}))`);
  await text('DAKZO is locked','.dz-lock');assert.equal(await js(`return document.querySelector('.dz-app').offsetParent===null&&getComputedStyle(document.querySelector('.dz-app')).display`),'none');
  assert.ok(!(await js(`return document.body.innerText`)).includes('unsent'));await shot('24-lock');
  // Asking native code directly, past the window, is refused as well.
  await js(`window.refused=[];for(const [c,a] of [['development_status',{}],['task_list',{}],['assistant',{request:{op:'bootstrap'}}]])window.__TAURI_INTERNALS__.invoke(c,a).then(()=>refused.push(c+' answered'),e=>refused.push(e.code))`);
  assert.deepEqual(await until('three refusals','return window.refused.length===3&&window.refused'),['APP_LOCKED','APP_LOCKED','APP_LOCKED']);
  await fill('.dz-lock input','wrong one');await click('Unlock','.dz-lock');await text('That passcode is not right','.dz-lock');
  await fill('.dz-lock input','open sesame');await click('Unlock','.dz-lock');await until('unlocked with the draft',`return !document.querySelector('.dz-lock')&&document.querySelector('.dz-composer textarea')?.value==='my unsent draft'`);await fill('.dz-composer textarea','');
  // A chat that was updated behind the lock is read again and can be used at once.
  await ask('Write a long text behind the lock');await click('Start a task of its own','dialog');await text('word3','.dz-md');await js(`window.dispatchEvent(new KeyboardEvent('keydown',{key:'l',ctrlKey:true,bubbles:true}))`);await text('DAKZO is locked','.dz-lock');await pause(300);
  const hidden=await js(`return document.querySelector('.dz-md')?.textContent??''`);await pause(1200);assert.equal(await js(`return document.querySelector('.dz-md')?.textContent??''`),hidden);
  await fill('.dz-lock input','open sesame');await click('Unlock','.dz-lock');await until('more text after unlocking',`return !document.querySelector('.dz-lock')&&Number(document.querySelector('.dz-md')?.innerText.match(/word(\\d+)\\s*$/)?.[1])>12`);
  await click('Cancel','.dz-chat');await until('chat is usable',`return !document.querySelector('[aria-busy=true]')&&!document.querySelector('.dz-chat .dz-error')`);await ask('And a short answer');await until('second answer',`return document.querySelectorAll('.dz-turn.is-user').length===2&&!document.querySelector('[aria-busy=true]')`);
  await close();await open();await text('DAKZO is locked','.dz-lock');assert.equal(await js(`return !!document.querySelector('.dz-app')`),false);
  await fill('.dz-lock input',code.toLowerCase());await click('Unlock','.dz-lock');await click('Settings','.dz-side');await click('Turn off lock','.dz-page');await fill('.dz-dialog input','open sesame');await click('Turn off lock','.dz-dialog');await text('Set a passcode','.dz-page');
 });
 await step('emergency stop ends running work, blocks new work and survives a restart',async()=>{
  await click('New chat','.dz-side');await ask('One more long text');await text('word3','.dz-md');
  await click('Emergency stop','.dz-side');await text('Emergency stop is on','dialog');await text('The stop receipt reports saved storage.','dialog');await text('Development cancellation was acknowledged.','dialog');await shot('14-stop');await click('Close','dialog footer');
  await text('AI work is blocked','.dz-banner');await until('stream ended',`return !document.querySelector('[aria-busy=true]')`);
  const before=await js(`return document.querySelector('.dz-scroll').innerText`);await pause(700);assert.equal(await js(`return document.querySelector('.dz-scroll').innerText`),before);
  await close();await open();await text('AI work is blocked','.dz-banner');await fill('.dz-composer textarea','hello');
  assert.equal(await js(`return document.querySelector('.dz-send').disabled`),true);await shot('15-stop-after-restart');
  // The stop also works from the lock screen.
  await click('Settings','.dz-side');await click('Set a passcode','.dz-page');await fill('.dz-dialog .dz-field:nth-of-type(1) input','open sesame');await fill('.dz-dialog .dz-field:nth-of-type(2) input','open sesame');await click('Save','.dz-dialog');await click('I have written it down','.dz-dialog');
  await click('Lock now','.dz-page');await click('Emergency stop','.dz-lock');await text('The controller confirmed the stop','.dz-lock');await fill('.dz-lock input','open sesame');await click('Unlock','.dz-lock');await text('AI work is blocked','.dz-banner');
 });
}catch(error){failed=true;console.error(`FAILED  ${error.stack}`)}
finally{
 await close().catch(()=>{});
 // The driver starts its own child; stop each process group so nothing outlives the run.
 for(const c of children)try{win?execFileSync('taskkill',['/PID',String(c.pid),'/T','/F'],{stdio:'ignore'}):process.kill(-c.pid,'SIGTERM')}catch{}
 if(process.env.E2E_KEEP)console.log(`kept ${home}`);else rmSync(home,{recursive:true,force:true,maxRetries:5,retryDelay:200});
}
process.exit(failed?1:0);
