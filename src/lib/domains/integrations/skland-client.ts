/**
 * Client-side facade for the stateless `/api/skland/*` Worker proxy.
 * All upstream calls (Shumei `dId`, Skland V2 signatures, QR/OAuth auth,
 * binding lookup, card detail, and calculator inventory) run on the server proxy
 * with zero credential logging or persistence.
 */

import { isPlainObject } from "#lib/utils/json";
import type {
  SklandAccountBundlePayload,
  SklandEndfieldRole,
  SklandExchangeResult,
  SklandQrCreateResult,
  SklandQrPollResult,
  SklandRegion,
} from "#lib/server/skland-proxy";

export type {
  SklandEndfieldRole,
  SklandExchangeResult,
  SklandQrCreateResult,
  SklandQrPollResult,
  SklandRegion,
};

export interface SklandCredential {
  region: SklandRegion;
  cred: string;
  token: string;
  userId?: string;
}

export interface SklandAccountBundle extends SklandAccountBundlePayload {
  region: SklandRegion;
  role: SklandEndfieldRole;
}

export const SKLAND_CONSOLE_SNIPPET =
  "copy(localStorage.getItem('SK_OAUTH_CRED_KEY')+','+localStorage.getItem('SK_TOKEN_CACHE_KEY')),console.log('已复制到剪贴板')";

export const SKLAND_WEB_URL: Record<SklandRegion, string> = {
  cn: "https://www.skland.com/index",
  global: "https://www.skport.com/",
};

export const HG_TOKEN_INFO_URL: Record<SklandRegion, string> = {
  cn: "https://web-api.hypergryph.com/account/info/hg",
  global: "https://web-api.skport.com/account/info/hg",
};

export const HG_LOGIN_URL: Record<SklandRegion, string> = {
  cn: "https://ak.hypergryph.com/user/home",
  global: "https://account.gryphline.com/",
};

export const SKLAND_APP_OPEN_URL =
  "https://bbs.hycdn.cn/u-link/download.html?schema=skland%3A%2F%2FgameCenter";

const REQUEST_TIMEOUT_MS = 22_000;
const INVALID_CRED_RE = /^(?:null|undefined)$/i;

type ProxyAction = "qr-create" | "qr-poll" | "hg-token" | "verify-cred" | "roles" | "bundle";

export class SklandClientError extends Error {
  constructor(
    message: string,
    public readonly code: number | string = "CLIENT_ERROR",
  ) {
    super(message);
    this.name = "SklandClientError";
  }
}

export function isCredentialExpiredCode(code: number | string): boolean {
  return code === 10000 || code === 10002 || code === "AUTH_EXPIRED";
}

/**
 * Parses pasted `cred,token`, bare `cred`, or JSON containing `{ cred, token? }`.
 */
export function parseSklandCredentialInput(raw: string): {
  cred: string;
  token: string | null;
} {
  let text = raw.trim();
  if (!text || text.length > 8192) {
    throw new SklandClientError("请输入有效的森空岛 cred 或 cred,token");
  }
  if (text.startsWith("{")) {
    try {
      const parsed: unknown = JSON.parse(text);
      if (isPlainObject(parsed)) {
        const inner = isPlainObject(parsed.data) ? parsed.data : parsed;
        const cred = typeof inner.cred === "string" ? inner.cred.trim() : "";
        const token = typeof inner.token === "string" ? inner.token.trim() : "";
        if (cred && !INVALID_CRED_RE.test(cred)) {
          return {
            cred,
            token: token && !INVALID_CRED_RE.test(token) ? token : null,
          };
        }
      }
    } catch {
      throw new SklandClientError("粘贴的 JSON 格式无效");
    }
  }
  if (
    (text.startsWith('"') && text.endsWith('"')) ||
    (text.startsWith("'") && text.endsWith("'"))
  ) {
    text = text.slice(1, -1).trim();
  }
  if (!text || /[\r\n\t\x00-\x1f]/.test(text)) {
    throw new SklandClientError("凭证包含非法空白或控制字符，请重新复制");
  }
  const commaIdx = text.indexOf(",");
  if (commaIdx >= 0) {
    const cred = text.slice(0, commaIdx).trim();
    const token = text.slice(commaIdx + 1).trim();
    if (!cred || INVALID_CRED_RE.test(cred)) {
      throw new SklandClientError("未检测到有效 cred（请确认已在森空岛网页版登录）");
    }
    return {
      cred,
      token: token && !INVALID_CRED_RE.test(token) ? token : null,
    };
  }
  if (INVALID_CRED_RE.test(text)) {
    throw new SklandClientError("未检测到有效 cred（请确认已在森空岛网页版登录）");
  }
  return { cred: text, token: null };
}

