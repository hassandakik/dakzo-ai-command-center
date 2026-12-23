// Steps of the project tools, run by app.mjs inside the same application window.
import assert from 'node:assert/strict';
import {existsSync,mkdirSync,readFileSync,rmSync,writeFileSync} from 'node:fs';
import {join} from 'node:path';
export async function workSteps({step,click,text,until,js,fill,shot,pause,project,git,home}){
 const openProject=async()=>{await click('Projects','.dz-side');await until('project',`const b=[...document.querySelectorAll('.dz-page button')].find(b=>b.innerText.includes('shop'));if(b)b.click();return !!b`);await text('Project tools','.dz-page')};
 const tool=async id=>{await openProject();await until(id,`const b=document.querySelector('[data-tool='+arguments[0]+']');b?.click();return !!document.querySelector('[data-open='+arguments[0]+']')`,id);await js(`document.querySelector('.dz-tools').scrollIntoView({block:'start'})`)};
 const seen=value=>text(value,'.dz-tool');
 await step('a coding standard is set and its violation is shown and cleared',async()=>{
  writeFileSync(join(project,'src/list.js'),"import {total} from './cart.js';\nconsole.log(total([]));\n");
  await tool('standards');await click('Add a standard','.dz-tool');await fill('.dz-dialog [name=value]','console.log');await click('Save','.dz-dialog');await seen('Open violations: 1');await seen('src/list.js:2');await shot('45-standards');
  writeFileSync(join(project,'src/list.js'),"import {total} from './cart.js';\nexport const empty = total([]);\n");await click('All projects','.dz-page');await tool('standards');await seen('All standards are met.');
 });
}
