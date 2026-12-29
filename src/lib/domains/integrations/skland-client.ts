/**
 * Client-side Skland / Skport Endfield API client.
 * - Auth flows needing non-CORS Hypergryph/Gryphline hosts (QR scan & HG Token) go through
 *   our stateless `/api/skland/*` Worker proxy.
 * - All game data reads (`auth/refresh`, `player/binding`, `endfield/card/detail`,
 *   `endfield/calculate/*`) call `zonai.skland.com` / `zonai.skport.com` directly from the
 *   browser (both emit `Access-Control-Allow-Origin: *`), so credentials never need to leave
 *   the browser for cred-based sync.
 */

import { isPlainObject } from "#lib/utils/json";
import { buildSklandSignedHeaders } from "./skland-crypto";
import type {
  SklandExchangeResult,
  SklandQrCreateResult,
  SklandQrPollResult,
  SklandRegion,
} from "#lib/server/skland-proxy";

export type {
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

export interface SklandEndfieldRole {
  uid: string;
  roleId: string;
  serverId: string;
  nickname: string;
  serverName: string;
  level?: number;
  isDefault: boolean;
}

export interface SklandAccountBundle {
  region: SklandRegion;
  role: SklandEndfieldRole;
  cardDetail: Record<string, unknown>;
  materialList: Record<string, unknown> | null;
  userGameData: Record<string, unknown> | null;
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

const ZONAI_BASE: Record<SklandRegion, string> = {
  cn: "https://zonai.skland.com",
  global: "https://zonai.skport.com",
};

const REQUEST_TIMEOUT_MS = 18_000;
const INVALID_CRED_RE = /^(?:null|undefined)$/i;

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
  action: "qr-create" | "qr-poll" | "hg-token",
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
    throw new SklandClientError("无法连接认证代理，请检查网络连接", "NETWORK_ERROR");
  }

  let body: unknown;
  try {
    body = await res.json();
  } catch {
    throw new SklandClientError("认证代理返回了非预期响应", res.status);
  }
  if (!isPlainObject(body) || body.ok !== true) {
    const msg =
      isPlainObject(body) && typeof body.message === "string"
        ? body.message
        : "认证代理请求失败";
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

async function zonaiGet<T = Record<string, unknown>>(
  cred: string,
  token: string,
  region: SklandRegion,
  path: string,
  opts?: {
    query?: string;
    extraHeaders?: Record<string, string>;
    fetchImpl?: typeof fetch;
  },
): Promise<T> {
  const fetchImpl = opts?.fetchImpl ?? fetch;
  const query = opts?.query ?? "";
  const signed = await buildSklandSignedHeaders({
    cred,
    token,
    path,
    query,
  });
  const url = `${ZONAI_BASE[region]}${path}${query ? `?${query}` : ""}`;
  let res: Response;
  try {
    res = await fetchImpl(url, {
      method: "GET",
      headers: {
        ...signed,
        ...(opts?.extraHeaders ?? {}),
      },
      signal: AbortSignal.timeout(REQUEST_TIMEOUT_MS),
    });
  } catch {
    throw new SklandClientError("连接森空岛接口失败，请稍后重试", "NETWORK_ERROR");
  }

  let body: unknown;
  try {
    body = await res.json();
  } catch {
    throw new SklandClientError(`森空岛接口返回异常（HTTP ${res.status}）`, res.status);
  }

  if (!isPlainObject(body)) {
    throw new SklandClientError("森空岛返回格式异常", res.status);
  }
  const code = typeof body.code === "number" ? body.code : res.status;
  if (!res.ok || code !== 0) {
    const msg =
      typeof body.message === "string" && body.message
        ? body.message
        : isCredentialExpiredCode(code)
          ? "森空岛凭证已失效，请重新获取"
          : `森空岛请求失败（错误码 ${code}）`;
    throw new SklandClientError(msg, code);
  }
  return (body.data ?? {}) as T;
}

export async function refreshSklandToken(
  cred: string,
  region: SklandRegion = "cn",
  fetchImpl: typeof fetch = fetch,
): Promise<string> {
  const url = `${ZONAI_BASE[region]}/api/v1/auth/refresh`;
  let res: Response;
  try {
    res = await fetchImpl(url, {
      method: "GET",
      headers: { cred },
      signal: AbortSignal.timeout(REQUEST_TIMEOUT_MS),
    });
  } catch {
    throw new SklandClientError("连接森空岛接口失败，请检查网络", "NETWORK_ERROR");
  }
  let body: unknown;
  try {
    body = await res.json();
  } catch {
    throw new SklandClientError("验证 cred 失败", res.status);
  }
  if (!isPlainObject(body) || body.code !== 0 || !isPlainObject(body.data) || typeof body.data.token !== "string") {
    const msg =
      isPlainObject(body) && typeof body.message === "string" && body.message
        ? body.message
        : "cred 无效或已过期，请重新从森空岛网页版复制";
    const code = isPlainObject(body) && typeof body.code === "number" ? body.code : res.status;
    throw new SklandClientError(msg, code);
  }
  return body.data.token.trim();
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
  const token = parsed.token ?? (await refreshSklandToken(parsed.cred, region, fetchImpl));
  return { region, cred: parsed.cred, token };
}

export async function fetchEndfieldRoles(
  credential: SklandCredential,
  fetchImpl: typeof fetch = fetch,
): Promise<{ userId: string; roles: SklandEndfieldRole[] }> {
  const data = await zonaiGet<Record<string, unknown>>(
    credential.cred,
    credential.token,
    credential.region,
    "/api/v1/game/player/binding",
    { fetchImpl },
  );

  const list = Array.isArray(data.list) ? data.list : [];
  const roles: SklandEndfieldRole[] = [];
  const seen = new Set<string>();
  let fallbackUid = "";

  for (const group of list) {
    if (!isPlainObject(group) || group.appCode !== "endfield") continue;
    const bindingList = Array.isArray(group.bindingList) ? group.bindingList : [];
    for (const item of bindingList) {
      if (!isPlainObject(item) || item.isDelete === true) continue;
      const uid = typeof item.uid === "string" ? item.uid.trim() : "";
      if (uid && !fallbackUid) fallbackUid = uid;
      const rawRoles = Array.isArray(item.roles)
        ? item.roles
        : isPlainObject(item.defaultRole)
          ? [item.defaultRole]
          : [];
      for (const roleVal of rawRoles) {
        if (!isPlainObject(roleVal) || roleVal.isBanned === true) continue;
        const roleId = String(roleVal.roleId ?? "").trim();
        const serverId = String(roleVal.serverId ?? "").trim();
        if (!roleId || !serverId) continue;
        const key = `${serverId}:${roleId}`;
        if (seen.has(key)) continue;
        seen.add(key);
        roles.push({
          uid,
          roleId,
          serverId,
          nickname:
            (typeof roleVal.nickname === "string" && roleVal.nickname.trim()) ||
            (typeof item.nickName === "string" && item.nickName.trim()) ||
            roleId,
          serverName:
            (typeof roleVal.serverName === "string" && roleVal.serverName.trim()) ||
            serverId,
          level: typeof roleVal.level === "number" ? roleVal.level : undefined,
          isDefault: roleVal.isDefault === true,
        });
      }
    }
  }

  let userId = credential.userId ?? "";
  if (!userId) {
    try {
      const teenager = await zonaiGet<Record<string, unknown>>(
        credential.cred,
        credential.token,
        credential.region,
        "/api/v1/user/teenager",
        { fetchImpl },
      );
      if (isPlainObject(teenager.teenager) && teenager.teenager.userId != null) {
        userId = String(teenager.teenager.userId).trim();
      }
    } catch {
      // Optional userId fallback
    }
  }
  if (!userId) userId = fallbackUid;

  return { userId, roles };
}

export async function fetchEndfieldAccountBundle(
  credential: SklandCredential,
  role: SklandEndfieldRole,
  userId?: string,
  fetchImpl: typeof fetch = fetch,
): Promise<SklandAccountBundle> {
  const gameRoleHeader = { "sk-game-role": `3_${role.roleId}_${role.serverId}` };
  const params = new URLSearchParams({
    roleId: role.roleId,
    serverId: role.serverId,
  });
  const effectiveUserId = (userId || credential.userId || role.uid || "").trim();
  if (effectiveUserId) {
    params.set("userId", effectiveUserId);
  }
  const query = params.toString();

  const readCardDetail = async (): Promise<Record<string, unknown>> => {
    try {
      return await zonaiGet<Record<string, unknown>>(
        credential.cred,
        credential.token,
        credential.region,
        "/api/v1/game/endfield/card/detail",
        { query, extraHeaders: gameRoleHeader, fetchImpl },
      );
    } catch (err) {
      if (err instanceof SklandClientError && isCredentialExpiredCode(err.code)) {
        throw err;
      }
      return zonaiGet<Record<string, unknown>>(
        credential.cred,
        credential.token,
        credential.region,
        "/web/v1/game/endfield/card/detail",
        { query, extraHeaders: gameRoleHeader, fetchImpl },
      );
    }
  };

  const [cardRes, matRes, calcRes] = await Promise.allSettled([
    readCardDetail(),
    zonaiGet<Record<string, unknown>>(
      credential.cred,
      credential.token,
      credential.region,
      "/web/v1/game/endfield/calculate/material-list",
      { extraHeaders: gameRoleHeader, fetchImpl },
    ),
    zonaiGet<Record<string, unknown>>(
      credential.cred,
      credential.token,
      credential.region,
      "/web/v1/game/endfield/calculate/user-game-data",
      { extraHeaders: gameRoleHeader, fetchImpl },
    ),
  ]);

  if (cardRes.status === "rejected") {
    throw cardRes.reason;
  }

  return {
    region: credential.region,
    role,
    cardDetail: cardRes.value,
    materialList: matRes.status === "fulfilled" ? matRes.value : null,
    userGameData: calcRes.status === "fulfilled" ? calcRes.value : null,
  };
}
