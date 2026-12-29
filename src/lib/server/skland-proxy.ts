/**
 * Stateless server-side Skland / Skport auth proxy logic (Cloudflare Worker / SvelteKit).
 * Only talks to allowlisted official Hypergryph / Gryphline / Skland / Skport auth hosts
 * because `as.hypergryph.com` and `as.gryphline.com` do not emit browser CORS headers.
 * Never persists or logs credentials.
 */

import { isPlainObject } from "#lib/utils/json";

export type SklandRegion = "cn" | "global";

interface RegionEndpoints {
  readonly asBase: string;
  readonly zonaiBase: string;
  readonly appCode: string;
  readonly origin: string;
}

const REGION_ENDPOINTS: Record<SklandRegion, RegionEndpoints> = {
  cn: {
    asBase: "https://as.hypergryph.com",
    zonaiBase: "https://zonai.skland.com",
    appCode: "4ca99fa6b56cc2ba",
    origin: "https://www.skland.com",
  },
  global: {
    asBase: "https://as.gryphline.com",
    zonaiBase: "https://zonai.skport.com",
    appCode: "6eb76d4e13aa36e6",
    origin: "https://game.skport.com",
  },
};

const UPSTREAM_TIMEOUT_MS = 15_000;
const MAX_UPSTREAM_BYTES = 64 * 1024;
const SCAN_ID_RE = /^[A-Za-z0-9_-]{8,128}$/;

const HG_USER_AGENT =
  "Mozilla/5.0 (Linux; Android 12; SM-A5560 Build/V417IR; wv) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/101.0.4951.61 Safari/537.36; SKLand/1.52.1";
const WEB_USER_AGENT =
  "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

export class SklandProxyError extends Error {
  constructor(
    public readonly status: number,
    message: string,
    public readonly code = "UPSTREAM_ERROR",
  ) {
    super(message);
    this.name = "SklandProxyError";
  }
}

export interface SklandQrCreateResult {
  scanId: string;
  scanUrl: string;
}

export type SklandQrPollResult =
  | { status: "waiting" }
  | { status: "scanned" }
  | { status: "expired" }
  | {
      status: "ready";
      region: "cn";
      cred: string;
      token: string;
      userId: string;
    };

export interface SklandExchangeResult {
  region: SklandRegion;
  cred: string;
  token: string;
  userId: string;
}

/**
 * Extracts raw Hypergryph / Gryphline account token from either a bare token string
 * or the JSON returned by `https://web-api.hypergryph.com/account/info/hg`.
 */
export function extractAccountToken(raw: string): string {
  const trimmed = raw.trim();
  if (!trimmed || trimmed.length > 4096) {
    throw new SklandProxyError(400, "请输入有效的鹰角通行证 Token", "INVALID_TOKEN");
  }
  if (trimmed.startsWith("{")) {
    try {
      const parsed: unknown = JSON.parse(trimmed);
      if (isPlainObject(parsed)) {
        const data = isPlainObject(parsed.data) ? parsed.data : parsed;
        const content =
          typeof data.content === "string"
            ? data.content
            : typeof data.token === "string"
              ? data.token
              : "";
        if (content.trim()) return content.trim();
      }
    } catch {
      throw new SklandProxyError(400, "粘贴的 JSON 格式无效，请完整复制页面内容或直接粘贴 Token", "INVALID_TOKEN");
    }
  }
  const unwrapped =
    (trimmed.startsWith('"') && trimmed.endsWith('"')) ||
    (trimmed.startsWith("'") && trimmed.endsWith("'"))
      ? trimmed.slice(1, -1).trim()
      : trimmed;
  if (!unwrapped || /[\r\n\t\x00-\x1f]/.test(unwrapped)) {
    throw new SklandProxyError(400, "Token 包含非法字符，请重新复制", "INVALID_TOKEN");
  }
  return unwrapped;
}

