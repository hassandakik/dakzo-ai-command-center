import React,{useEffect,useState} from 'react';
import {work} from './ProjectTools';
import {bytes} from './logic';
import {label,t} from './i18n';
import {Failed,useLoad} from './ui';

type Kind={kind:string;count:number;memory:number|null;processor:number|null;hidden:boolean};
/** Measured only while the owner looks, so that looking costs next to nothing. */
function Table(){
 const found=useLoad(()=>work<{known:boolean;list:Kind[]}>({do:'processes'}),[]),s=found.data;
 useEffect(()=>{const timer=setInterval(found.reload,5000);return()=>clearInterval(timer)},[]);
 if(found.error&&!s)return <Failed text={found.error} retry={found.reload}/>;
 if(!s)return <p role="status">{t('Measuring…')}</p>;
 if(!s.known)return <p className="dz-muted">{t('This computer does not tell DAKZO about its processes: unavailable.')}</p>;
 return <><table className="dz-usage"><thead><tr><th scope="col">{t('Part')}</th><th scope="col">{t('Memory in use')}</th><th scope="col">{t('Processor')}</th></tr></thead><tbody>{s.list.map(k=><tr key={k.kind} data-kind={k.kind}><th scope="row">{label(`process_${k.kind}`)}{k.count>1&&` (${k.count})`}</th>
  {k.count===0?<td colSpan={2}>{k.hidden?t('unavailable: it answers, but its process cannot be seen'):t('not running now')}</td>:<><td>{k.memory===null?t('unavailable'):bytes(k.memory)}</td><td>{k.processor===null?t('unavailable'):`${k.processor}%`}</td></>}</tr>)}</tbody></table>
  <p className="dz-muted">{t('Share of the whole computer over the last seconds. Memory that several parts share is counted for each.')}</p></>;
}
export function Processes(){
 const [open,setOpen]=useState(false);
 return <details className="dz-processes" onToggle={e=>setOpen((e.target as HTMLDetailsElement).open)}><summary>{t('What DAKZO uses of this computer')}</summary>{open&&<Table/>}</details>;
}
