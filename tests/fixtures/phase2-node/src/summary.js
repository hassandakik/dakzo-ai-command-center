import { getProduct } from './catalog.js';
import { lineTotal } from './pricing.js';

export function summarizeOrder(productId, quantity, discount) {
  const product = getProduct(productId);
  const total = lineTotal(product.price, quantity, discount);
  return `${product.name}: ${total}`;
}
