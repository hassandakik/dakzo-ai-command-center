import assert from 'node:assert/strict';
import {test} from 'node:test';
import {act, shown} from '../src/answers.js';
import {actions} from '../src/app.js';
import {done, refuse} from '../src/replies.js';

test('the page is told every action with its fields', () => assert.deepEqual(shown().actions.map(a => a.title), Object.keys(actions)));
test('an unknown action is refused', () => assert.throws(() => act('no such action'), /There is no action/));
test('a refused action changes nothing', () => {
  const data = {n: 1};
  actions.probe = {fields: ['a'], run(input, d) { d.n = 2; return input.a ? done(d.n) : refuse('no'); }};
  try {
    assert.deepEqual([act('probe', {a: ' '}, data).ok, data.n], [false, 1]);
    assert.deepEqual([act('probe', {a: 'x'}, data).ok, data.n], [true, 2]);
    actions.probe = {page: 'Probes', opens: true, fields: ['a:picture'], run: (input, d, who) => done([input.a, who])};
    assert.deepEqual([act('probe', {a: 'no picture'}).ok, act('probe', {a: '/pictures/a.png'}, {}, 'Ada').body.result], [false, ['/pictures/a.png', 'Ada']]);
    assert.ok(shown().pages.includes('Probes') && shown().actions.at(-1).opens);
    actions.probe = {fields: ['a:number'], run: input => done(input.a + 1)};
    assert.deepEqual([act('probe', {a: '2.5'}).body.result, act('probe', {a: 'x'}).ok, act('probe', {}).ok], [3.5, false, false]);
  } finally { delete actions.probe; }
});