async function readBoundedJson(
  res: Response,
  fallbackMessage: string,
): Promise<Record<string, unknown>> {
  const contentLen = Number(res.headers.get("content-length") ?? "0");
  if (Number.isFinite(contentLen) && contentLen > MAX_UPSTREAM_BYTES) {
    throw new SklandProxyError(502, fallbackMessage, "UPSTREAM_TOO_LARGE");
  }
  const reader = res.body?.getReader();
  if (!reader) {
    throw new SklandProxyError(502, fallbackMessage, "UPSTREAM_EMPTY");
  }
  const chunks: Uint8Array[] = [];
  let total = 0;
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      total += value.byteLength;
      if (total > MAX_UPSTREAM_BYTES) {
        throw new SklandProxyError(502, fallbackMessage, "UPSTREAM_TOO_LARGE");
      }
      chunks.push(value);
    }
  } finally {
    reader.releaseLock();
  }
  const merged = new Uint8Array(total);
  let offset = 0;
  for (const chunk of chunks) {
    merged.set(chunk, offset);
    offset += chunk.byteLength;
  }
  const text = new TextDecoder().decode(merged);
  try {
    const parsed: unknown = JSON.parse(text);
    if (!isPlainObject(parsed)) {
      throw new SklandProxyError(502, fallbackMessage, "UPSTREAM_BAD_JSON");
    }
    return parsed;
  } catch (err) {
    if (err instanceof SklandProxyError) throw err;
    throw new SklandProxyError(502, fallbackMessage, "UPSTREAM_BAD_JSON");
  }
}

async function fetchJson(
  fetchImpl: typeof fetch,
  url: string,
  init: RequestInit,
  errorMessage: string,
): Promise<Record<string, unknown>> {
  let res: Response;
  try {
    res = await fetchImpl(url, {
      ...init,
      redirect: "error",
      signal: AbortSignal.timeout(UPSTREAM_TIMEOUT_MS),
    });
  } catch {
    throw new SklandProxyError(502, `${errorMessage}（上游请求超时或网络异常）`, "UPSTREAM_NETWORK");
  }
  const body = await readBoundedJson(res, errorMessage);
  if (!res.ok) {
    const msg =
      typeof body.msg === "string"
        ? body.msg
        : typeof body.message === "string"
          ? body.message
          : errorMessage;
    const status = res.status === 429 ? 429 : res.status >= 400 && res.status < 500 ? 400 : 502;
    throw new SklandProxyError(status, msg, status === 429 ? "RATE_LIMITED" : "UPSTREAM_HTTP");
  }
  return body;
}

function hgHeaders(region: SklandRegion): Record<string, string> {
  if (region === "global") {
    return {
      "content-type": "application/json",
      "user-agent": WEB_USER_AGENT,
      "x-language": "zh-tw",
    };
  }
  return {
    "content-type": "application/json",
    "user-agent": HG_USER_AGENT,
    "x-requested-with": "com.hypergryph.skland",
  };
}

async function exchangeAuthCodeForCred(
  fetchImpl: typeof fetch,
  region: SklandRegion,
  code: string,
): Promise<SklandExchangeResult> {
  const ep = REGION_ENDPOINTS[region];
  const res = await fetchJson(
    fetchImpl,
    `${ep.zonaiBase}/web/v1/user/auth/generate_cred_by_code`,
    {
      method: "POST",
      headers: {
        "content-type": "application/json",
        "user-agent": WEB_USER_AGENT,
        origin: ep.origin,
        referer: `${ep.origin}/`,
        platform: "3",
        timestamp: String(Math.floor(Date.now() / 1000)),
        dId: "",
        vName: "1.0.0",
      },
      body: JSON.stringify({ kind: 1, code }),
    },
    "换取森空岛凭证失败",
  );

  if (res.code !== 0 || !isPlainObject(res.data)) {
    const msg = typeof res.message === "string" ? res.message : "换取森空岛凭证失败";
    throw new SklandProxyError(400, msg, "CRED_EXCHANGE_FAILED");
  }
  const cred = typeof res.data.cred === "string" ? res.data.cred.trim() : "";
  const userId = typeof res.data.userId === "string" ? res.data.userId.trim() : "";
  let token = typeof res.data.token === "string" ? res.data.token.trim() : "";
  if (!cred) {
    throw new SklandProxyError(502, "森空岛未返回有效 cred", "CRED_MISSING");
  }

  if (!token) {
    const refreshRes = await fetchJson(
      fetchImpl,
      `${ep.zonaiBase}/api/v1/auth/refresh`,
      {
        method: "GET",
        headers: {
          cred,
          "user-agent": WEB_USER_AGENT,
        },
      },
      "刷新森空岛签名密钥失败",
    );
    if (refreshRes.code === 0 && isPlainObject(refreshRes.data) && typeof refreshRes.data.token === "string") {
      token = refreshRes.data.token.trim();
    }
  }
  if (!token) {
    throw new SklandProxyError(502, "森空岛未返回有效签名密钥", "TOKEN_MISSING");
  }

  return { region, cred, token, userId };
}

