import { normalizeSku } from './normalize.js';
import { orderTotal } from './total.js';

export function formatReceipt(sku, price, quantity, customerTier, region) {
  return `${sku}: ${orderTotal(price, quantity, customerTier, region)}`;
}
