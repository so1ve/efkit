/**
 * Stateless server-side Skland / Skport proxy powered by `skland-kit`
 * (Cloudflare Worker / SvelteKit).
 * - Uses `skland-kit` for Shumei device ID (`dId`) generation, request signing,
 *   CN QR login, OAuth code exchange, binding queries, and Endfield card detail.
 * - Extends with stateless Global Skport OAuth grant and Endfield calculator
 *   reads (`material-list` + `user-game-data`).
 * - Never persists or logs user credentials.
 */

import {
  createClient,
  STORAGE_CREDENTIAL_KEY,
  STORAGE_DID_KEY,
  STORAGE_OAUTH_TOKEN_KEY,
  type Client,
} from "skland-kit";
import { isPlainObject } from "#lib/utils/json";
import { buildSklandSignedHeaders } from "./skland-sign";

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

const UPSTREAM_TIMEOUT_MS = 18_000;
const MAX_AUTH_UPSTREAM_BYTES = 64 * 1024;
const MAX_GAME_UPSTREAM_BYTES = 2 * 1024 * 1024;
const SCAN_ID_RE = /^[A-Za-z0-9_-]{8,128}$/;
const ROLE_ID_RE = /^[A-Za-z0-9_-]{1,64}$/;
const CONTROL_CHAR_RE = /[\r\n\t\x00-\x1f]/;

const HG_USER_AGENT =
  "Mozilla/5.0 (Linux; Android 12; SM-A5560 Build/V417IR; wv) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/101.0.4951.61 Safari/537.36; SKLand/1.52.1";
const WEB_USER_AGENT =
  "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

const ENDFIELD_MATERIAL_LIST_PATH = "/web/v1/game/endfield/calculate/material-list";
const ENDFIELD_USER_GAME_DATA_PATH = "/web/v1/game/endfield/calculate/user-game-data";

export class SklandProxyError extends Error {
  constructor(
    public readonly status: number,
    message: string,
    public readonly code: string | number = "UPSTREAM_ERROR",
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

export interface SklandEndfieldRole {
  uid: string;
  roleId: string;
  serverId: string;
  nickname: string;
  serverName: string;
  channelName?: string;
  level?: number;
  isDefault: boolean;
}

export interface SklandAccountBundlePayload {
  cardDetail: Record<string, unknown>;
  materialList: Record<string, unknown> | null;
  userGameData: Record<string, unknown> | null;
}

/**
 * In-memory isolate cache for Shumei `dId` with single-flight coalescing so
 * repeated requests reuse the computed device ID instead of hitting Shumei every call.
 */
class DeviceIdCache {
  private value: string | null = null;
  private pending: Promise<string | null> | null = null;

  get current(): string | null {
    return this.value;
  }

  invalidate(staleValue?: string | null): void {
    if (!staleValue || this.value === staleValue) {
      this.value = null;
    }
  }

  async run<T>(client: Client, action: () => Promise<T>): Promise<T> {
    if (this.value) {
      await client.storage.setItem(STORAGE_DID_KEY, this.value);
      return action();
    }

    if (this.pending) {
      const deviceId = await this.pending;
      if (deviceId) {
        await client.storage.setItem(STORAGE_DID_KEY, deviceId);
      }
      return action();
    }

    const operation = (async () => {
      const result = await action();
      const generated = await client.storage.getItem(STORAGE_DID_KEY);
      if (generated) this.value = generated;
      return { generated, result };
    })();
    const pending = operation.then(({ generated }) => generated);
    this.pending = pending;
    void pending.catch(() => undefined);

    try {
      return (await operation).result;
    } finally {
      if (this.pending === pending) this.pending = null;
    }
  }
}

const deviceIdCache = new DeviceIdCache();

/** Exposed strictly for unit test isolation when stubbing global fetch. */
export function resetSklandDeviceIdCache(): void {
  deviceIdCache.invalidate();
}

function createRegionClient(region: SklandRegion): Client {
  return createClient({
    baseURL: REGION_ENDPOINTS[region].zonaiBase,
    timeout: UPSTREAM_TIMEOUT_MS,
  });
}

function sanitizeCredentialField(raw: unknown, label: string): string {
  const value = typeof raw === "string" ? raw.trim() : "";
  if (!value || value.length > 2048 || CONTROL_CHAR_RE.test(value)) {
    throw new SklandProxyError(400, `${label}无效，请重新获取`, "INVALID_CREDENTIAL");
  }
  return value;
}

function sanitizeIdField(raw: unknown, label: string): string {
  const value = typeof raw === "string" ? raw.trim() : "";
  if (!ROLE_ID_RE.test(value)) {
    throw new SklandProxyError(400, `${label}格式无效`, "INVALID_ROLE");
  }
  return value;
}

function toSklandProxyError(err: unknown, fallbackMessage: string): SklandProxyError {
  if (err instanceof SklandProxyError) return err;
  const cause = err instanceof Error ? err.cause : undefined;
  if (isPlainObject(cause)) {
    const code = typeof cause.code === "number" ? cause.code : undefined;
    const statusNum = typeof cause.status === "number" ? cause.status : undefined;
    const msg =
      (typeof cause.message === "string" && cause.message.trim()) ||
      (typeof cause.msg === "string" && cause.msg !== "OK" && cause.msg.trim()) ||
      "";
    if (code === 10000 || code === 10002) {
      return new SklandProxyError(
        401,
        msg || "森空岛凭证已失效，请重新登录或更新凭证",
        "AUTH_EXPIRED",
      );
    }
    if (code !== undefined) {
      return new SklandProxyError(400, msg || `${fallbackMessage}（错误码 ${code}）`, code);
    }
    if (statusNum !== undefined && statusNum !== 0) {
      return new SklandProxyError(400, msg || fallbackMessage, statusNum);
    }
  }
  if (err instanceof Error && err.message) {
    const cleaned = err.message.replace(/^【skland-kit】/, "").trim();
    if (cleaned) return new SklandProxyError(502, cleaned, "UPSTREAM_ERROR");
  }
  return new SklandProxyError(502, fallbackMessage, "UPSTREAM_ERROR");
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
      throw new SklandProxyError(
        400,
        "粘贴的 JSON 格式无效，请完整复制页面内容或直接粘贴 Token",
        "INVALID_TOKEN",
      );
    }
  }
  const unwrapped =
    (trimmed.startsWith('"') && trimmed.endsWith('"')) ||
    (trimmed.startsWith("'") && trimmed.endsWith("'"))
      ? trimmed.slice(1, -1).trim()
      : trimmed;
  if (!unwrapped || CONTROL_CHAR_RE.test(unwrapped)) {
    throw new SklandProxyError(400, "Token 包含非法字符，请重新复制", "INVALID_TOKEN");
  }
  return unwrapped;
}

