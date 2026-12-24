import assert from 'node:assert/strict';
import {mkdtempSync, readFileSync, rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {test} from 'node:test';
import {door} from '../src/sign-in.js';

test('only people with the right password come in', () => {
  const folder = mkdtempSync(join(tmpdir(), 'people-')), file = join(folder, 'people.json');
  try {
    const d = door(file, true);
    assert.ok(d.first() && d.start('Ada', 'short').error && d.in('Ada', 'long enough').error);
    const {key} = d.start('Ada', 'long enough');
    assert.deepEqual([d.who(key), d.who('other'), d.who(undefined), d.first()], ['Ada', '', '', false]);
    assert.ok(d.start('Eve', 'long enough').error && d.add('ada', 'long enough').error);
    assert.ok(!readFileSync(file, 'utf8').includes('long enough'));
    // After a new start the people are known, the signed-in browsers are not.
    const again = door(file, false);
    assert.deepEqual([again.needsCode(), again.who(key), again.who(again.in('ADA ', 'long enough').key)], [false, '', 'Ada']);
    for (let i = 0; i < 5; i++) assert.match(again.in('Ada', 'wrong').error, /wrong/);
    assert.match(again.in('Ada', 'long enough').error, /Too many/);
    d.out(key);
    assert.equal(d.who(key), '');
  } finally { rmSync(folder, {recursive: true}); }
});
test('managers look after the others, and one manager always stays', () => {
  const folder = mkdtempSync(join(tmpdir(), 'people-')), file = join(folder, 'people.json');
  try {
    const d = door(file, true), ada = d.start('Ada', 'long enough').key;
    d.add('Ben', 'long enough'); d.add('Eve', 'long enough', 'manager');
    assert.deepEqual(d.people(), [{name: 'Ada', role: 'manager'}, {name: 'Ben', role: 'member'}, {name: 'Eve', role: 'manager'}]);
    const ben = d.in('ben', 'long enough').key;
    assert.ok(!d.manager('Ben') && d.change('Ben', 'king').error && d.change('Zoe', 'member').error);
    d.change('Eve', 'member');
    assert.match(d.change('Ada', 'member').error, /has to stay/);
    assert.match(d.change('Ada', 'removed').error, /has to stay/);
    // A code works once and ends every sign-in made with the old password.
    const {code} = d.reset('ben');
    assert.ok(!readFileSync(file, 'utf8').includes(code) && d.reset('Zoe').error);
    assert.ok(d.renew('Ben', {code: 'guess', password: 'another one'}).error && d.renew('Eve', {code, password: 'another one'}).error && d.renew('Ben', {code, password: 'short'}).error);
    const again = d.renew('Ben', {code, password: 'another one'});
    assert.deepEqual([d.who(ben), d.who(again.key), Boolean(d.renew('Ben', {code, password: 'a third one'}).error), Boolean(d.in('Ben', 'long enough').error)], ['', 'Ben', true, true]);
    assert.ok(d.renew('Ben', {old: 'wrong one', password: 'a third one'}).error && d.renew('Ben', {old: 'another one', password: 'a third one'}).key);
    // Whoever is removed is out at once.
    const last = d.in('Ben', 'a third one').key;
    d.change('Ben', 'removed');
    assert.deepEqual([d.who(last), d.who(ada), Boolean(d.in('Ben', 'a third one').error), d.people().length], ['', 'Ada', true, 2]);
  } finally { rmSync(folder, {recursive: true}); }
});
