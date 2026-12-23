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
}
