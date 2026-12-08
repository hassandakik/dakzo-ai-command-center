import test from 'node:test';
import assert from 'node:assert/strict';
import { normalizeSku } from '../src/normalize.js';
import { lineSubtotal } from '../src/subtotal.js';
import { discountRate } from '../src/discount.js';
import { taxRate } from '../src/tax.js';
import { shippingFee } from '../src/shipping.js';
import { orderTotal } from '../src/total.js';
import { formatReceipt } from '../src/receipt.js';

test('SKU normalization trims and uppercases', () => {
  assert.equal(normalizeSku('  kb-42 '), 'KB-42');
});

test('line subtotal uses quantity', () => {
  assert.equal(lineSubtotal(25, 4), 100);
});

test('gold customers receive ten percent discount', () => {
  assert.equal(discountRate('gold'), 0.1);
});

test('EU orders use twenty percent tax', () => {
  assert.equal(taxRate('EU'), 0.2);
});

test('shipping is free from one hundred net', () => {
  assert.equal(shippingFee(100), 0);
  assert.equal(shippingFee(99), 10);
});

test('order total composes subtotal discount tax and shipping', () => {
  assert.equal(orderTotal(50, 2, 'gold', 'EU'), 108);
});

test('receipt uses normalized SKU and fixed currency formatting', () => {
  assert.equal(formatReceipt(' kb-42 ', 50, 2, 'gold', 'EU'), 'KB-42: $108.00');
});