async function readBoundedJson(
  res: Response,
  fallbackMessage: string,
  maxBytes = MAX_AUTH_UPSTREAM_BYTES,
): Promise<Record<string, unknown>> {
  const contentLen = Number(res.headers.get("content-length") ?? "0");
  if (Number.isFinite(contentLen) && contentLen > maxBytes) {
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
      if (total > maxBytes) {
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
  url: string,
  init: RequestInit,
  errorMessage: string,
  maxBytes = MAX_AUTH_UPSTREAM_BYTES,
): Promise<Record<string, unknown>> {
  let res: Response;
  try {
    res = await fetch(url, {
      ...init,
      redirect: "error",
      signal: AbortSignal.timeout(UPSTREAM_TIMEOUT_MS),
    });
  } catch {
    throw new SklandProxyError(
      502,
      `${errorMessage}（上游请求超时或网络异常）`,
      "UPSTREAM_NETWORK",
    );
  }
  const body = await readBoundedJson(res, errorMessage, maxBytes);
  if (!res.ok) {
    const code = typeof body.code === "number" ? body.code : undefined;
    const msg =
      typeof body.msg === "string"
        ? body.msg
        : typeof body.message === "string"
          ? body.message
          : errorMessage;
    if (code === 10000 || code === 10002) {
      throw new SklandProxyError(401, msg || "森空岛凭证已失效，请重新登录", "AUTH_EXPIRED");
    }
    const status = res.status === 429 ? 429 : res.status >= 400 && res.status < 500 ? 400 : 502;
    throw new SklandProxyError(
      status,
      msg,
      status === 429 ? "RATE_LIMITED" : (code ?? "UPSTREAM_HTTP"),
    );
  }
  return body;
}

function hgHeaders(region: SklandRegion, dId = ""): Record<string, string> {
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
    ...(dId ? { dId } : {}),
  };
}

async function refreshTokenByCred(
  region: SklandRegion,
  cred: string,
  dId = "",
): Promise<string> {
  const ep = REGION_ENDPOINTS[region];
  const res = await fetchJson(
    `${ep.zonaiBase}/api/v1/auth/refresh`,
    {
      method: "GET",
      headers: {
        cred,
        "user-agent": HG_USER_AGENT,
        ...(region === "cn" ? { "x-requested-with": "com.hypergryph.skland" } : {}),
        ...(dId ? { dId } : {}),
      },
    },
    "刷新森空岛签名密钥失败",
  );
  if (res.code !== 0 || !isPlainObject(res.data) || typeof res.data.token !== "string") {
    const code = typeof res.code === "number" ? res.code : "TOKEN_MISSING";
    const msg =
      typeof res.message === "string" && res.message
        ? res.message
        : "cred 无效或已过期，请重新从森空岛网页版复制";
    throw new SklandProxyError(
      code === 10000 || code === 10002 ? 401 : 400,
      msg,
      code === 10000 || code === 10002 ? "AUTH_EXPIRED" : code,
    );
  }
  return res.data.token.trim();
}

async function exchangeGlobalToken(accountToken: string): Promise<SklandExchangeResult> {
  const ep = REGION_ENDPOINTS.global;
  const grantRes = await fetchJson(
    `${ep.asBase}/user/oauth2/v2/grant`,
    {
      method: "POST",
      headers: hgHeaders("global"),
      body: JSON.stringify({
        appCode: ep.appCode,
        token: accountToken,
        type: 0,
      }),
    },
    "Gryphline 通行证授权失败，请确认 Token 未过期且区域选择正确",
  );
  if (
    grantRes.status !== 0 ||
    !isPlainObject(grantRes.data) ||
    typeof grantRes.data.code !== "string"
  ) {
    const msg =
      typeof grantRes.msg === "string" && grantRes.msg !== "OK"
        ? grantRes.msg
        : "Gryphline 通行证 Token 无效或已过期";
    throw new SklandProxyError(400, msg, "OAUTH_GRANT_FAILED");
  }

  const res = await fetchJson(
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
        dId: deviceIdCache.current ?? "",
        vName: "1.0.0",
      },
      body: JSON.stringify({ kind: 1, code: grantRes.data.code }),
    },
    "换取 Skport 凭证失败",
  );

  if (res.code !== 0 || !isPlainObject(res.data)) {
    const msg = typeof res.message === "string" ? res.message : "换取 Skport 凭证失败";
    throw new SklandProxyError(400, msg, "CRED_EXCHANGE_FAILED");
  }
  const cred = typeof res.data.cred === "string" ? res.data.cred.trim() : "";
  const userId = typeof res.data.userId === "string" ? res.data.userId.trim() : "";
  let token = typeof res.data.token === "string" ? res.data.token.trim() : "";
  if (!cred) {
    throw new SklandProxyError(502, "Skport 未返回有效 cred", "CRED_MISSING");
  }
  if (!token) {
    token = await refreshTokenByCred("global", cred, deviceIdCache.current ?? "");
  }
  return { region: "global", cred, token, userId };
}

