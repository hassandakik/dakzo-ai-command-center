import test from 'node:test';
import assert from 'node:assert/strict';
import { getProduct } from '../src/catalog.js';
import { lineTotal } from '../src/pricing.js';
import { summarizeOrder } from '../src/summary.js';

test('catalog lookup is case insensitive', () => {
  assert.equal(getProduct('KEYBOARD').name, 'Keyboard');
});

test('line totals apply quantity and discount', () => {
  assert.equal(lineTotal(80, 2, 0.1), 144);
});

test('order summaries use the related catalog and pricing behavior', () => {
  assert.equal(summarizeOrder('KEYBOARD', 2, 0.1), 'Keyboard — $144.00');
});
