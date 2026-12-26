import assert from 'node:assert/strict';
import test from 'node:test';
import {applyDelta,bytes,dictated,diffStat,duration,groupByDay,mergeConversation,speakable,speechLanguage} from '../../src/app/logic.ts';
import {highlight,inline,parse,type Block} from '../../src/app/markdown.ts';
import type {Conversation,Summary} from '../../src/app/api.ts';

const chat=(content:string,status='streaming')=>({id:'c',messages:[{id:'m',role:'assistant',content,status}],runs:[]}) as unknown as Conversation;
const delta=(text:string,length:number)=>({conversation_id:'c',message_id:'m',text,length});
test('streamed text is added once, in order, and a gap is reported instead of guessed',()=>{
 const a=applyDelta(chat('Hel'),delta('lo',5));
 assert.equal(a.conversation.messages[0].content,'Hello');assert.equal(a.gap,false);
 assert.equal(applyDelta(a.conversation,delta('lo',5)).conversation,a.conversation);
 assert.deepEqual([applyDelta(chat('Hel'),delta('!',9)).gap,applyDelta(chat('Hel'),delta('!',9)).conversation.messages[0].content],[true,'Hel']);
 assert.equal(applyDelta(chat('Hell'),delta('llo',5)).conversation.messages[0].content,'Hello');
 assert.equal(applyDelta(chat('é'),delta('😀',3)).conversation.messages[0].content,'é😀');
});
test('a slightly older saved copy cannot shorten live text, but a finished answer replaces it',()=>{
 assert.equal(mergeConversation(chat('Hello wor'),chat('Hello')).messages[0].content,'Hello wor');
 assert.equal(mergeConversation(chat('Hello wor'),chat('Other')).messages[0].content,'Other');
 assert.equal(mergeConversation(chat('Hello wor'),chat('Hello','done')).messages[0].content,'Hello');
});
test('Markdown is parsed to data and unsafe links lose their target',()=>{
 assert.deepEqual(inline('a **b _c_** `x*y` <script>'),[{t:'text',v:'a '},{t:'strong',c:[{t:'text',v:'b '},{t:'em',c:[{t:'text',v:'c'}]}]},{t:'text',v:' '},{t:'code',v:'x*y'},{t:'text',v:' <script>'}]);
 assert.deepEqual(inline('[x](javascript:alert(1))').some(n=>n.t==='link'),false);
 assert.deepEqual(inline('see https://a.example/b.').at(-2),{t:'link',c:[{t:'text',v:'https://a.example/b'}],href:'https://a.example/b'});
 assert.deepEqual(inline('snake_case_name 2*3*4'),[{t:'text',v:'snake_case_name 2*3*4'}]);
});
test('Markdown blocks: fences, nested lists, tasks, tables',()=>{
 const kinds=(b:Block[])=>b.map(x=>x.t);
 assert.deepEqual(kinds(parse('# T\ntext\n- a\n  - b\n- [x] c\n\n> q\n\n---\n|a|b|\n|-|-:|\n|1|2\\|3|')),['heading','p','list','quote','hr','table']);
 const list=parse('1. a\n   ```js\n   x\n   ```\n2. b\n   - c')[0];
 assert.ok(list.t==='list'&&list.items.length===2&&list.items[0].blocks[1].t==='code'&&list.items[1].blocks[1].t==='list');
 const open=parse('```py\nprint(1)')[0];assert.ok(open.t==='code'&&open.open&&open.v==='print(1)');
 const table=parse('|a|b|\n|-|-:|\n|1|2\\|3|')[0];assert.ok(table.t==='table'&&table.rows[0][1][0].t==='text'&&table.align[1]==='end');
});
test('hostile Markdown finishes quickly and highlighting never changes the code',()=>{
 const start=performance.now();
 for(const text of ['*'.repeat(20000),'[('.repeat(10000),'> '.repeat(5000),'`'.repeat(20000),'- '.repeat(5000),'**a '.repeat(5000)])parse(text);
 assert.ok(performance.now()-start<4000,`${performance.now()-start} ms`);
 for(const [code,lang] of [['const a="x"; // y\nf(1)','ts'],['# c\nx=\'1\'','py'],['{"a":[1,true]}','json'],['SELECT 1 -- x','sql'],['`unclosed','js']])assert.equal(highlight(code,lang).map(x=>x[1]).join(''),code);
 assert.deepEqual(highlight('return f(1)','ts').map(x=>x[0]),['k','','f','','n','']);
});
test('display helpers',()=>{
 assert.deepEqual([duration(1234),duration(65_000),duration(3_720_000),bytes(900),bytes(1536),bytes(5*1024**3)],['1.2s','1m 5s','1h 2m','900 B','1.5 KB','5.0 GB']);
 assert.deepEqual(diffStat('--- a\n+++ b\n@@\n-x\n+y\n+z'),{added:2,removed:1});
 const now=new Date(2026,11,22,9),at=(d:Date)=>({updated_ms:d.getTime()}) as Summary;
 assert.deepEqual(groupByDay([at(new Date(2026,11,22,0,1)),at(new Date(2026,11,21,23)),at(new Date(2026,0,1))],now).map(g=>g[0]),['Today','Yesterday','Older']);
 assert.equal(speakable('# Hi\n- **a** [b](https://x)\n```js\nx\n```'),'Hi a b');
 assert.equal(speechLanguage('مرحبا','en'),'ar');
});

test('dictated words continue what is written and only new sentences get a capital',()=>{
 assert.equal(dictated('','fix the cart'),'Fix the cart');
 assert.equal(dictated('Fix the cart','and test it '),'Fix the cart and test it');
 assert.equal(dictated('Done. ','then stop'),'Done. Then stop');
 assert.equal(dictated('Keep','  '),'Keep');
 assert.equal(dictated('مرحبا','كيف الحال'),'مرحبا كيف الحال');
});

test('native edit summaries count source lines that look like diff headers',()=>{
 assert.deepEqual(diffStat('@@ line 4 @@\n context\n---old\n--- old header\n+++new\n+++ new header\n+\n'),{added:3,removed:2});
});
test('unified patches count header-like content but not file headers across hunks and files',()=>{
 const patch=['diff --git a/a b/a','--- a/a','+++ b/a','@@ -1,2 +1,2 @@','--- old','+++ new',' context','@@ -9 +9 @@','---','+++','\\ No newline at end of file','--- a/b','+++ b/b','@@ -0,0 +1 @@','+++ created','diff --git a/c b/c','--- a/c','+++ /dev/null','@@ -1 +0,0 @@','--- removed',''].join('\n');
 assert.deepEqual(diffStat(patch),{added:3,removed:3});
 assert.deepEqual(diffStat('diff --git a/a b/a\nBinary files a/a and b/a differ\n'),{added:0,removed:0});
});
