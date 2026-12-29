/**
 * Pure Web-Crypto + zero-dependency MD5 signing primitives for Skland / Skport V2 APIs.
 * Runs identically in browser, Node, and Cloudflare Workers without Node-only crypto APIs.
 */

const SKLAND_PLATFORM = "3";
const SKLAND_VERSION = "1.0.0";
const TIMESTAMP_OFFSET_MS = 2_000;

export interface SklandSignatureFields {
  platform: string;
  timestamp: string;
  dId: string;
  vName: string;
}

const MD5_S = [
  7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
  5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
  4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
  6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
] as const;

const MD5_K = Array.from({ length: 64 }, (_, i) =>
  Math.floor(Math.abs(Math.sin(i + 1)) * 0x100000000) >>> 0,
);

/** Pure RFC 1321 MD5 returning lowercase 32-char hex (used only for upstream Skland V2 sign header). */
export function md5Hex(input: string): string {
  const bytes = new TextEncoder().encode(input);
  const bitLen = bytes.length * 8;
  const paddedLen = (((bytes.length + 8) >>> 6) + 1) << 6;
  const buf = new Uint8Array(paddedLen);
  buf.set(bytes);
  buf[bytes.length] = 0x80;

  const view = new DataView(buf.buffer);
  view.setUint32(paddedLen - 8, bitLen >>> 0, true);
  view.setUint32(paddedLen - 4, Math.floor(bitLen / 0x100000000) >>> 0, true);

  let a0 = 0x67452301;
  let b0 = 0xefcdab89;
  let c0 = 0x98badcfe;
  let d0 = 0x10325476;

  const m = new Uint32Array(16);
  for (let offset = 0; offset < paddedLen; offset += 64) {
    for (let i = 0; i < 16; i++) {
      m[i] = view.getUint32(offset + i * 4, true);
    }
    let a = a0;
    let b = b0;
    let c = c0;
    let d = d0;

    for (let i = 0; i < 64; i++) {
      let f: number;
      let g: number;
      if (i < 16) {
        f = (b & c) | (~b & d);
        g = i;
      } else if (i < 32) {
        f = (d & b) | (~d & c);
        g = (5 * i + 1) & 15;
      } else if (i < 48) {
        f = b ^ c ^ d;
        g = (3 * i + 5) & 15;
      } else {
        f = c ^ (b | ~d);
        g = (7 * i) & 15;
      }
      const sum = (a + f + MD5_K[i]! + m[g]!) >>> 0;
      const shift = MD5_S[i]!;
      const rot = ((sum << shift) | (sum >>> (32 - shift))) >>> 0;
      a = d;
      d = c;
      c = b;
      b = (b + rot) >>> 0;
    }

    a0 = (a0 + a) >>> 0;
    b0 = (b0 + b) >>> 0;
    c0 = (c0 + c) >>> 0;
    d0 = (d0 + d) >>> 0;
  }

  const out = new Uint8Array(16);
  const outView = new DataView(out.buffer);
  outView.setUint32(0, a0, true);
  outView.setUint32(4, b0, true);
  outView.setUint32(8, c0, true);
  outView.setUint32(12, d0, true);
  return Array.from(out, (b) => b.toString(16).padStart(2, "0")).join("");
}

export async function hmacSha256Hex(key: string, message: string): Promise<string> {
  const enc = new TextEncoder();
  const cryptoKey = await crypto.subtle.importKey(
    "raw",
    enc.encode(key),
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"],
  );
  const sig = await crypto.subtle.sign("HMAC", cryptoKey, enc.encode(message));
  return Array.from(new Uint8Array(sig), (b) => b.toString(16).padStart(2, "0")).join("");
}

export async function buildSklandSignedHeaders(opts: {
  cred: string;
  token: string;
  path: string;
  query?: string;
  body?: string;
  dId?: string;
  now?: number;
}): Promise<Record<string, string>> {
  const timestamp = String(Math.floor(((opts.now ?? Date.now()) - TIMESTAMP_OFFSET_MS) / 1000));
  const fields: SklandSignatureFields = {
    platform: SKLAND_PLATFORM,
    timestamp,
    dId: opts.dId ?? "",
    vName: SKLAND_VERSION,
  };
  const payload = `${opts.path}${opts.query ?? ""}${opts.body ?? ""}${timestamp}${JSON.stringify(fields)}`;
  const hmacHex = await hmacSha256Hex(opts.token, payload);
  const sign = md5Hex(hmacHex);
  return {
    cred: opts.cred,
    sign,
    ...fields,
  };
}