export async function createSklandQrSession(): Promise<SklandQrCreateResult> {
  const client = createRegionClient("cn");
  try {
    const res = await deviceIdCache.run(client, () =>
      client.collections.hypergryph.generateScanLoginUrl(),
    );
    const scanId = typeof res.scanId === "string" ? res.scanId.trim() : "";
    const scanUrl = typeof res.scanUrl === "string" ? res.scanUrl.trim() : "";
    if (!scanId || !scanUrl) {
      throw new SklandProxyError(502, "森空岛返回的二维码信息不完整", "QR_CREATE_FAILED");
    }
    return { scanId, scanUrl };
  } catch (err) {
    throw toSklandProxyError(err, "生成森空岛登录二维码失败");
  }
}

export async function pollSklandQrSession(scanId: string): Promise<SklandQrPollResult> {
  const cleanId = scanId.trim();
  if (!SCAN_ID_RE.test(cleanId)) {
    throw new SklandProxyError(400, "无效的扫码会话 ID", "INVALID_SCAN_ID");
  }
  const ep = REGION_ENDPOINTS.cn;
  const statusRes = await fetchJson(
    `${ep.asBase}/general/v1/scan_status?scanId=${encodeURIComponent(cleanId)}`,
    {
      method: "GET",
      headers: hgHeaders("cn", deviceIdCache.current ?? ""),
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

  const client = createRegionClient("cn");
  try {
    const exchanged = await deviceIdCache.run(client, async () => {
      const accountToken = await client.collections.hypergryph.getOAuthTokenByScanCode(scanCode);
      const { code } = await client.collections.hypergryph.grantAuthorizeCode(accountToken);
      return client.signIn(code);
    });
    const cred = typeof exchanged.cred === "string" ? exchanged.cred.trim() : "";
    const userId = typeof exchanged.userId === "string" ? exchanged.userId.trim() : "";
    let token = typeof exchanged.token === "string" ? exchanged.token.trim() : "";
    if (!cred) {
      throw new SklandProxyError(502, "森空岛未返回有效 cred", "CRED_MISSING");
    }
    if (!token) {
      token = await refreshTokenByCred("cn", cred, deviceIdCache.current ?? "");
    }
    return {
      status: "ready",
      region: "cn",
      cred,
      token,
      userId,
    };
  } catch (err) {
    throw toSklandProxyError(err, "扫码确认换取森空岛凭证失败");
  }
}

export async function exchangeHgToken(
  rawToken: string,
  region: SklandRegion = "cn",
): Promise<SklandExchangeResult> {
  const accountToken = extractAccountToken(rawToken);
  if (region === "global") {
    return exchangeGlobalToken(accountToken);
  }
  const client = createRegionClient("cn");
  try {
    const exchanged = await deviceIdCache.run(client, async () => {
      const { code } = await client.collections.hypergryph.grantAuthorizeCode(accountToken);
      return client.signIn(code);
    });
    const cred = typeof exchanged.cred === "string" ? exchanged.cred.trim() : "";
    const userId = typeof exchanged.userId === "string" ? exchanged.userId.trim() : "";
    let token = typeof exchanged.token === "string" ? exchanged.token.trim() : "";
    if (!cred) {
      throw new SklandProxyError(502, "森空岛未返回有效 cred", "CRED_MISSING");
    }
    if (!token) {
      token = await refreshTokenByCred("cn", cred, deviceIdCache.current ?? "");
    }
    return { region: "cn", cred, token, userId };
  } catch (err) {
    throw toSklandProxyError(err, "鹰角通行证换取森空岛凭证失败");
  }
}

export async function verifySklandCredentialProxy(input: {
  cred: unknown;
  token?: unknown;
  region?: SklandRegion;
}): Promise<{ region: SklandRegion; cred: string; token: string }> {
  const region: SklandRegion = input.region === "global" ? "global" : "cn";
  const cred = sanitizeCredentialField(input.cred, "cred");
  const suppliedToken =
    typeof input.token === "string" && input.token.trim()
      ? sanitizeCredentialField(input.token, "token")
      : "";
  const token =
    suppliedToken || (await refreshTokenByCred(region, cred, deviceIdCache.current ?? ""));
  return { region, cred, token };
}

function parseEndfieldRolesFromBinding(raw: unknown): SklandEndfieldRole[] {
  const data = isPlainObject(raw) ? raw : {};
  const list = Array.isArray(data.list) ? data.list : [];
  const roles: SklandEndfieldRole[] = [];
  const seen = new Set<string>();

  for (const group of list) {
    if (!isPlainObject(group) || group.appCode !== "endfield") continue;
    const bindingList = Array.isArray(group.bindingList) ? group.bindingList : [];
    for (const item of bindingList) {
      if (!isPlainObject(item) || item.isDelete === true) continue;
      const uid = typeof item.uid === "string" ? item.uid.trim() : "";
      const channelName =
        typeof item.channelName === "string" && item.channelName.trim()
          ? item.channelName.trim()
          : undefined;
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
          ...(channelName ? { channelName } : {}),
          level: typeof roleVal.level === "number" ? roleVal.level : undefined,
          isDefault: roleVal.isDefault === true,
        });
      }
    }
  }
  return roles;
}

