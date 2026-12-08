const products = {
  keyboard: { name: 'Keyboard', price: 80 }
};

export function getProduct(id) {
  return products[id];
}
