// Steps of the online services, run by app.mjs inside the same application window.
import assert from 'node:assert/strict';
import {writeFileSync} from 'node:fs';
import {join} from 'node:path';
export async function serviceSteps({step,click,text,until,js,fill,shot,pause,project,git}){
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
}
