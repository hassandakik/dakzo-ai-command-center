// Offline only. Inputs are an independently retained version manifest, a B2
// b2_get_file_info response and bytes downloaded by that same file ID.
// The caller must authenticate the source, manifest and clock separately.
import { createHash } from 'node:crypto';
import { parseStrict } from '../g02/authority.mjs';

const requireValue = ok => { if (!ok) throw Error('archive copy unconfirmed'); };
const positive = n => Number.isSafeInteger(n) && n > 0;

export function checkArchiveCopy(manifest, metadata, downloaded, now) {
  const pin = parseStrict(manifest);
  const info = parseStrict(metadata);
  requireValue(positive(now) && positive(pin.requiredUntil) && now < pin.requiredUntil);
  for (const key of ['accountId','bucketId','fileId','fileName']) {
    const value = pin[key];
    requireValue(typeof value === 'string' && value.trim().length > 0 &&
      Buffer.byteLength(value) <= 1024 && value === info[key]);
  }
  requireValue(info.action === 'upload' && positive(info.uploadTimestamp) && info.uploadTimestamp <= now);
  const lock = info.fileRetention;
  requireValue(lock?.isClientAuthorizedToRead === true && lock.value?.mode === 'compliance' &&
    positive(lock.value.retainUntilTimestamp) && lock.value.retainUntilTimestamp >= pin.requiredUntil);
  requireValue(positive(pin.length) && pin.length <= 1048576 && info.contentLength === pin.length);
  requireValue(Buffer.isBuffer(downloaded) && ArrayBuffer.isView(downloaded));
  const proto = Object.getPrototypeOf(Uint8Array.prototype);
  const get = name => Object.getOwnPropertyDescriptor(proto,name).get.call(downloaded);
  requireValue(get('byteLength') === pin.length);
  const bytes = Buffer.from(new Uint8Array(get('buffer'),get('byteOffset'),pin.length));
  requireValue(createHash('sha256').update(bytes).digest('hex') === pin.sha256);
  return Object.freeze({copyMatches:true,latestProven:false,authorizes_execution:false});
}
