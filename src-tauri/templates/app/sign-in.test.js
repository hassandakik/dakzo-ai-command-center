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
