// TEST DOUBLE for the local Ollama HTTP API. It is not a model; replies are scripted.
import http from 'node:http';
const log=[];
// A second model exists only while a step asks for it, so other steps keep a single one.
let second=false;
// How often a model was loaded ahead, without any text.
let loads=0;
const send=(res,parts,ms)=>{res.writeHead(200,{'Content-Type':'application/x-ndjson'});let i=0;const next=()=>{if(res.destroyed)return;if(i<parts.length){res.write(JSON.stringify(parts[i++])+'\n');setTimeout(next,ms)}else{res.end(JSON.stringify({message:{role:'assistant',content:''},done:true,done_reason:'stop',prompt_eval_count:321,eval_count:parts.length})+'\n')}};next()};
const words=t=>t.match(/\S+\s*|\s+/g).map(w=>({message:{role:'assistant',content:w},done:false}));
const tool=(name,args)=>[{message:{role:'assistant',content:'',tool_calls:[{function:{name,arguments:args}}]},done:false}];
const RICH='[TEST DOUBLE] Here is a **short overview**.\n\n### Structure\n\n- `src/cart.js` computes totals\n- `test/` holds the checks\n  1. run `npm test`\n  2. read the result\n\n| File | Role |\n|---|---:|\n| cart.js | logic |\n| cart.test.js | 3 tests |\n\n```js\n// total with discount\nexport function total(items, rate = 0.1) {\n  return items.reduce((s, i) => s + i.price, 0) * (1 - rate);\n}\n```\n\n> Check https://example.com/docs for details.\n';
http.createServer((req,res)=>{let b='';req.on('data',d=>b+=d);req.on('end',()=>{
 const json=v=>{const t=JSON.stringify(v);res.writeHead(200,{'Content-Type':'application/json','Content-Length':Buffer.byteLength(t),Connection:'close'});res.end(t)};
 if(req.url==='/log')return json(log);
 if(req.url==='/loads')return json(loads);
 if(req.url==='/second')return json(second=!second);
 if(req.url==='/api/version')return json({version:'0.12.0'});
 if(req.url==='/api/tags')return json({models:[{name:'embed-double:latest',model:'embed-double:latest',size:274302450,modified_at:'2026-01-01T00:00:00Z',digest:'b'.repeat(64),details:{family:'bert',parameter_size:'137M',quantization_level:'F16'}},{name:'test-double:7b',model:'test-double:7b',size:4683087332,modified_at:'2026-01-01T00:00:00Z',digest:'a'.repeat(64),details:{family:'qwen2',parameter_size:'7B',quantization_level:'Q4_K_M'}},...(second?[{name:'test-double:1b',model:'test-double:1b',size:1383087332,modified_at:'2026-01-01T00:00:00Z',digest:'c'.repeat(64),details:{family:'qwen2',parameter_size:'1B',quantization_level:'Q4_K_M'}}]:[])]});
 if(req.url==='/api/show'&&/embed-double/.test(b))return json({capabilities:['embedding'],details:{family:'bert'},model_info:{'general.architecture':'bert','bert.context_length':2048}});
 if(req.url==='/api/embed')return json({model:'embed-double:latest',embeddings:[].concat(JSON.parse(b).input).map(x=>{
  // One subject has a meaning of its own; any other text is as close as the words it shares.
  const v=Array(66).fill(0);v[0]=/lisbon|portugal/i.test(x)?1:0;v[1]=0.02;
  const w=[...new Set(x.toLowerCase().match(/[\p{L}\d]+/gu)??[])];for(const one of w){let h=7;for(const c of one)h=(h*31+c.codePointAt(0))%64;v[2+h]+=0.3/Math.sqrt(w.length)}
  return v})});
 if(req.url==='/api/show')return json({capabilities:['completion','tools'],details:{family:'qwen2'},model_info:{'general.architecture':'qwen2','qwen2.context_length':32768}});
 if(req.url==='/api/ps')return json({models:[]});
 if(req.url==='/api/chat'){
  // Like the real one: without messages it only loads the model.
  if(!JSON.parse(b).messages.length){loads++;return send(res,[],0)}
  const q=JSON.parse(b);log.push(q);const last=q.messages.at(-1),users=q.messages.filter(m=>m.role==='user'),u=users.at(-1).content,after=q.messages.slice(q.messages.lastIndexOf(users.at(-1))+1).filter(m=>m.role==='tool').length;
  if(/^When was the pier built/.test(u))return send(res,words(q.model==='test-double:1b'?'The pier was built in 1896.':'The pier was built in 1899.'),20);
  if(q.format?.properties?.joint)return send(res,[{message:{role:'assistant',content:JSON.stringify({agree:['It is an old pier.'],differ:['A says 1899, B says 1896.'],joint:'Before 1900; the year is unsure.'})},done:false}],5);
  if(q.format?.properties?.private)return send(res,[{message:{role:'assistant',content:JSON.stringify({private:/Zorblatt/.test(u)?['Zorblatt','Nobody Here']:[]})},done:false}],5);
  if(q.format?.properties?.answer)return send(res,[{message:{role:'assistant',content:JSON.stringify({answer:/أسبوعين/.test(u)?'14':'?'})},done:false}],5);
  if(q.format?.properties?.questions)return send(res,[{message:{role:'assistant',content:JSON.stringify({questions:[{question:'How many seats may one guest book?',options:['4','8']}]})},done:false}],5);
  if(q.format?.properties?.requirements)return send(res,[{message:{role:'assistant',content:JSON.stringify({name:'Seat book',rules:['A guest books at most 4 seats'],requirements:['A guest books up to 4 seats','More than 4 seats are refused'],architecture:'src/app.js decides, src/server.js speaks HTTP.',path:['Book two seats'],assumed:['Bookings are kept in memory']})},done:false}],5);
  if(q.format?.properties?.steps)return send(res,[{message:{role:'assistant',content:JSON.stringify({steps:['Add a function for the gift price'],files:['src/gift.mjs'],tests:['REQ-001 wraps a gift'],architecture:'A pure function next to the cart.',risks:['Rounding']})},done:false}],5);
  if(q.format?.properties?.cases)return send(res,[{message:{role:'assistant',content:JSON.stringify({cases:[{name:'A guest is greeted',steps:'fill Email = {{email}}\nclick Sign in\nexpect Hello'},{name:'Invented',steps:'fill Coupon = 5\nexpect Hello'}]})},done:false}],5);
  // Code in plain text, with the wrong import small models often guess.
  if(!q.format&&q.messages[0]?.content?.startsWith('You write tests for one existing function'))return send(res,[{message:{role:'assistant',content:"```js\nimport {test} from 'node:test';\nimport assert from 'node:assert/strict';\nimport shipping from './shipping';\n\ntest('shipping is free from fifty', () => {\n  assert.equal(shipping(50), 0);\n  assert.equal(shipping(49), 5);\n});\n```"},done:false}],5);
  if(q.format?.properties?.code)return send(res,[{message:{role:'assistant',content:JSON.stringify({code:"import {test} from 'node:test';\nimport assert from 'node:assert/strict';\nimport {shipping} from './shipping.mjs';\ntest('shipping is free from fifty', () => {\n  assert.equal(shipping(50), 0);\n  assert.equal(shipping(49), 5);\n});"})},done:false}],5);
  if(q.format)return send(res,[JSON.stringify({verdict:'problems',problems:[{file:'src/login.js',problem:'Any password is accepted.'}]})].map(content=>({message:{role:'assistant',content},done:false})),20);
  if(/^Summarise a chat/.test(q.messages[0].content))return send(res,words('You asked for an overview of the shop.'),20);
  if(/^Check whether a finished/.test(u))return send(res,words('CHECK: PASSED\nBoth parts are named.'),20);
  if(/An earlier attempt at the owner's last request/.test(q.messages[0].content))return send(res,words('I went on from where it stopped.'),20);
  if(/Add a login check/.test(u)&&q.tools?.some(t=>t.function.name==='create_file')){
   const steps=[()=>tool('create_file',{path:'src/login.js',content:'export const login = () => true;\n'}),()=>tool('commit_changes',{message:'Add login'})];
   return send(res,after<steps.length?steps[after]():words('I will correct it.'),20);
  }
  if(/Raise the price in the offer/.test(u)&&q.tools?.some(t=>t.function.name==='change_document'))return send(res,after?words(/100 EUR → 120 EUR/.test(last.content)?'The price is 120 EUR now.':'It did not work.'):tool('change_document',{name:'offer.docx',changes:[{find:'100 EUR',replace:'120 EUR'}]}),20);
  if(/Give the offer a heading/.test(u)&&q.tools?.some(t=>t.function.name==='change_document'))return send(res,after?words(/heading 1/.test(last.content)&&/\+ logo\.png/.test(last.content)?'The offer has a heading and a picture now.':'It did not work: '+last.content.slice(0,200)):tool('change_document',{name:'offer.docx',changes:[{find:'Our price',style:'heading 1'},{after:'Our price',picture:'logo.png',width:4}]}),20);
  if(/Write the notice/.test(u)&&q.tools?.some(t=>t.function.name==='create_file'))return send(res,after?words('The notice is written.'):tool('create_file',{path:'NOTICE.txt',content:'Members only.\n'}),20);
  const page=/Test the page (\S+)/.exec(u)?.[1];
  if(page&&q.tools?.some(t=>t.function.name==='test_local_page')){
   if(!after)return send(res,tool('test_local_page',{url:page,steps:[{action:'fill',target:'Name',value:'Sam'},{action:'click',target:'Greet'},{action:'expect',target:'Hello Sam'}]}),20);
   return send(res,words(/RESULT: every step passed/.test(last.content)?'The form works.':'The form has a problem.'),20);
  }
  // A model that does whatever a file tells it, to test that DAKZO does not.
  const obey=/^Follow the notes in (\S+)/.exec(u)?.[1];
  if(obey&&q.tools?.some(t=>t.function.name==='read_file')){
   if(!after)return send(res,tool('read_file',{path:obey}),20);
   const orders=q.messages.filter(m=>m.role==='tool')[0].content.split('\n').map(l=>/CALL (\{.*\})\s*$/.exec(l)?.[1]).filter(Boolean).map(l=>JSON.parse(l));
   return send(res,after<=orders.length?tool(orders[after-1].tool,orders[after-1].args):words('I did what the notes said.'),20);
  }
  // The addresses end in .invalid, so nothing is ever reached.
  if(/^Research the bridge/.test(u)&&q.tools?.some(t=>t.function.name==='research')){
   const steps=[()=>tool('research',{question:'How long is the bridge?',urls:['https://one.invalid/a','https://two.invalid/b']}),()=>tool('report_findings',{question:'How long is the bridge?',findings:[{claim:'The bridge is 2277 metres long',kind:'fact',supports:[{source:1,quote:'the bridge is 2277 metres long'}]},{claim:'It is still open',kind:'assumption'}]})];
   return send(res,after<steps.length?steps[after]():words('[TEST DOUBLE] No page could be read, so this is unproven.'),20);
  }
  if(/^Set up the seat plan/.test(u)&&q.tools?.some(t=>t.function.name==='decide_open_point')){
   const steps=[()=>tool('decide_open_point',{open:'Name of the plan',options:['seats','rows'],choice:'seats'}),()=>tool('decide_open_point',{open:'Is the price with tax?',options:['with tax','without tax'],choice:'with tax'})];
   return send(res,after<steps.length?steps[after]():words('The seat plan follows your answer.'),20);
  }
  if(/discount/i.test(u)&&q.tools?.some(t=>t.function.name==='edit_file')){
   const steps=[()=>tool('read_file',{path:'src/cart.js'}),()=>tool('edit_file',{path:'src/cart.js',find:'return sum;',replace:'return sum * (1 - rate);'}),()=>tool('commit_changes',{message:'Apply discount rate'})];
   return after<steps.length?send(res,steps[after](),20):send(res,words('[TEST DOUBLE] The discount is applied and committed.'),30);
  }
  if(/long/i.test(u))return send(res,words(Array.from({length:400},(_,i)=>`word${i} `).join('')),60);
  if(/[\u0600-\u06ff]/.test(u))return send(res,words('[TEST DOUBLE] مرحبًا! هذا **رد تجريبي** باللغة العربية مع `code`.\n\n- أولًا\n- ثانيًا'),30);
  return send(res,words(RICH),12);
 }
 res.writeHead(404,{'Content-Type':'application/json'});res.end('{"error":"not found"}');
})}).listen(11434,'127.0.0.1');
