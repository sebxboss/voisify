// The messages between the iPhone and the PC, a third time: written apart from src/phone.rs and ios/Core/Wire.swift, so that a mistake in one of them shows.
import { createHash, createCipheriv, createDecipheriv } from 'node:crypto';
const nonce = n => { const b = Buffer.alloc(12); b.writeBigUInt64BE(BigInt(n), 4); return b; };
export const mix = (to, secret, phone, pc) => createHash('sha256').update(to).update(secret).update(phone).update(pc).digest();
export const seal = (k, n, text) => { const c = createCipheriv('chacha20-poly1305', k, nonce(n), { authTagLength: 16 }), b = Buffer.concat([c.update(text), c.final(), c.getAuthTag()]), l = Buffer.alloc(4); l.writeUInt32BE(b.length); return Buffer.concat([l, b]); };
/** Hands every whole message in `buf` to `f` and returns the rest. */
export function messages(k, buf, n, f) {
  while (buf.length >= 4 && buf.length >= 4 + buf.readUInt32BE()) { const l = buf.readUInt32BE(), c = buf.subarray(4, 4 + l); buf = buf.subarray(4 + l); const x = createDecipheriv('chacha20-poly1305', k, nonce(n()), { authTagLength: 16 }); x.setAuthTag(c.subarray(l - 16)); f(JSON.parse(Buffer.concat([x.update(c.subarray(0, l - 16)), x.final()]))); }
  return buf;
}
