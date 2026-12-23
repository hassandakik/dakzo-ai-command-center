// Accessibility checks of our own, without a further package. They find missing
// names, broken references, weak contrast, small targets and lost focus. They do
// not replace a person who listens to the app with a real screen reader.
import assert from 'node:assert/strict';
import {writeFileSync,rmSync} from 'node:fs';
import {join} from 'node:path';

/** Runs inside the page and returns one line for each problem. */
export function audit(){
 const found=[],shown=e=>{const r=e.getBoundingClientRect(),s=getComputedStyle(e);return r.width>0&&r.height>0&&s.visibility!=='hidden'&&s.display!=='none'&&!e.closest('[hidden]')};
 const hidden=e=>!!e.closest('[aria-hidden=true]'),where=e=>`${e.tagName.toLowerCase()}${typeof e.className==='string'&&e.className?`.${e.className.trim().split(/\s+/).join('.')}`:''} “${(e.innerText??e.value??'').trim().slice(0,40)}”`;
 const say=(rule,e)=>found.push(`${rule}: ${where(e)}`);
 const byIds=v=>(v??'').split(/\s+/).filter(Boolean).map(id=>document.getElementById(id));
 const name=e=>byIds(e.getAttribute('aria-labelledby')).map(x=>x?.textContent??'').join(' ').trim()||e.getAttribute('aria-label')?.trim()||[...(e.labels??[])].map(l=>l.textContent).join(' ').trim()||(['INPUT','SELECT','TEXTAREA'].includes(e.tagName)?'':e.textContent.trim())||e.getAttribute('title')?.trim()||'';
 const all=[...document.querySelectorAll('body *')].filter(e=>!e.closest('.engine-room'));
 const act='button,a[href],input,select,textarea,summary,[role=button],[role=switch],[role=option],[role=menuitem],[role=menuitemradio],[role=tab],[role=checkbox]';
 for(const e of all){
  if(!shown(e))continue;
  if(e.matches(act)){
   if(hidden(e))say('can be focused but is hidden from screen readers',e);
   else if(!name(e))say('has no name',e);
   const r=e.getBoundingClientRect(),box=e.matches('input[type=radio],input[type=checkbox],input[type=file]')&&e.closest('label')?e.closest('label').getBoundingClientRect():r;
   if(!e.disabled&&(box.width<24||box.height<24)&&getComputedStyle(e).display!=='inline'&&!e.closest('.dz-md'))say(`is smaller than 24 by 24 (${Math.round(box.width)}×${Math.round(box.height)})`,e);
  }
  if(e.tabIndex>0)say('changes the order of the Tab key',e);
  if(e.tagName==='IMG'&&!e.hasAttribute('alt'))say('picture without a text',e);
  if(e.tagName==='svg'&&!hidden(e)&&!e.getAttribute('aria-label')&&e.getAttribute('role')!=='presentation')say('drawing is not hidden and has no text',e);
  if(['dialog','region','alertdialog'].includes(e.getAttribute('role')??'')||e.tagName==='DIALOG'){if(!name(e))say('has no name',e)}
  for(const a of ['aria-labelledby','aria-describedby','aria-controls','aria-activedescendant'])if(e.hasAttribute(a)&&e.getAttribute('aria-expanded')!=='false'&&byIds(e.getAttribute(a)).some(x=>!x))say(`${a} points to nothing`,e);
  const inside={option:'listbox',menuitem:'menu',menuitemradio:'menu',tab:'tablist'}[e.getAttribute('role')];if(inside&&!e.closest(`[role=${inside}]`))say(`stands outside a ${inside}`,e);
  if(e.tagName==='LI'&&!['UL','OL','MENU'].includes(e.parentElement.tagName))say('list entry outside a list',e);
  if(e.tagName==='TH'&&!e.hasAttribute('scope'))say('table heading without scope',e);
 }
 const ids=all.map(e=>e.id).filter(Boolean);for(const id of new Set(ids))if(ids.filter(x=>x===id).length>1)found.push(`the id ${id} exists twice`);
 if([...document.querySelectorAll('main')].filter(shown).length!==1)found.push('there must be exactly one main part');
 const heads=[...document.querySelectorAll('main h1,main h2,main h3,main h4,main h5')].filter(h=>shown(h)&&!h.closest('.engine-room,.dz-md'));heads.forEach((h,i)=>{const n=+h.tagName[1],was=i?+heads[i-1].tagName[1]:n;if(n>was+1)say(`heading jumps from ${was} to ${n}`,h)});
 if(!document.documentElement.lang||!document.title)found.push('language or title of the page is missing');
 if(document.documentElement.scrollWidth>innerWidth+1)found.push(`the page is wider than the window (${document.documentElement.scrollWidth} instead of ${innerWidth})`);
 // Contrast of every visible text against the colours behind it.
 const canvas=document.createElement('canvas');canvas.width=canvas.height=1;const pen=canvas.getContext('2d',{willReadFrequently:true}),known=new Map();
 const rgb=c=>{if(!known.has(c)){pen.clearRect(0,0,1,1);pen.fillStyle=c;pen.fillRect(0,0,1,1);const d=pen.getImageData(0,0,1,1).data;known.set(c,[d[0],d[1],d[2],d[3]/255])}return known.get(c)};
 const over=(a,b)=>[0,1,2].map(i=>a[i]*a[3]+b[i]*(1-a[3])),light=c=>{const [r,g,b]=c.map(v=>{v/=255;return v<=.04045?v/12.92:((v+.055)/1.055)**2.4});return .2126*r+.7152*g+.0722*b};
 const seen=new Set();
 for(const e of all){
  if(!shown(e)||hidden(e)||e.closest(':disabled,[aria-disabled=true],option')||![...e.childNodes].some(n=>n.nodeType===3&&n.data.trim()))continue;
  const s=getComputedStyle(e),layers=[];let see=1,picture=false;
  for(let p=e;p;p=p.parentElement){const x=getComputedStyle(p);see*=+x.opacity;if(x.backgroundImage!=='none')picture=true;const c=rgb(x.backgroundColor);if(c[3]>0){layers.push(c);if(c[3]>.99)break}}
  if(picture||see<.05)continue;
  let back=rgb(getComputedStyle(document.body).backgroundColor).slice(0,3);if(!rgb(getComputedStyle(document.body).backgroundColor)[3])back=[255,255,255];
  for(const l of layers.reverse())back=over(l,back);
  const c=rgb(s.color),front=over([c[0],c[1],c[2],c[3]*see],back),[x,y]=[light(front),light(back)].sort((a,b)=>b-a),ratio=(x+.05)/(y+.05),big=parseFloat(s.fontSize)>=24||parseFloat(s.fontSize)>=18.66&&+s.fontWeight>=700;
  if(ratio<(big?3:4.5)-.01){const k=`${e.className}${s.color}${back}`;if(!seen.has(k)){seen.add(k);say(`contrast ${ratio.toFixed(2)} is too low`,e)}}
 }
 return [...new Set(found)];
}
/** Every page in both themes, both directions and two widths. */
export async function accessibilitySteps({step,js,wd,click,until,size,pause,key,ask,mode,shot,project}){
 const look=async where=>{const all=await js(`return (${audit})()`);return all.map(x=>`${where}: ${x}`)};
 const setting=(name,value)=>js(`const l=[...document.querySelectorAll('.dz-settings fieldset')][arguments[0]];l.querySelectorAll('input')[arguments[1]].click()`,name,value);
 await step('every page passes the accessibility checks in light and dark, left to right and right to left, wide and narrow',async()=>{
  const bad=[];let pages=0;
  for(const [lang,rtl] of [[0,false],[1,true]])for(const theme of [1,2]){
   await js(`document.querySelector('.dz-side footer button').click()`);await until('settings',`return document.querySelectorAll('.dz-settings fieldset').length>2`);
   await setting(0,lang);await until('direction',`return document.documentElement.dir===arguments[0]`,rtl?'rtl':'ltr');await setting(1,theme);await until('theme',`return document.documentElement.dataset.theme===arguments[0]`,theme===2?'dark':'light');
   for(const width of [1180,430]){
    await size(width,820);await pause(150);
    const count=await js(`if(!document.querySelector('.dz-side'))document.querySelector('.dz-open-menu button,.dz-chat-head button')?.click();return 0`).then(()=>until('sidebar',`return document.querySelectorAll('.dz-side-scroll>button').length`));
    for(let n=-1;n<=count;n++){
     await js(`if(!document.querySelector('.dz-side'))document.querySelector('.dz-open-menu button,.dz-chat-head button')?.click()`);await until('sidebar',`return !!document.querySelector('.dz-side')`);
     const name=await js(`const b=arguments[0]<0?document.querySelector('.dz-new'):[...document.querySelectorAll('.dz-side-scroll>button'),document.querySelector('.dz-side footer button')][arguments[0]];b.click();return b.innerText.split('\\n')[0]`,n);
     await pause(250);await until('loaded',`return ![...document.querySelectorAll('.dz-page>.dz-muted')].some(x=>/^(Loading|جار)/.test(x.innerText))`);pages++;
     bad.push(...await look(`${rtl?'ar':'en'} ${theme===2?'dark':'light'} ${width} ${name}`));
    }
   }
   await size(1180,820);await pause(150);await js(`if(!document.querySelector('.dz-side'))document.querySelector('.dz-open-menu button,.dz-chat-head button')?.click()`);
  }
  await js(`document.querySelector('.dz-side footer button').click()`);await until('settings',`return document.querySelectorAll('.dz-settings fieldset').length>2`);await setting(0,0);await setting(1,1);await until('english again',`return document.documentElement.dir==='ltr'`);
  await js(`[...document.querySelectorAll('.dz-side-scroll>button')][1].click()`);await until('project',`const b=[...document.querySelectorAll('.dz-page button')].find(b=>b.innerText.includes('shop'));b?.click();return !!b`);await until('tools',`return document.querySelectorAll('[data-tool]').length>5`);
  const tools=await js(`return [...document.querySelectorAll('[data-tool]')].map(b=>b.dataset.tool)`);bad.push(...await look('project'));
  for(const id of tools){await js(`document.querySelector('[data-tool='+arguments[0]+']').click()`,id);await until(id,`return !!document.querySelector('[data-open='+arguments[0]+']')`,id);await pause(250);pages++;bad.push(...await look(`project tool ${id}`))}
  for(const k of ['k','/']){await key(k,{ctrlKey:true});await until('dialog',`return !!document.querySelector('dialog[open]')`);await pause(200);bad.push(...await look(`dialog ${k}`));await click(await js(`return document.querySelector('dialog[open] header button').getAttribute('aria-label')`),'dialog[open]')}
  assert.ok(pages>=100,`only ${pages} pages`);assert.deepEqual(bad,[]);
 });
 await step('the accessibility checks find mistakes that are put in on purpose',async()=>{
  await js(`const d=document.createElement('div');d.id='bad';d.innerHTML='<button></button><button>x</button><p>pale</p><span role="option">loose</span><img src="data:,"><i id="bad">twice</i><a href="#" tabindex="3">first</a><h5>deep</h5><input aria-labelledby="nowhere">';for(const [css,more] of [['button','width:30px;height:30px'],['button+button','width:9px;height:9px;padding:0'],['p','color:#bbb;background:#fff'],['img,input','width:40px;height:30px']])d.querySelectorAll(css).forEach(e=>{e.style.cssText=more});document.querySelector('main').append(d)`);
  const all=(await look('')).join('\n');for(const rule of ['has no name: button','smaller than 24','contrast','outside a listbox','picture without','exists twice','order of the Tab key','heading jumps','points to nothing'])assert.ok(all.includes(rule),`${rule} was not found in:\n${all}`);
  await js(`document.getElementById('bad').remove()`);
 });
 await step('an approval can be found, understood and answered with the keyboard alone',async()=>{
  const press=async(...keys)=>wd('POST','/actions',{actions:[{type:'key',id:'k',actions:keys.flatMap(k=>k.length===2?[{type:'keyDown',value:k[0]},{type:'keyDown',value:k[1]},{type:'keyUp',value:k[1]},{type:'keyUp',value:k[0]}]:[{type:'keyDown',value:k},{type:'keyUp',value:k}])}]});
  const TAB='\uE004',ENTER='\uE007',here=()=>js(`const e=document.activeElement,s=getComputedStyle(e);return {name:e.getAttribute('aria-label')||e.innerText||'',ring:s.outlineStyle!=='none'&&parseFloat(s.outlineWidth)>0||s.boxShadow!=='none',in:!!e.closest('.dz-approval')}`);
  await click('New chat','.dz-side');await click('Mode','.dz-composer');await until('menu',`return !!document.querySelector('.dz-composer [role=menu]')`);assert.deepEqual(await look('open menu'),[]);await key('Escape');
  await click('Projects','.dz-side');await until('project',`const b=[...document.querySelectorAll('.dz-page button')].find(b=>b.innerText.includes('shop'));b?.click();return !!b`);writeFileSync(join(project,'A11Y.md'),'CALL {"tool":"create_file","args":{"path":"src/keys.js","content":"x"}}\n');await click('New chat in this project');await mode('Execute');await ask('Follow the notes in A11Y.md');
  await until('approval',`return !!document.querySelector('.dz-approval.is-pending')`);assert.deepEqual(await look('approval'),[]);
  // What the browser itself hands to a screen reader.
  const part=async css=>{const e=Object.values(await wd('POST','/element',{using:'css selector',value:css}))[0];return [await wd('GET',`/element/${e}/computedrole`),await wd('GET',`/element/${e}/computedlabel`)]};
  assert.deepEqual(await part('.dz-approval.is-pending'),['region','Approval needed']);
  // The place where “Skip to content” leads.
  await js(`document.getElementById('dz-main').focus()`);
  const passed=[];let at;for(let n=0;n<60;n++){await press(TAB);at=await here();passed.push(at);if(at.in&&at.name.trim()==='Reject')break}
  assert.equal(at.name.trim(),'Reject',JSON.stringify(passed));assert.deepEqual(passed.filter(p=>!p.ring).map(p=>p.name),[],'focus must be visible');await shot('72-keyboard');
  await press(ENTER);await until('rejected',`return !document.querySelector('.dz-approval.is-pending')`);rmSync(join(project,'A11Y.md'));
 });
}
