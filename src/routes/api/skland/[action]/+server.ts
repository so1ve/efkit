import { json } from "@sveltejs/kit";
import type { RequestHandler } from "./$types";
import {
  createSklandQrSession,
  exchangeHgToken,
  fetchEndfieldAccountBundleProxy,
  fetchEndfieldRolesProxy,
  pollSklandQrSession,
  SklandProxyError,
  verifySklandCredentialProxy,
  type SklandRegion,
} from "#lib/server/skland-proxy";
import { isPlainObject } from "#lib/utils/json";

export const prerender = false;

const MAX_BODY_BYTES = 16 * 1024;
const NO_STORE_HEADERS = {
  "Cache-Control": "no-store, no-cache, must-revalidate",
  Pragma: "no-cache",
} as const;

async function parseJsonBody(request: Request): Promise<Record<string, unknown>> {
  const contentLen = Number(request.headers.get("content-length") ?? "0");
  if (Number.isFinite(contentLen) && contentLen > MAX_BODY_BYTES) {
    throw new SklandProxyError(413, "请求体过大", "BODY_TOO_LARGE");
  }
  const text = await request.text();
  if (text.length > MAX_BODY_BYTES) {
    throw new SklandProxyError(413, "请求体过大", "BODY_TOO_LARGE");
  }
  if (!text.trim()) return {};
  try {
    const parsed: unknown = JSON.parse(text);
    if (!isPlainObject(parsed)) {
      throw new SklandProxyError(400, "请求必须是 JSON 对象", "INVALID_JSON");
    }
    return parsed;
  } catch (err) {
    if (err instanceof SklandProxyError) throw err;
    throw new SklandProxyError(400, "JSON 格式无效", "INVALID_JSON");
  }
}

function readRegion(value: unknown): SklandRegion {
  return value === "global" ? "global" : "cn";
}

export const POST: RequestHandler = async ({ params, request, url }) => {
  const origin = request.headers.get("origin");
  if (origin && origin !== url.origin) {
    return json(
      { ok: false, code: "FORBIDDEN_ORIGIN", message: "拒绝跨站调用" },
      { status: 403, headers: NO_STORE_HEADERS },
    );
  }

  try {
    const action = params.action;
    if (action === "qr-create") {
      const data = await createSklandQrSession();
      return json({ ok: true, data }, { headers: NO_STORE_HEADERS });
    }

    if (action === "qr-poll") {
      const body = await parseJsonBody(request);
      const scanId = typeof body.scanId === "string" ? body.scanId : "";
      const data = await pollSklandQrSession(scanId);
      return json({ ok: true, data }, { headers: NO_STORE_HEADERS });
    }

    if (action === "hg-token") {
      const body = await parseJsonBody(request);
      const rawToken = typeof body.token === "string" ? body.token : "";
      const data = await exchangeHgToken(rawToken, readRegion(body.region));
      return json({ ok: true, data }, { headers: NO_STORE_HEADERS });
    }

    if (action === "verify-cred") {
      const body = await parseJsonBody(request);
      const data = await verifySklandCredentialProxy({
        cred: body.cred,
        token: body.token,
        region: readRegion(body.region),
      });
      return json({ ok: true, data }, { headers: NO_STORE_HEADERS });
    }

    if (action === "roles") {
      const body = await parseJsonBody(request);
      const data = await fetchEndfieldRolesProxy({
        cred: body.cred,
        token: body.token,
        region: readRegion(body.region),
      });
      return json({ ok: true, data }, { headers: NO_STORE_HEADERS });
    }

    if (action === "bundle") {
      const body = await parseJsonBody(request);
      const data = await fetchEndfieldAccountBundleProxy({
        cred: body.cred,
        token: body.token,
        region: readRegion(body.region),
        roleId: body.roleId,
        serverId: body.serverId,
      });
      return json({ ok: true, data }, { headers: NO_STORE_HEADERS });
    }

    return json(
      { ok: false, code: "UNKNOWN_ACTION", message: "不支持的操作类型" },
      { status: 404, headers: NO_STORE_HEADERS },
    );
  } catch (err) {
    if (err instanceof SklandProxyError) {
      return json(
        { ok: false, code: err.code, message: err.message },
        { status: err.status, headers: NO_STORE_HEADERS },
      );
    }
    return json(
      { ok: false, code: "INTERNAL_ERROR", message: "森空岛同步代理异常，请稍后重试" },
      { status: 500, headers: NO_STORE_HEADERS },
    );
  }
};