async function withSeededClient<T>(
  region: SklandRegion,
  cred: string,
  token: string,
  action: (client: Client) => Promise<T>,
  fallbackMessage: string,
): Promise<{ result: T; dId: string }> {
  const attempt = async () => {
    const client = createRegionClient(region);
    await client.storage.setItems([
      { key: STORAGE_CREDENTIAL_KEY, value: cred },
      { key: STORAGE_OAUTH_TOKEN_KEY, value: token },
    ]);
    const result = await deviceIdCache.run(client, () => action(client));
    const dId = (await client.storage.getItem(STORAGE_DID_KEY)) ?? deviceIdCache.current ?? "";
    return { result, dId };
  };

  const cachedBefore = deviceIdCache.current;
  try {
    return await attempt();
  } catch (err) {
    const proxyErr = toSklandProxyError(err, fallbackMessage);
    // Retry once with a fresh Shumei dId if a cached dId was rejected with 10001
    if (cachedBefore && proxyErr.code === 10001) {
      deviceIdCache.invalidate(cachedBefore);
      try {
        return await attempt();
      } catch (retryErr) {
        throw toSklandProxyError(retryErr, fallbackMessage);
      }
    }
    throw proxyErr;
  }
}

export async function fetchEndfieldRolesProxy(input: {
  cred: unknown;
  token: unknown;
  region?: SklandRegion;
}): Promise<{ roles: SklandEndfieldRole[] }> {
  const region: SklandRegion = input.region === "global" ? "global" : "cn";
  const cred = sanitizeCredentialField(input.cred, "cred");
  const token = sanitizeCredentialField(input.token, "token");
  const { result } = await withSeededClient(
    region,
    cred,
    token,
    (client) => client.collections.player.getBinding(),
    "获取终末地绑定角色失败",
  );
  return { roles: parseEndfieldRolesFromBinding(result) };
}

