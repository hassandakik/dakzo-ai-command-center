import React,{memo,useMemo,useState} from 'react';
import {call} from './api';
import {highlight,parse,type Block,type Inline} from './markdown';
import {t} from './i18n';
import {CopyButton,useAct,useApp} from './ui';

export function useLink(){
 const {confirm}=useApp(),act=useAct();
 return async(href:string)=>{
  if(await confirm({title:t('Open this link in your browser?'),body:<code className="dz-url">{href}</code>,action:t('Open link')}))await act(()=>call('open_link',{url:href}));
 };
}
function Spans({nodes}:{nodes:Inline[]}){
 const open=useLink();
 return <>{nodes.map((n,i)=>{
  switch(n.t){
   case 'text':return <React.Fragment key={i}>{n.v}</React.Fragment>;
   case 'code':return <code key={i} dir="ltr">{n.v}</code>;
   case 'br':return <br key={i}/>;
   case 'strong':return <strong key={i}><Spans nodes={n.c}/></strong>;
   case 'em':return <em key={i}><Spans nodes={n.c}/></em>;
   case 'del':return <del key={i}><Spans nodes={n.c}/></del>;
   case 'link':return <button key={i} type="button" className="dz-link" title={n.href} onClick={()=>void open(n.href)}><Spans nodes={n.c}/></button>;
  }
 })}</>;
}
export function Diff({text}:{text:string}){
 return <pre className="dz-diff" dir="ltr" tabIndex={0}>{text.split('\n').map((line,i)=><span key={i} className={line.startsWith('@@')?'at':line.startsWith('+')?'add':line.startsWith('-')?'del':''}>{line||' '}{'\n'}</span>)}</pre>;
}
export const Code=memo(function Code({text,lang,open}:{text:string;lang:string;open?:boolean}){
 const [wrap,setWrap]=useState(false);
 const tokens=useMemo(()=>open||lang==='diff'?null:highlight(text,lang),[text,lang,open]);
 return <figure className="dz-code"><figcaption><span>{lang||t('Text')}</span><button type="button" aria-pressed={wrap} onClick={()=>setWrap(!wrap)}>{t('Wrap')}</button><CopyButton text={text} label={t('Copy code')}/></figcaption>
  {lang==='diff'?<Diff text={text}/>:<pre dir="ltr" tabIndex={0} className={wrap?'wrap':''}><code>{tokens?tokens.map(([kind,value],i)=>kind?<span key={i} className={`tk-${kind}`}>{value}</span>:value):text}</code></pre>}</figure>;
});
function Blocks({blocks}:{blocks:Block[]}){
 return <>{blocks.map((b,i)=>{
  switch(b.t){
   case 'heading':{const Tag=`h${Math.min(6,b.level+2)}` as 'h3';return <Tag key={i} dir="auto"><Spans nodes={b.c}/></Tag>}
   case 'p':return <p key={i} dir="auto"><Spans nodes={b.c}/></p>;
   case 'code':return <Code key={i} text={b.v} lang={b.lang} open={b.open}/>;
   case 'hr':return <hr key={i}/>;
   case 'quote':return <blockquote key={i} dir="auto"><Blocks blocks={b.blocks}/></blockquote>;
   case 'table':return <div key={i} className="dz-table" tabIndex={0}><table dir="auto"><thead><tr>{b.head.map((c,n)=><th key={n} scope="col" className={b.align[n]?`dz-${b.align[n]}`:''}><Spans nodes={c}/></th>)}</tr></thead><tbody>{b.rows.map((r,n)=><tr key={n}>{r.map((c,k)=><td key={k} className={b.align[k]?`dz-${b.align[k]}`:''}><Spans nodes={c}/></td>)}</tr>)}</tbody></table></div>;
   case 'list':{
    const items=b.items.map((item,n)=><li key={n} dir="auto" className={item.checked===null?'':'dz-check'}>{item.checked!==null&&<input type="checkbox" checked={item.checked} readOnly tabIndex={-1} aria-label={item.checked?t('Done'):t('Not done')}/>}{item.blocks.length===1&&item.blocks[0].t==='p'?<Spans nodes={item.blocks[0].c}/>:<Blocks blocks={item.blocks}/>}</li>);
    return b.ordered?<ol key={i} start={b.start}>{items}</ol>:<ul key={i}>{items}</ul>;
   }
  }
 })}</>;
}
export const Markdown=memo(function Markdown({text}:{text:string}){const blocks=useMemo(()=>parse(text),[text]);return <div className="dz-md"><Blocks blocks={blocks}/></div>});