async function callProxy<T>(
  action: ProxyAction,
  payload: Record<string, unknown> = {},
  fetchImpl: typeof fetch = fetch,
): Promise<T> {
  let res: Response;
  try {
    res = await fetchImpl(`/api/skland/${action}`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(payload),
      signal: AbortSignal.timeout(REQUEST_TIMEOUT_MS),
    });
  } catch {
    throw new SklandClientError("无法连接森空岛同步代理，请检查网络连接", "NETWORK_ERROR");
  }

  let body: unknown;
  try {
    body = await res.json();
  } catch {
    throw new SklandClientError(`森空岛同步代理返回异常（HTTP ${res.status}）`, res.status);
  }
  if (!isPlainObject(body) || body.ok !== true) {
    const msg =
      isPlainObject(body) && typeof body.message === "string"
        ? body.message
        : "森空岛同步请求失败";
    const code =
      isPlainObject(body) && (typeof body.code === "string" || typeof body.code === "number")
        ? body.code
        : res.status;
    throw new SklandClientError(msg, code);
  }
  return body.data as T;
}

export function requestSklandQrSession(
  fetchImpl: typeof fetch = fetch,
): Promise<SklandQrCreateResult> {
  return callProxy<SklandQrCreateResult>("qr-create", {}, fetchImpl);
}

export function pollSklandQrStatus(
  scanId: string,
  fetchImpl: typeof fetch = fetch,
): Promise<SklandQrPollResult> {
  return callProxy<SklandQrPollResult>("qr-poll", { scanId }, fetchImpl);
}

export function exchangeAccountTokenForCred(
  token: string,
  region: SklandRegion = "cn",
  fetchImpl: typeof fetch = fetch,
): Promise<SklandExchangeResult> {
  return callProxy<SklandExchangeResult>("hg-token", { token, region }, fetchImpl);
}

/**
 * Resolves a pasted `cred` or `cred,token` string into a verified `{ cred, token, region }`.
 */
export async function verifySklandCredential(
  rawInput: string,
  region: SklandRegion = "cn",
  fetchImpl: typeof fetch = fetch,
): Promise<SklandCredential> {
  const parsed = parseSklandCredentialInput(rawInput);
  if (parsed.token) {
    return { region, cred: parsed.cred, token: parsed.token };
  }
  return callProxy<SklandCredential>(
    "verify-cred",
    { cred: parsed.cred, region },
    fetchImpl,
  );
}

export function fetchEndfieldRoles(
  credential: SklandCredential,
  fetchImpl: typeof fetch = fetch,
): Promise<{ roles: SklandEndfieldRole[] }> {
  return callProxy<{ roles: SklandEndfieldRole[] }>(
    "roles",
    {
      cred: credential.cred,
      token: credential.token,
      region: credential.region,
    },
    fetchImpl,
  );
}

export async function fetchEndfieldAccountBundle(
  credential: SklandCredential,
  role: SklandEndfieldRole,
  fetchImpl: typeof fetch = fetch,
): Promise<SklandAccountBundle> {
  const payload = await callProxy<SklandAccountBundlePayload>(
    "bundle",
    {
      cred: credential.cred,
      token: credential.token,
      region: credential.region,
      roleId: role.roleId,
      serverId: role.serverId,
    },
    fetchImpl,
  );
  return {
    region: credential.region,
    role,
    ...payload,
  };
}
