// Steps of the online services, run by app.mjs inside the same application window.
import assert from 'node:assert/strict';
import {readdirSync,readFileSync,rmSync,writeFileSync} from 'node:fs';
import {join} from 'node:path';
export async function serviceSteps({step,click,text,until,js,fill,shot,pause,project,git,home}){
 const count=selector=>js('return document.querySelectorAll(arguments[0]).length',selector);
 await step('issues are sent once, after approval, and a second comparison adds none',async()=>{
  writeFileSync(join(project,'src/keys.js'),'const password = "hunter2hunter2";\n');
  await click('Projects','.dz-side');await until('project',`const b=[...document.querySelectorAll('.dz-page button')].find(b=>b.innerText.includes('shop'));if(b)b.click();return !!b`);await click('Check now','.dz-page');await text('Possible password','.dz-findings');
  await click('Online services','.dz-side');await text('simulated inside DAKZO','.dz-page');await text('Nothing in the tracker yet','.dz-tracker');
  await click('Compare now','.dz-tracker');await text('Changes to approve','.dz-tracker');await text('Update the issue tracker','.dz-approval');assert.equal(await count('.dz-records .dz-list-row'),0);await shot('30-sync-approval');
  await click('Approve','.dz-approval.is-pending');const sent=await until('records',`return document.querySelectorAll('.dz-records .dz-list-row').length`);
  await until('approval gone',`return !document.querySelector('.dz-approval.is-pending')`);await click('Compare now','.dz-tracker');await text('Both sides match','.dz-tracker');assert.equal(await count('.dz-records .dz-list-row'),sent);await shot('31-sync-done');
 });
 await step('a hosting resource is connected and read, and limits are named',async()=>{
  const connect=async(provider,name,resource,environment,branch='')=>{await click('Connect a hosting resource','.dz-hosting');await fill('.dz-dialog [name=provider]',provider);for(const [k,v] of Object.entries({name,resource,environment,branch}))await fill(`.dz-dialog [name=${k}]`,v);await click('Connect','.dz-dialog');await text(name,'.dz-target')};
  await click('Connect a hosting resource','.dz-hosting');await fill('.dz-dialog [name=provider]','docker');await text('Not available there: release list, deploy','.dz-dialog');await shot('32-connect');await click('Cancel','.dz-dialog');
  await connect('render','Shop staging','tea-a/srv-staging','staging','develop');await connect('render','Shop live','tea-a/srv-live','production','main');await connect('postgres','Shop data','db.example.com:5432/shop','staging');
  await until('three running',`return [...document.querySelectorAll('.dz-target')].filter(e=>e.innerText.includes('Running')).length===3`);await shot('33-hosting');
 });
 await step('real hosting asks for a key of the right service, and the tracker says that it is simulated',async()=>{
  await text('Changes are off until you allow them for one application','.dz-real-hosting');
  await until('form',`const d=document.querySelector('[data-house=vercel] details');if(d)d.open=true;return !!d`);await text('Choose one team and an end date.','[data-house=vercel]');
  await fill('[data-house=vercel] [name=account-secret]','hello');await click('Connect','[data-house=vercel] form');await text('This does not look like a key of this service','.dz-toasts');
  await js(`document.querySelector('.dz-real-hosting').scrollIntoView({block:'start'})`);await shot('121-real-hosting');
  await text('This tracker exists only inside DAKZO.','.dz-tracker-place');await text('To use GitHub issues,','.dz-tracker-place');await js(`document.querySelector('.dz-tracker').scrollIntoView({block:'start'})`);await shot('122-tracker-place');
 });
 await step('a real application is watched and changed only when both are switched on, and nothing is prepared without a key',async()=>{
  const ask=r=>js(`window.real=0;window.__TAURI_INTERNALS__.invoke('assistant',{request:{op:'projects'}}).then(l=>window.__TAURI_INTERNALS__.invoke('assistant',{request:{op:'work',request:{project_id:l.find(p=>p.name==='shop').id,...arguments[0]}}})).then(()=>window.real='done',e=>window.real=e.code??String(e))`,r).then(()=>until('an answer','return window.real'));
  // Without a key no list can be read, so the place is entered the way the list would do it.
  await ask({do:'hosted_choose',list:[{provider:'render',id:'srv-test',team:'',name:'Test shop',kind:'web_service'}]});await click('Projects','.dz-side');await click('Online services','.dz-side');
  await text('Test shop','[data-place=srv-test]');await text('This hosting service is not connected','[data-place=srv-test]');assert.equal(await js(`return !!document.querySelector('[name=real-commit]')`),false);
  await ask({do:'real_plan',provider:'render',id:'srv-test',what:'publish',step:'',commit:'',at_ms:0});assert.equal(await js('return window.real'),'HOSTED_KEY_MISSING');
  await js(`document.querySelector('[data-place=srv-test] [role=switch]').click()`);await text('Each one still waits for your approval.','dialog');await click('Allow','dialog');await until('allowed',`return !!document.querySelector('[data-place=srv-test] [name=real-commit]')`);
  await click('Prepare publishing','[data-place=srv-test]');await text('This hosting service is not connected','.dz-toasts');assert.equal(await js(`return document.querySelectorAll('.dz-approval.is-pending').length`),0);
  await js(`const e=document.querySelector('[name=real-every]');e.value='15';e.dispatchEvent(new Event('change',{bubbles:true}))`);await until('watched',`return document.querySelector('[name=real-every]').value==='15'`);
  await js(`document.querySelector('.dz-real-hosting').scrollIntoView({block:'start'})`);await shot('130-real-place');
  await ask({do:'hosted_choose',list:[]});assert.equal(await js('return window.real'),'done');await click('Projects','.dz-side');await click('Online services','.dz-side');await until('gone',`return !document.querySelector('[data-place=srv-test]')&&!!document.querySelector('.dz-real-hosting')`);
 });
 await step('keys are kept apart: missing ones are named, replaced and never shown',async()=>{
  const file=join(home,readdirSync(home,{recursive:true}).find(f=>f.endsWith('service-keys.json'))),win=process.platform==='win32',saved=readFileSync(file,'latin1');rmSync(file);
  await click('Projects','.dz-side');await click('Online services','.dz-side');await text('The keys for this resource are not on this computer','.dz-target');
  for(let left=3;left;left--){await until('options',`const c=[...document.querySelectorAll('.dz-target')].find(e=>e.innerText.includes('are not on this computer'));const b=c?.querySelector('[aria-haspopup=menu]');if(b)b.click();return !!b`);await shot(`40-keys-${left}`);await click('Replace the keys','[role=menu]');await until('replaced',`return [...document.querySelectorAll('.dz-target')].filter(e=>e.innerText.includes('are not on this computer')).length===arguments[0]`,left-1)}
  // Windows itself seals the file there, so its content cannot be compared, only that it is sealed.
  if(win){for(const text of [saved,readFileSync(file,'latin1')])assert.ok(text.startsWith('DAKZO-WIN-')&&!text.includes('{"'));return}
  const page=await js('return document.documentElement.outerHTML');for(const pair of Object.values({...JSON.parse(saved),...JSON.parse(readFileSync(file,'utf8'))}))for(const key of Object.values(pair))assert.ok(!page.includes(key));
 });
 // Works on the card of one connected resource.
 const card=async(name,button)=>until(`${button} on ${name}`,`const c=[...document.querySelectorAll('.dz-target')].find(e=>e.querySelector('strong').innerText===arguments[0]);const b=c&&[...c.querySelectorAll('button')].find(b=>!b.disabled&&b.innerText.trim()===arguments[1]);if(b)b.click();return !!b`,name,button);
 const inCard=(name,value)=>until(`${value} in ${name}`,`return [...document.querySelectorAll('.dz-target')].find(e=>e.querySelector('strong').innerText===arguments[0])?.innerText.includes(arguments[1])`,name,value);
 const approve=async()=>{await click('Approve','.dz-approval.is-pending');await until('decided',`return !document.querySelector('.dz-approval.is-pending')`)};
 await step('a failed deployment is explained, fixed in staging, and production asks first',async()=>{
  await card('Shop staging','Practice a failure');await card('Shop staging','Missing setting');await pause(200);
  await card('Shop staging','Deploy');await click('Prepare deployment','.dz-dialog');await text('Deploy ','.dz-approval');await approve();
  await inCard('Shop staging','The setting DATABASE_URL is missing.');await shot('34-cause');
  await card('Shop live','Deploy');await click('Prepare deployment','.dz-dialog');await text('ran healthy in staging first','.dz-toasts');await click('Cancel','.dz-dialog');
  await card('Shop staging','Try the fix here');await fill('.dz-dialog .dz-setting input[type=password]','postgres://u:p4ssw0rdvalue@h/d');await click('Prepare deployment','.dz-dialog');await text('DATABASE_URL=(hidden)','.dz-approval');assert.ok(!(await js('return document.body.innerText')).includes('p4ssw0rdvalue'));await approve();
  await inCard('Shop staging','answers correctly');
  await card('Shop live','Deploy');await click('Prepare deployment','.dz-dialog');await text('Production','.dz-approval');await shot('35-production');
  assert.ok(!(await js(`return [...document.querySelectorAll('.dz-target')].find(e=>e.innerText.includes('Shop live')).innerText`)).includes('Live\n'));
  await approve();await inCard('Shop live','answers correctly');await shot('36-released');
 });
 await step('staging deploys without asking once chosen, production still asks',async()=>{
  await card('Shop staging','Practice a failure');await card('Shop staging','No failure');
  await click('Deploy confirmed pushes without asking','.dz-hosting');await until('switched on',`return !!document.querySelector('.dz-releases [role=switch][aria-checked=true]')`);
  await card('Shop staging','Deploy');await click('Prepare deployment','.dz-dialog');await text('Deployed without asking','.dz-toasts');assert.equal(await count('.dz-approval.is-pending'),0);
  await card('Shop live','Deploy');await click('Prepare deployment','.dz-dialog');await text('Production','.dz-approval.is-pending');await click('Reject','.dz-approval.is-pending');await until('decided',`return !document.querySelector('.dz-approval.is-pending')`);
  await card('Shop live','Provider: deploy every push');await inCard('Shop live','DAKZO refuses such pushes');await shot('37-automatic');await card('Shop live','Provider: stop deploying pushes');
 });
 await step('a release that stops answering gets a rehearsed way back, taken only after approval',async()=>{
  // A second commit, healthy in both places.
  git('commit','-q','--allow-empty','-m','Second release');
  await card('Shop staging','Deploy');await click('Prepare deployment','.dz-dialog');await until('second release',`return !document.querySelector('.dz-dialog')&&[...document.querySelectorAll('.dz-target')].find(e=>e.innerText.includes('Shop staging')).innerText.includes(arguments[0])`,git('rev-parse','HEAD').slice(0,12));
  await card('Shop live','Deploy');await click('Prepare deployment','.dz-dialog');await text('Production','.dz-approval');await approve();
  await card('Shop staging','Rehearse going back');await text('Rehearsal passed','.dz-toasts');
  await card('Shop live','Allow emergency rollback');await shot('38-grant');await click('Cancel','.dz-dialog');
  await card('Shop live','Practice a failure');await card('Shop live','Live release stops answering');await card('Shop live','Check health now');
  await text('Go back to the previous release','.dz-approval.is-pending');await inCard('Shop live','does not answer correctly');await shot('39-rollback');await approve();await inCard('Shop live','Rolled back');await inCard('Shop live','Live · answers correctly');
 });
 await step('every permission is on one page, and email is off until it is switched on',async()=>{
  const email=`[...document.querySelectorAll('.dz-perms .dz-perm')].find(r=>r.innerText.includes('Gmail account'))`;
  await click('Security','.dz-side');await until('email is off',`return ${email}?.querySelector('[role=switch]')?.getAttribute('aria-checked')==='false'&&${email}.innerText.includes('Never used')`);
  await js(`${email}.querySelector('[role=switch]').click()`);await click('Switch on','.dz-dialog');await until('email is on',`return ${email}?.querySelector('[role=switch]')?.getAttribute('aria-checked')==='true'`);await js(`document.querySelector('.dz-perms').scrollIntoView({block:'center'})`);await shot('81-permissions');
  await click('Online services','.dz-side');
 });
 await step('a Gmail account takes only an app password, and without one nothing leaves',async()=>{
  await until('gmail',`const d=document.querySelector('.dz-mail details.dz-account');if(d)d.open=true;return !!d`);await fill('.dz-mail [name=account-address]','me@gmail.com');await fill('.dz-mail [name=account-secret]','My-Normal-Password');await click('Connect','.dz-mail');
  await text('This is not an app password','.dz-toasts');assert.equal(await js(`return document.querySelector('.dz-mail [name=account-secret]').value`),'');await shot('113-gmail');
 });
 await step('received emails are read only when that is switched on, and only from a connected Gmail',async()=>{
  await text('Reading your emails is switched off.','.dz-inbox');await click('Open the permissions','.dz-inbox');await until('switch',`const r=[...document.querySelectorAll('.dz-perms .dz-perm')].find(r=>r.innerText.includes('Read received emails'));if(r)r.querySelector('[role=switch]').click();return !!r`);await click('Switch on','.dz-dialog');
  await click('Online services','.dz-side');await text('Connect your Gmail account above to see your emails here.','.dz-inbox');assert.equal(await js(`return document.querySelectorAll('.dz-inbox .dz-row button').length`),0);await js(`document.querySelector('.dz-inbox').scrollIntoView({block:'center'})`);await shot('128-inbox');
 });
 await step('an email is a draft until its exact text is approved or a narrow permission covers it',async()=>{
  const write=async(to,subject,body)=>{await click('New draft','.dz-mail');await fill('.dz-dialog [name=to]',to);await fill('.dz-dialog [name=subject]',subject);await fill('.dz-dialog [name=body]',body);await click('Save draft','.dz-dialog');await text(subject,'.dz-mail')};
  await write('ann@example.com','Shop is ready','The new shop is ready.\nPlease have a look.');assert.equal(await js(`return document.querySelector('.dz-mail').innerText.includes('Simulated outbox')`),false);
  await click('Send','.dz-mail>.dz-list');await text('Please have a look.','.dz-approval.is-pending');await text('Simulated: this reaches nobody','.dz-approval.is-pending');await pause(300);await shot('41-email-approval');await approve();await text('Simulated outbox (1)','.dz-mail');
  await click('Allow certain emails in advance','.dz-mail');await fill('.dz-dialog [name=to]','ann@example.com');await fill('.dz-dialog [name=start]','Weekly report');await click('Allow','.dz-dialog');await text('May be sent without asking','.dz-mail');
  await write('ann@example.com','Weekly report 1','All good.');await click('Send','.dz-mail>.dz-list');await text('Simulated outbox (2)','.dz-mail');assert.equal(await count('.dz-approval.is-pending'),0);
  // A file goes with it: read before the approval, and never covered in advance.
  await click('New draft','.dz-mail');await fill('.dz-dialog [name=to]','ann@example.com');await fill('.dz-dialog [name=subject]','Weekly report 3');await fill('.dz-dialog [name=body]','See the file.');
  await js(`const i=document.querySelector('[name=mail-files]'),d=new DataTransfer();d.items.add(new File(['Open orders: 12'],'orders.txt',{type:'text/plain'}));d.items.add(new File(['x'],'old.txt'));i.files=d.files;i.dispatchEvent(new Event('change',{bubbles:true}))`);
  await text('orders.txt','.dz-dialog');await js(`[...document.querySelectorAll('.dz-dialog .dz-list-row')].find(r=>r.innerText.includes('old.txt')).querySelector('button').click()`);await shot('94-mail-files');await click('Save draft','.dz-dialog');await text('Files: orders.txt','.dz-mail');
  await click('Send','.dz-mail>.dz-list');await text('orders.txt','.dz-approval.is-pending');await click('Look inside','.dz-approval.is-pending');await text('Open orders: 12','.dz-approval.is-pending');await shot('95-mail-approval');await approve();await text('Simulated outbox (3)','.dz-mail');
  await write('eve@example.com','Weekly report 2','All good.');await click('Send','.dz-mail>.dz-list');await text('eve@example.com','.dz-approval.is-pending');await js(`document.querySelector('.dz-mail').scrollIntoView({block:'start'})`);await shot('42-email');await click('Reject','.dz-approval.is-pending');await until('decided',`return !document.querySelector('.dz-approval.is-pending')`);await text('Simulated outbox (3)','.dz-mail');
 });
 await step('a system is accepted only when every gate is proven for one commit, and production waits for it',async()=>{
  const gate=(id,value)=>until(`${id}: ${value}`,`return document.querySelector('[data-gate="'+arguments[0]+'"]')?.innerText.includes(arguments[1])`,id,value);
  const visible=selector=>js(`document.querySelector(arguments[0]).scrollIntoView({block:'start'})`,selector);
  const project_page=async()=>{await click('Projects','.dz-side');await until('project',`const b=[...document.querySelectorAll('.dz-page button')].find(b=>b.innerText.includes('shop'));if(b)b.click();return !!b`);await text('For systems built with DAKZO','.dz-delivery')};
  rmSync(join(project,'src/keys.js'));git('add','-A');git('commit','-q','--allow-empty','-m','Ready for acceptance');
  await project_page();
  const add=async(value,rule)=>{await click('Add a requirement','.dz-delivery');await fill('.dz-dialog [name=requirement]',value);if(rule)await until('rule',`const b=document.querySelector('.dz-dialog [role=switch]');b?.click();return !!b`);await click('Save','.dz-dialog');await text(value,'.dz-requirements')};
  await add('The price is shown with tax',false);await add('Only staff may change prices',true);await text('REQ-002','.dz-requirements');
  assert.equal(await js(`return [...document.querySelectorAll('.dz-delivery button')].find(b=>b.innerText.trim()==='Accept').disabled`),true);
  await click('Online services','.dz-side');await card('Shop staging','Deploy');await click('Prepare deployment','.dz-dialog');await until('deployed',`return !document.querySelector('.dz-dialog')`);await inCard('Shop staging',git('rev-parse','HEAD').slice(0,12));
  await card('Shop live','Deploy');await click('Prepare deployment','.dz-dialog');await text('production takes only the commit you accepted','.dz-toasts');await click('Cancel','.dz-dialog');
  await project_page();await click('Review','[data-gate=architecture]');for(const k of ['structure','data','failures','services'])await fill(`.dz-dialog [name=${k}]`,'Looked at it and it is fine.');await shot('43-review');await click('It is sound','.dz-dialog');await gate('architecture','Done');
  const report=refused=>writeFileSync(join(project,'report.xml'),`<testsuites><testsuite name="shop"><testcase name="REQ-001 shows tax"/><testcase name="REQ-002 staff changes"/>${refused?'<testcase name="REQ-002-REFUSED visitor"/>':''}</testsuite></testsuites>`);
  await pause(50);report(false);await fill('.dz-delivery [name=report]','report.xml');await click('Read test report','.dz-delivery');await gate('tests','Done');await gate('rules','forbidden case');
  report(true);await click('Read test report','.dz-delivery');await gate('rules','Done');await click('Check now','[data-gate=security]');await gate('security','Done');await visible('.dz-delivery');await shot('44-gates');
  await click('Accept','.dz-delivery');await text('You confirm that you tried','.dz-dialog');await click('Accept','.dz-dialog');await text('You accepted commit','.dz-delivery');
  await click('Online services','.dz-side');await card('Shop live','Deploy');await click('Prepare deployment','.dz-dialog');await text('Production','.dz-approval.is-pending');await approve();await inCard('Shop live',git('rev-parse','HEAD').slice(0,12));await inCard('Shop live','Live · answers correctly');
 });
}
