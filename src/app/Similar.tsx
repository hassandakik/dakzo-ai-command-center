import React from 'react';
import {t} from './i18n';
import {Button,Dialog} from './ui';

export type Near={run_id:string;conversation_id:string;title:string;text:string;running:boolean;status:string;how:'words'|'meaning'};
export type Choice='join'|'own'|null;
/** A new request is much like an open task: join them, or start it anyway. */
export function Similar({near,text,answer}:{near:Near;text:string;answer:(c:Choice)=>void}){
 return <Dialog title={t('There is a similar open task')} onClose={()=>answer(null)}>
  <p>{near.running?t('It is running now. Your text can be added there and applies at its next step.'):t('It ended without being done. Your text can go on there, with everything it already knows.')}</p>
  <dl className="dz-facts"><dt>{t('Open task')}</dt><dd dir="auto"><strong>{near.title}</strong><br/>{near.text}</dd><dt>{t('Your new text')}</dt><dd dir="auto">{text.slice(0,300)}</dd></dl>
  <p className="dz-muted">{near.how==='words'?t('Noticed by its words.'):t('Noticed by its meaning.')} {t('Nothing is joined unless you say so.')}</p>
  <footer className="dz-actions"><Button onClick={()=>answer('own')}>{t('Start a task of its own')}</Button><Button kind="primary" onClick={()=>answer('join')}>{t('Join them')}</Button></footer></Dialog>;
}
