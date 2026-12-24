// Pictures arrive as text inside the request and are kept as files of their
// own. Only real PNG, JPEG, GIF and WebP pictures are taken.
import {createHash} from 'node:crypto';
import {mkdirSync, readFileSync, writeFileSync} from 'node:fs';
import {join} from 'node:path';

const KINDS = {png: 'image/png', jpg: 'image/jpeg', gif: 'image/gif', webp: 'image/webp'};
const NAME = /^\/pictures\/([0-9a-f]{32}\.(png|jpg|gif|webp))$/;
const kind = b => b.length < 12 ? '' : b.readUInt32BE(0) === 0x89504e47 ? 'png' : b.readUIntBE(0, 3) === 0xffd8ff ? 'jpg' : b.toString('latin1', 0, 4) === 'GIF8' ? 'gif' : b.toString('latin1', 0, 4) === 'RIFF' && b.toString('latin1', 8, 12) === 'WEBP' ? 'webp' : '';

// Turns what the page sent into the name an action gets; the bytes are kept
// only once the action has accepted them.
export function taken(input, fields) {
  const next = {...input}, found = [];
  for (const [key, type] of fields.map(f => f.split(':'))) {
    const m = type === 'picture' && /^data:[\w/+.-]*;base64,([A-Za-z0-9+/=]+)$/.exec(next[key] ?? '');
    if (!m) continue;
    const bytes = Buffer.from(m[1], 'base64'), end = kind(bytes);
    if (!end || bytes.length > 2_000_000) { next[key] = 'no picture'; continue; }
    const name = `${createHash('sha256').update(bytes).digest('hex').slice(0, 32)}.${end}`;
    found.push([name, bytes]); next[key] = `/pictures/${name}`;
  }
  return [next, folder => { if (found.length) mkdirSync(folder, {recursive: true}); for (const [name, bytes] of found) writeFileSync(join(folder, name), bytes); }];
}
// The bytes and the type of one kept picture, or nothing.
export function kept(folder, path) {
  const m = NAME.exec(path);
  if (!m) return null;
  try { return [readFileSync(join(folder, m[1])), KINDS[m[2]]]; } catch { return null; }
}
