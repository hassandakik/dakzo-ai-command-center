import assert from 'node:assert/strict';
import test from 'node:test';
import {actionFor,combination,keysOf,refused,shown} from '../../src/app/shortcuts.ts';
import {boardsOf,homeOf,isHidden,isOff} from '../../src/app/modules.ts';

const press=(key:string,o:Partial<Record<'ctrlKey'|'shiftKey'|'altKey'|'metaKey',boolean>>={ctrlKey:true})=>({key,ctrlKey:false,shiftKey:false,altKey:false,metaKey:false,...o});
test('changed shortcuts replace the usual keys and damaged ones fall back',()=>{
 const keys=keysOf('{"new":"j","tasks":"shift+t"}');
 assert.equal(actionFor(keys,press('j')),'new');assert.equal(actionFor(keys,press('n')),undefined);assert.equal(actionFor(keys,press('k')),'search');
 assert.equal(actionFor(keys,press('T',{ctrlKey:true,shiftKey:true})),'tasks');assert.equal(actionFor(keys,press('t')),undefined);
 assert.equal(actionFor(keys,press('j',{})),undefined);assert.equal(actionFor(keys,press('j',{ctrlKey:true,altKey:true})),undefined);
 for(const bad of [undefined,'','no json','[1]','null','{"new":5}'])assert.equal(keysOf(bad).new,'n');
 assert.equal(shown('shift+t'),'Ctrl+Shift+T');assert.equal(combination(press('Enter')),'');
});
test('keys that are needed or taken are refused',()=>{
 const keys=keysOf(undefined);
 assert.deepEqual(refused(keys,'new','c'),{why:'reserved'});assert.deepEqual(refused(keys,'new','k'),{why:'taken',by:'search'});
 assert.equal(refused(keys,'new','n'),undefined);assert.equal(refused(keys,'new','shift+c'),undefined);
});
test('home, hidden and switched off parts',()=>{
 assert.equal(homeOf({}),'chat');assert.equal(homeOf({home:'dashboard'}),'dashboard');assert.equal(homeOf({home:'dashboard',modules_off:'dashboard'}),'chat');assert.equal(homeOf({home:'schedules'}),'schedules');assert.equal(homeOf({home:'schedules',modules_off:'memory,schedules'}),'chat');assert.equal(homeOf({home:'elsewhere'}),'chat');
 assert.equal(isHidden({view:'simple'},'services'),true);assert.equal(isOff({view:'simple'},'services'),false);assert.equal(isHidden({view:'simple'},'security'),false);assert.equal(isHidden({modules_off:'history'},'history'),true);
 assert.deepEqual(boardsOf({dashboards:'{"active":"gone","list":{"Work":"day"}}'}),{active:'',list:{Work:'day'}});assert.deepEqual(boardsOf({dashboards:'x'}),{active:'',list:{}});
});