async function fetchSignedCalculatorPath(opts: {
  region: SklandRegion;
  cred: string;
  token: string;
  dId: string;
  path: string;
  roleId: string;
  serverId: string;
}): Promise<Record<string, unknown> | null> {
  const ep = REGION_ENDPOINTS[opts.region];
  const signed = await buildSklandSignedHeaders({
    cred: opts.cred,
    token: opts.token,
    path: opts.path,
    dId: opts.dId,
  });
  const body = await fetchJson(
    `${ep.zonaiBase}${opts.path}`,
    {
      method: "GET",
      headers: {
        ...signed,
        "sk-game-role": `3_${opts.roleId}_${opts.serverId}`,
        "user-agent": HG_USER_AGENT,
        ...(opts.region === "cn" ? { "x-requested-with": "com.hypergryph.skland" } : {}),
      },
    },
    "拉取养成计算器数据失败",
    MAX_GAME_UPSTREAM_BYTES,
  );
  if (body.code !== 0 || !isPlainObject(body.data)) {
    return null;
  }
  return body.data;
}

export async function fetchEndfieldAccountBundleProxy(input: {
  cred: unknown;
  token: unknown;
  region?: SklandRegion;
  roleId: unknown;
  serverId: unknown;
}): Promise<SklandAccountBundlePayload> {
  const region: SklandRegion = input.region === "global" ? "global" : "cn";
  const cred = sanitizeCredentialField(input.cred, "cred");
  const token = sanitizeCredentialField(input.token, "token");
  const roleId = sanitizeIdField(input.roleId, "角色 UID");
  const serverId = sanitizeIdField(input.serverId, "服务器 ID");

  const startCalculatorReads = (dId: string) =>
    Promise.allSettled([
      fetchSignedCalculatorPath({
        region,
        cred,
        token,
        dId,
        path: ENDFIELD_MATERIAL_LIST_PATH,
        roleId,
        serverId,
      }),
      fetchSignedCalculatorPath({
        region,
        cred,
        token,
        dId,
        path: ENDFIELD_USER_GAME_DATA_PATH,
        roleId,
        serverId,
      }),
    ]);

  // If dId is already cached, fan out card/detail and calculator reads concurrently;
  // otherwise resolve card/detail first so skland-kit populates the shared Shumei dId.
  const cachedDid = deviceIdCache.current;
  const calcPromise = cachedDid ? startCalculatorReads(cachedDid) : null;

  const { result: rawCard, dId } = await withSeededClient(
    region,
    cred,
    token,
    (client) => client.collections.player.getEndfieldDetails({ roleId, serverId }),
    "拉取终末地角色详情失败",
  );

  const cardDetail: Record<string, unknown> = isPlainObject(rawCard) ? rawCard : {};
  const detailObj: Record<string, unknown> = isPlainObject(cardDetail.detail)
    ? cardDetail.detail
    : cardDetail;
  const baseObj = isPlainObject(detailObj.base) ? detailObj.base : null;
  if (baseObj && typeof baseObj.roleId === "string" && baseObj.roleId.trim() && baseObj.roleId.trim() !== roleId) {
    throw new SklandProxyError(409, "返回的角色 UID 与所选角色不一致，请重试", "ROLE_MISMATCH");
  }

  const [matRes, calcRes] = await (calcPromise ?? startCalculatorReads(dId));

  return {
    cardDetail,
    materialList: matRes.status === "fulfilled" ? matRes.value : null,
    userGameData: calcRes.status === "fulfilled" ? calcRes.value : null,
  };
}
