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
 await step('keys are kept apart: missing ones are named, replaced and never shown',async()=>{
  const file=join(home,readdirSync(home,{recursive:true}).find(f=>f.endsWith('service-keys.json'))),saved=readFileSync(file,'utf8');rmSync(file);
  await click('Projects','.dz-side');await click('Online services','.dz-side');await text('The keys for this resource are not on this computer','.dz-target');
  for(let left=3;left;left--){await until('options',`const c=[...document.querySelectorAll('.dz-target')].find(e=>e.innerText.includes('are not on this computer'));const b=c?.querySelector('[aria-haspopup=menu]');if(b)b.click();return !!b`);await shot(`40-keys-${left}`);await click('Replace the keys','[role=menu]');await until('replaced',`return [...document.querySelectorAll('.dz-target')].filter(e=>e.innerText.includes('are not on this computer')).length===arguments[0]`,left-1)}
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
 await step('an email is a draft until its exact text is approved or a narrow permission covers it',async()=>{
  const write=async(to,subject,body)=>{await click('New draft','.dz-mail');await fill('.dz-dialog [name=to]',to);await fill('.dz-dialog [name=subject]',subject);await fill('.dz-dialog [name=body]',body);await click('Save draft','.dz-dialog');await text(subject,'.dz-mail')};
  await write('ann@example.com','Shop is ready','The new shop is ready.\nPlease have a look.');assert.equal(await js(`return document.querySelector('.dz-mail').innerText.includes('Simulated outbox')`),false);
  await click('Send','.dz-mail .dz-list');await text('Please have a look.','.dz-approval.is-pending');await shot('41-email-approval');await approve();await text('Simulated outbox (1)','.dz-mail');
  await click('Allow certain emails in advance','.dz-mail');await fill('.dz-dialog [name=to]','ann@example.com');await fill('.dz-dialog [name=start]','Weekly report');await click('Allow','.dz-dialog');await text('May be sent without asking','.dz-mail');
  await write('ann@example.com','Weekly report 1','All good.');await click('Send','.dz-mail .dz-list');await text('Simulated outbox (2)','.dz-mail');assert.equal(await count('.dz-approval.is-pending'),0);
  await write('eve@example.com','Weekly report 2','All good.');await click('Send','.dz-mail .dz-list');await text('eve@example.com','.dz-approval.is-pending');await shot('42-email');await click('Reject','.dz-approval.is-pending');await until('decided',`return !document.querySelector('.dz-approval.is-pending')`);await text('Simulated outbox (2)','.dz-mail');
 });
}
