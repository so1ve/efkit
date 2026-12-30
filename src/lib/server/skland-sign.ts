/**
 * Pure Web-Crypto + zero-dependency MD5 signing primitives for Skland / Skport V2 APIs.
 * Runs identically in Node and Cloudflare Workers without Node-only crypto APIs.
 */

import { md5Hex } from "#lib/utils/md5";

export { md5Hex };

const SKLAND_PLATFORM = "3";
const SKLAND_VERSION = "1.0.0";
const TIMESTAMP_OFFSET_MS = 2_000;

export interface SklandSignatureFields {
  platform: string;
  timestamp: string;
  dId: string;
  vName: string;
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
