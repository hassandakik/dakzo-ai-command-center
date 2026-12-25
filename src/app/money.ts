/** Amounts are kept in billionths of a dollar. */
export const DOLLAR=1e9;
export const dollars=(n:number)=>`$${(n/DOLLAR).toFixed(n>0&&n<DOLLAR/100?4:2)}`;
/** A highest amount is rounded up, never down. */
export const ceiling=(n:number)=>dollars(Math.ceil(n/(DOLLAR/100))*(DOLLAR/100));
