/** Small Markdown parser. It returns data, never HTML, so model output cannot inject markup. */
export type Inline={t:'text'|'code';v:string}|{t:'strong'|'em'|'del';c:Inline[]}|{t:'link';c:Inline[];href:string}|{t:'br'};
export type Item={blocks:Block[];checked:boolean|null};
export type Block={t:'heading';level:number;c:Inline[]}|{t:'p';c:Inline[]}|{t:'code';lang:string;v:string;open:boolean}|{t:'list';ordered:boolean;start:number;items:Item[]}|{t:'quote';blocks:Block[]}|{t:'table';align:(string|null)[];head:Inline[][];rows:Inline[][][]}|{t:'hr'};

const safeLink=(url:string)=>/^https?:\/\/[^\s]+$/i.test(url);
export function inline(text:string,depth=0):Inline[]{
 const out:Inline[]=[];let plain='';
 const flush=()=>{if(plain){out.push({t:'text',v:plain});plain=''}};
 const push=(node:Inline)=>{flush();out.push(node)};
 let i=0;
 while(i<text.length){
  const rest=text.slice(i),c=text[i];let m:RegExpExecArray|null;
  if(c==='\\'&&(m=/^\\([\\`*_{}[\]()#+\-.!|~>])/.exec(rest))){plain+=m[1];i+=2;continue}
  if(c==='`'&&(m=/^(`+)([\s\S]*?[^`])\1(?!`)/.exec(rest))){push({t:'code',v:m[2].replace(/^ (.*) $/s,'$1')});i+=m[0].length;continue}
  if(depth<6){
   if((c==='*'||c==='_')&&(m=/^(\*\*|__)(?=\S)([\s\S]*?\S)\1/.exec(rest))&&(c==='*'||!/\w/.test(text[i-1]??''))){push({t:'strong',c:inline(m[2],depth+1)});i+=m[0].length;continue}
   if((c==='*'||c==='_')&&(m=/^([*_])(?=[^\s*_])([^\n]*?[^\s*_])\1(?!\1|\w)/.exec(rest))&&!/\w/.test(text[i-1]??'')){push({t:'em',c:inline(m[2],depth+1)});i+=m[0].length;continue}
   if(c==='~'&&(m=/^~~(?=\S)([\s\S]*?\S)~~/.exec(rest))){push({t:'del',c:inline(m[1],depth+1)});i+=m[0].length;continue}
   if((c==='['||c==='!')&&(m=/^!?\[([^\]\n]*)\]\(<?([^\s)>]+)>?(?:\s+"[^"]*")?\)/.exec(rest))){
    if(safeLink(m[2]))push({t:'link',c:inline(m[1]||m[2],depth+1),href:m[2]});else plain+=m[1]||m[2];
    i+=m[0].length;continue;
   }
  }
  if(c==='h'&&!/\w/.test(text[i-1]??'')&&(m=/^https?:\/\/[^\s<>"'`]*[^\s<>"'`.,;:!?)\]*_]/.exec(rest))){push({t:'link',c:[{t:'text',v:m[0]}],href:m[0]});i+=m[0].length;continue}
  if(c==='\n'){push({t:'br'});i++;continue}
  plain+=c;i++;
 }
 flush();
 return out;
}
const cells=(line:string)=>line.trim().replace(/^\||(?<!\\)\|$/g,'').split(/(?<!\\)\|/).map(c=>c.trim().replaceAll('\\|','|'));
const marker=/^(\s*)([-*+]|\d{1,9}[.)])\s+(.*)$/;
const separator=(line:string|undefined)=>!!line&&line.includes('-')&&line.includes('|')&&/^[\s|:-]+$/.test(line);

export function parse(source:string,depth=0):Block[]{
 const lines=source.replace(/\r\n?/g,'\n').split('\n'),out:Block[]=[];let i=0;
 while(i<lines.length){
  const line=lines[i];let m:RegExpExecArray|null;
  if(!line.trim()){i++;continue}
  if((m=/^\s{0,3}(`{3,}|~{3,})\s*([\w+#.-]*)[^`]*$/.exec(line))){
   const fence=m[1],body:string[]=[];let open=true;i++;
   while(i<lines.length){
    const end=lines[i].trim();
    if(end.startsWith(fence)&&end.replaceAll(fence[0],'')===''){open=false;i++;break}
    body.push(lines[i++]);
   }
   out.push({t:'code',lang:m[2].toLowerCase(),v:body.join('\n'),open});continue;
  }
  if((m=/^\s{0,3}(#{1,6})\s+(.*?)\s*#*$/.exec(line))){out.push({t:'heading',level:m[1].length,c:inline(m[2])});i++;continue}
  if(/^\s{0,3}([-*_])(\s*\1){2,}\s*$/.test(line)){out.push({t:'hr'});i++;continue}
  if(/^\s{0,3}>/.test(line)&&depth<8){
   const body:string[]=[];
   while(i<lines.length&&/^\s{0,3}>/.test(lines[i]))body.push(lines[i++].replace(/^\s{0,3}> ?/,''));
   out.push({t:'quote',blocks:parse(body.join('\n'),depth+1)});continue;
  }
  if(line.includes('|')&&separator(lines[i+1])){
   const head=cells(line),align=cells(lines[i+1]).map(c=>c.endsWith(':')?c.startsWith(':')?'center':'end':null),rows:Inline[][][]=[];
   i+=2;
   while(i<lines.length&&lines[i].includes('|')){const row=cells(lines[i++]);rows.push(head.map((_,n)=>inline(row[n]??'')))}
   out.push({t:'table',align,head:head.map(c=>inline(c)),rows});continue;
  }
  if((m=marker.exec(line))&&depth<8){
   const base=m[1].length,ordered=/\d/.test(m[2]),start=parseInt(m[2])||1,items:Item[]=[];
   while(i<lines.length){
    const head=marker.exec(lines[i]);
    if(!head||head[1].length>base+1||head[1].length<base||/\d/.test(head[2])!==ordered)break;
    const task=/^\[([ xX])\]\s+(.*)$/.exec(head[3]),body=[task?task[2]:head[3]],indent=head[1].length+head[2].length+1;
    i++;
    while(i<lines.length){
     const next=lines[i],lead=/^\s*/.exec(next)![0].length;
     if(!next.trim()){
      const after=lines[i+1];
      if(after?.trim()&&/^\s*/.exec(after)![0].length>=Math.min(indent,base+2)){body.push('');i++;continue}
      break;
     }
     if(lead<=base&&(marker.test(next)||/^\s{0,3}(#{1,6}\s|>|```|~~~)/.test(next)))break;
     if(lead<=base&&body[body.length-1]==='')break;
     body.push(next.slice(Math.min(lead,indent)));i++;
    }
    items.push({blocks:parse(body.join('\n'),depth+1),checked:task?task[1]!==' ':null});
    while(i<lines.length&&!lines[i].trim()&&marker.test(lines[i+1]??''))i++;
   }
   out.push({t:'list',ordered,start,items});continue;
  }
  const body=[line.trim()];i++;
  while(i<lines.length&&lines[i].trim()&&!/^\s{0,3}(#{1,6}\s|>|```|~~~)/.test(lines[i])&&!marker.test(lines[i])&&!(lines[i].includes('|')&&separator(lines[i+1])))body.push(lines[i++].trim());
  out.push({t:'p',c:inline(body.join('\n'))});
 }
 return out;
}

export type Token=['k'|'s'|'c'|'n'|'f'|'',string];
const WORDS=new Set('abstract and as assert async await base begin bool boolean break case catch char class const continue crate declare def default delete do double elif else end enum except export extends extern false final finally float fn for foreach from func function global go if impl implements import in instanceof int interface is lambda let long loop match mod module mut namespace new nil none not null of or override package param pass private protected pub public raise readonly ref return select self short static string struct super switch this throw trait true try type typeof union unsafe use using var virtual void when where while with yield None True False SELECT FROM WHERE INSERT INTO UPDATE DELETE CREATE TABLE JOIN ON GROUP BY ORDER LIMIT VALUES SET AND OR NOT NULL'.split(' '));
const HASH=new Set(['py','python','sh','bash','shell','yaml','yml','toml','rb','ruby','ps1','powershell','dockerfile','r','perl','make','ini']);
/** One light tokenizer for all languages: strings, comments, numbers, keywords, calls. */
export function highlight(code:string,lang:string):Token[]{
 if(!lang||lang==='text'||lang==='txt'||code.length>60_000)return [['',code]];
 if(lang==='json')return scan(code,/("(?:\\.|[^"\\\n])*")|(-?\b\d[\d.eE+-]*\b)|\b(true|false|null)\b/g,['s','n','k']);
 const comment=HASH.has(lang)?'#[^\\n]*':lang==='sql'||lang==='lua'?'--[^\\n]*|\\/\\*[\\s\\S]*?(?:\\*\\/|$)':lang==='html'||lang==='xml'?'<!--[\\s\\S]*?(?:-->|$)':'\\/\\/[^\\n]*|\\/\\*[\\s\\S]*?(?:\\*\\/|$)';
 return scan(code,new RegExp(`(${comment})|("(?:\\\\.|[^"\\\\\\n])*"|'(?:\\\\.|[^'\\\\\\n])*'|\`(?:\\\\.|[^\`\\\\])*\`)|(\\b\\d[\\d_.xa-fA-F]*\\b)|([A-Za-z_$][\\w$]*)(?=(\\s*\\()?)`,'g'),['c','s','n','']);
}
function scan(code:string,pattern:RegExp,kinds:Token[0][]):Token[]{
 const out:Token[]=[];let last=0;
 const add=(kind:Token[0],text:string)=>{if(!text)return;const end=out[out.length-1];if(end&&end[0]===kind)end[1]+=text;else out.push([kind,text])};
 for(const m of code.matchAll(pattern)){
  add('',code.slice(last,m.index));
  const group=kinds.findIndex((_,n)=>m[n+1]!==undefined);
  let kind=kinds[group]??'';
  if(kinds[group]===''&&group===3)kind=WORDS.has(m[0])?'k':m[5]?'f':'';
  add(kind,m[0]);last=m.index+m[0].length;
 }
 add('',code.slice(last));
 return out;
}
