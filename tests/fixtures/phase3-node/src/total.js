import { lineSubtotal } from './subtotal.js';
import { discountRate } from './discount.js';
import { taxRate } from './tax.js';
import { shippingFee } from './shipping.js';

export function orderTotal(price, quantity, customerTier, region) {
  return lineSubtotal(price, quantity);
}