async function grantAndExchangeToken(
  fetchImpl: typeof fetch,
  region: SklandRegion,
  accountToken: string,
): Promise<SklandExchangeResult> {
  const ep = REGION_ENDPOINTS[region];
  const grantRes = await fetchJson(
    fetchImpl,
    `${ep.asBase}/user/oauth2/v2/grant`,
    {
      method: "POST",
      headers: hgHeaders(region),
      body: JSON.stringify({
        appCode: ep.appCode,
        token: accountToken,
        type: 0,
      }),
    },
    "鹰角通行证授权失败，请确认 Token 未过期且区域选择正确",
  );
  if (grantRes.status !== 0 || !isPlainObject(grantRes.data) || typeof grantRes.data.code !== "string") {
    const msg =
      typeof grantRes.msg === "string" && grantRes.msg !== "OK"
        ? grantRes.msg
        : "鹰角通行证 Token 无效或已过期";
    throw new SklandProxyError(400, msg, "OAUTH_GRANT_FAILED");
  }
  return exchangeAuthCodeForCred(fetchImpl, region, grantRes.data.code);
}

export async function createSklandQrSession(
  fetchImpl: typeof fetch = fetch,
): Promise<SklandQrCreateResult> {
  const ep = REGION_ENDPOINTS.cn;
  const res = await fetchJson(
    fetchImpl,
    `${ep.asBase}/general/v1/gen_scan/login`,
    {
      method: "POST",
      headers: hgHeaders("cn"),
      body: JSON.stringify({ appCode: ep.appCode }),
    },
    "生成森空岛登录二维码失败",
  );
  if (res.status !== 0 || !isPlainObject(res.data)) {
    throw new SklandProxyError(502, "森空岛未返回有效二维码会话", "QR_CREATE_FAILED");
  }
  const scanId = typeof res.data.scanId === "string" ? res.data.scanId.trim() : "";
  const scanUrl = typeof res.data.scanUrl === "string" ? res.data.scanUrl.trim() : "";
  if (!scanId || !scanUrl) {
    throw new SklandProxyError(502, "森空岛返回的二维码信息不完整", "QR_CREATE_FAILED");
  }
  return { scanId, scanUrl };
}

export async function pollSklandQrSession(
  scanId: string,
  fetchImpl: typeof fetch = fetch,
): Promise<SklandQrPollResult> {
  const cleanId = scanId.trim();
  if (!SCAN_ID_RE.test(cleanId)) {
    throw new SklandProxyError(400, "无效的扫码会话 ID", "INVALID_SCAN_ID");
  }
  const ep = REGION_ENDPOINTS.cn;
  const statusRes = await fetchJson(
    fetchImpl,
    `${ep.asBase}/general/v1/scan_status?scanId=${encodeURIComponent(cleanId)}`,
    {
      method: "GET",
      headers: hgHeaders("cn"),
    },
    "查询扫码状态失败",
  );

  const statusCode = typeof statusRes.status === "number" ? statusRes.status : -1;
  if (statusCode === 100) return { status: "waiting" };
  if (statusCode === 101) return { status: "scanned" };
  if (statusCode !== 0) return { status: "expired" };

  const scanCode =
    isPlainObject(statusRes.data) && typeof statusRes.data.scanCode === "string"
      ? statusRes.data.scanCode.trim()
      : "";
  if (!scanCode) return { status: "waiting" };

  const tokenRes = await fetchJson(
    fetchImpl,
    `${ep.asBase}/user/auth/v1/token_by_scan_code`,
    {
      method: "POST",
      headers: hgHeaders("cn"),
      body: JSON.stringify({ scanCode }),
    },
    "扫码确认换取通行证失败",
  );
  if (tokenRes.status !== 0 || !isPlainObject(tokenRes.data) || typeof tokenRes.data.token !== "string") {
    throw new SklandProxyError(400, "扫码凭证已失效，请刷新二维码重试", "SCAN_TOKEN_FAILED");
  }

  const exchanged = await grantAndExchangeToken(fetchImpl, "cn", tokenRes.data.token);
  return {
    status: "ready",
    region: "cn",
    cred: exchanged.cred,
    token: exchanged.token,
    userId: exchanged.userId,
  };
}

export async function exchangeHgToken(
  rawToken: string,
  region: SklandRegion = "cn",
  fetchImpl: typeof fetch = fetch,
): Promise<SklandExchangeResult> {
  const token = extractAccountToken(rawToken);
  return grantAndExchangeToken(fetchImpl, region, token);
}
