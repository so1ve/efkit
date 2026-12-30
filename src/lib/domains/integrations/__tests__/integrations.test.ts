import { createHash, createHmac } from "node:crypto";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import {
  buildEfkitArchive,
  inspectExternalImport,
  type EfkitArchiveSnapshot,
} from "#lib/domains/archive";
import { createDefaultCombatState } from "#lib/domains/combat/state";
import { ensureShipCatalog, type CatalogOperator } from "#lib/domains/dijiang/catalog";
import { defaultDijiangConfig } from "#lib/domains/dijiang/config";
import { parseRiicWebImport } from "#lib/domains/dijiang/riic-import";
import {
  defaultEssenceState,
  ensureEssenceCatalog,
  type EssenceCatalog,
} from "#lib/domains/essence/catalog";
import {
  buildEndfieldIsShare,
  parseEndfieldIsShare,
} from "#lib/domains/integrations/endfield-is";
import {
  applyMaaEndGraduationToSnapshot,
  isMaaEndEssenceInventory,
  parseMaaEndEssenceInventory,
} from "#lib/domains/integrations/maaend-essence";
import {
  buildRiicRosterExport,
  buildRiicWorkspaceExport,
} from "#lib/domains/integrations/riic-export";
import {
  fetchEndfieldAccountBundle,
  fetchEndfieldRoles,
  parseSklandCredentialInput,
  verifySklandCredential,
} from "#lib/domains/integrations/skland-client";
import {
  applySklandPreviewToSnapshot,
  isSklandRawPayload,
  parseSklandSyncData,
} from "#lib/domains/integrations/skland-parser";
import { OPERATOR_ID } from "#lib/domains/operators/operators.gen";
import { ensurePlannerCatalog } from "#lib/domains/planner/catalog";
import { defaultPlannerState } from "#lib/domains/planner/goal";
import { createDefaultProfileRoster } from "#lib/domains/roster/profile";
import {
  createDefaultWeaponProgressMap,
  sanitizeWeaponProgressEntry,
} from "#lib/domains/roster/weapons";
import { ensureWeaponsMeta } from "#lib/domains/weapons/catalog";
import {
  createSklandQrSession,
  exchangeHgToken,
  extractAccountToken,
  fetchEndfieldAccountBundleProxy,
  fetchEndfieldRolesProxy,
  pollSklandQrSession,
  resetSklandDeviceIdCache,
  SklandProxyError,
} from "#lib/server/skland-proxy";
import {
  buildSklandSignedHeaders,
  md5Hex,
} from "#lib/server/skland-sign";

let shipCatalog: CatalogOperator[];
let essenceCatalog: EssenceCatalog;

beforeAll(async () => {
  const [ship, essence] = await Promise.all([
    ensureShipCatalog(),
    ensureEssenceCatalog(),
    ensureWeaponsMeta(),
    ensurePlannerCatalog(),
  ]);
  shipCatalog = ship;
  essenceCatalog = essence;
});

function makeBaselineSnapshot(): EfkitArchiveSnapshot {
  return {
    roster: createDefaultProfileRoster("maxed"),
    weapons: createDefaultWeaponProgressMap("maxed"),
    inventory: { item_gold: 10 },
    dijiang: defaultDijiangConfig(),
    planner: defaultPlannerState(),
    essence: defaultEssenceState(),
    combat: createDefaultCombatState(),
  };
}

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

afterEach(() => {
  vi.unstubAllGlobals();
  resetSklandDeviceIdCache();
});

describe("skland-sign", () => {
  it("matches RFC 1321 MD5 test vectors", () => {
    expect(md5Hex("")).toBe("d41d8cd98f00b204e9800998ecf8427e");
    expect(md5Hex("a")).toBe("0cc175b9c0f1b6a831c399e269772661");
    expect(md5Hex("abc")).toBe("900150983cd24fb0d6963f7d28e17f72");
    expect(md5Hex("message digest")).toBe("f96b697d7cb7938d525a2f31aaf161d0");
    expect(md5Hex("abcdefghijklmnopqrstuvwxyz")).toBe(
      "c3fcd3d76192e4007dfb496cca67e13b",
    );
  });

  it("matches Node crypto HMAC-SHA256 + MD5 V2 Skland signature bit-for-bit", async () => {
    const now = 1_750_000_002_000;
    const headers = await buildSklandSignedHeaders({
      cred: "test-cred-123",
      token: "secret-signing-token",
      path: "/web/v1/game/endfield/calculate/user-game-data",
      dId: "Bsm_device_123",
      now,
    });

    const ts = "1750000000";
    const fieldJson = JSON.stringify({
      platform: "3",
      timestamp: ts,
      dId: "Bsm_device_123",
      vName: "1.0.0",
    });
    const payload = `/web/v1/game/endfield/calculate/user-game-data${ts}${fieldJson}`;
    const expectedHmac = createHmac("sha256", "secret-signing-token")
      .update(payload)
      .digest("hex");
    const expectedSign = createHash("md5").update(expectedHmac).digest("hex");

    expect(headers.cred).toBe("test-cred-123");
    expect(headers.dId).toBe("Bsm_device_123");
    expect(headers.timestamp).toBe(ts);
    expect(headers.sign).toBe(expectedSign);
  });
});

describe("skland-proxy", () => {
  it("extracts account tokens from raw strings, quoted strings, and hg JSON envelopes", () => {
    expect(extractAccountToken("  abc123XYZ  ")).toBe("abc123XYZ");
    expect(extractAccountToken('"quoted-token"')).toBe("quoted-token");
    expect(
      extractAccountToken(
        JSON.stringify({ code: 0, data: { content: "hg-content-token" } }),
      ),
    ).toBe("hg-content-token");
    expect(() => extractAccountToken("   ")).toThrow(SklandProxyError);
    expect(() => extractAccountToken("bad\nline")).toThrow(SklandProxyError);
  });

  it("creates and polls QR login sessions via skland-kit with cached Shumei dId", async () => {
    let shumeiCalls = 0;
    const seenDids: string[] = [];
    const mockFetch: typeof fetch = async (input, init) => {
      const url = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
      const headers = new Headers(init?.headers);
      if (url.startsWith("https://fp-it.portal101.cn/deviceprofile/v4")) {
        shumeiCalls++;
        return jsonResponse({ code: 1100, detail: { deviceId: "sm_qr_001" } });
      }
      if (headers.get("dId")) {
        seenDids.push(headers.get("dId")!);
      }
      if (url.endsWith("/general/v1/gen_scan/login")) {
        return jsonResponse({
          status: 0,
          type: "A",
          msg: "OK",
          data: { scanId: "scan_12345678", scanUrl: "hypergryph://scan?id=scan_12345678" },
        });
      }
      if (url.includes("/general/v1/scan_status?scanId=scan_waiting1")) {
        return jsonResponse({ status: 100, msg: "waiting" });
      }
      if (url.includes("/general/v1/scan_status?scanId=scan_scanned1")) {
        return jsonResponse({ status: 101, msg: "scanned" });
      }
      if (url.includes("/general/v1/scan_status?scanId=scan_expired1")) {
        return jsonResponse({ status: 102, msg: "expired" });
      }
      if (url.includes("/general/v1/scan_status?scanId=scan_12345678")) {
        return jsonResponse({ status: 0, data: { scanCode: "sc_ok_999" } });
      }
      if (url.endsWith("/user/auth/v1/token_by_scan_code")) {
        return jsonResponse({ status: 0, type: "A", msg: "OK", data: { token: "hg_acct_tok" } });
      }
      if (url.endsWith("/user/oauth2/v2/grant")) {
        return jsonResponse({ status: 0, type: "A", msg: "OK", data: { code: "oauth_code_1", uid: "424242" } });
      }
      if (url.endsWith("/web/v1/user/auth/generate_cred_by_code")) {
        return jsonResponse({
          code: 0,
          message: "OK",
          data: { cred: "cred_final", token: "sign_tok_final", userId: "424242" },
        });
      }
      return jsonResponse({ status: 404 }, 404);
    };
    vi.stubGlobal("fetch", mockFetch);

    const created = await createSklandQrSession();
    expect(created.scanId).toBe("scan_12345678");
    expect(await pollSklandQrSession("scan_waiting1")).toEqual({ status: "waiting" });
    expect(await pollSklandQrSession("scan_scanned1")).toEqual({ status: "scanned" });
    expect(await pollSklandQrSession("scan_expired1")).toEqual({ status: "expired" });
    await expect(pollSklandQrSession("bad id!")).rejects.toThrow(SklandProxyError);

    const ready = await pollSklandQrSession("scan_12345678");
    expect(ready).toEqual({
      status: "ready",
      region: "cn",
      cred: "cred_final",
      token: "sign_tok_final",
      userId: "424242",
    });
    expect(shumeiCalls).toBe(1);
    expect(seenDids.length).toBeGreaterThanOrEqual(3);
    expect(seenDids.every((id) => id === "Bsm_qr_001")).toBe(true);
  });

  it("exchanges Global Gryphline token and falls back to /api/v1/auth/refresh when token omitted", async () => {
    const seenUrls: string[] = [];
    const mockFetch: typeof fetch = async (input) => {
      const url = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
      seenUrls.push(url);
      if (url === "https://as.gryphline.com/user/oauth2/v2/grant") {
        return jsonResponse({ status: 0, data: { code: "global_code" } });
      }
      if (url === "https://zonai.skport.com/web/v1/user/auth/generate_cred_by_code") {
        return jsonResponse({
          code: 0,
          data: { cred: "global_cred", userId: "99001" },
        });
      }
      if (url === "https://zonai.skport.com/api/v1/auth/refresh") {
        return jsonResponse({ code: 0, data: { token: "refreshed_global_token" } });
      }
      return jsonResponse({ code: 404 }, 404);
    };
    vi.stubGlobal("fetch", mockFetch);

    const res = await exchangeHgToken(
      JSON.stringify({ data: { content: "gryph_tok" } }),
      "global",
    );
    expect(res).toEqual({
      region: "global",
      cred: "global_cred",
      token: "refreshed_global_token",
      userId: "99001",
    });
    expect(seenUrls).toContain("https://zonai.skport.com/api/v1/auth/refresh");
  });

  it("fetches roles and card/detail without userId query, sending sk-game-role and Shumei dId", async () => {
    let seenCardUrl = "";
    let seenCardRoleHeader = "";
    let seenCardDid = "";
    let seenCalcDid = "";
    const mockFetch: typeof fetch = async (input, init) => {
      const url = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
      const headers = new Headers(init?.headers);
      if (url.startsWith("https://fp-it.portal101.cn/deviceprofile/v4")) {
        return jsonResponse({ code: 1100, detail: { deviceId: "sm_role_001" } });
      }
      if (url.includes("/api/v1/game/player/binding")) {
        return jsonResponse({
          code: 0,
          message: "OK",
          data: {
            list: [
              {
                appCode: "arknights",
                bindingList: [{ uid: "ak1", nickName: "Theodora#4813", roles: [] }],
              },
              {
                appCode: "endfield",
                bindingList: [
                  {
                    uid: "551793698",
                    channelName: "官服",
                    roles: [
                      {
                        roleId: "1519155162",
                        serverId: "1",
                        nickname: "Theodora",
                        serverName: "China",
                        level: 60,
                        isDefault: false,
                      },
                    ],
                  },
                ],
              },
            ],
          },
        });
      }
      if (url.includes("/api/v1/game/endfield/card/detail")) {
        seenCardUrl = url;
        seenCardRoleHeader = headers.get("sk-game-role") ?? "";
        seenCardDid = headers.get("dId") ?? "";
        return jsonResponse({
          code: 0,
          message: "OK",
          data: {
            detail: {
              base: { roleId: "1519155162", name: "Theodora", serverName: "China", level: 60 },
              chars: [],
            },
          },
        });
      }
      if (url.includes("/web/v1/game/endfield/calculate/material-list")) {
        seenCalcDid = headers.get("dId") ?? "";
        return jsonResponse({
          code: 0,
          message: "OK",
          data: { materials: { hex_gold: { id: "hex_gold", name: "折金票" } } },
        });
      }
      if (url.includes("/web/v1/game/endfield/calculate/user-game-data")) {
        return jsonResponse({
          code: 0,
          message: "OK",
          data: {
            userGameData: {
              roleId: "1519155162",
              serverId: "1",
              itemCount: { hex_gold: 250000 },
            },
          },
        });
      }
      return jsonResponse({ code: 404 }, 404);
    };
    vi.stubGlobal("fetch", mockFetch);

    const { roles } = await fetchEndfieldRolesProxy({
      cred: "c1",
      token: "t1",
      region: "cn",
    });
    expect(roles).toEqual([
      {
        uid: "551793698",
        roleId: "1519155162",
        serverId: "1",
        nickname: "Theodora",
        serverName: "China",
        channelName: "官服",
        level: 60,
        isDefault: false,
      },
    ]);

    const bundle = await fetchEndfieldAccountBundleProxy({
      cred: "c1",
      token: "t1",
      region: "cn",
      roleId: "1519155162",
      serverId: "1",
    });
    const parsedCardUrl = new URL(seenCardUrl);
    expect(parsedCardUrl.searchParams.get("roleId")).toBe("1519155162");
    expect(parsedCardUrl.searchParams.get("serverId")).toBe("1");
    expect(parsedCardUrl.searchParams.has("userId")).toBe(false);
    expect(seenCardRoleHeader).toBe("3_1519155162_1");
    expect(seenCardDid).toBe("Bsm_role_001");
    expect(seenCalcDid).toBe("Bsm_role_001");
    expect(bundle.cardDetail).toBeTruthy();
    expect(bundle.materialList).toBeTruthy();
    expect(bundle.userGameData).toBeTruthy();
  });
});

describe("skland-client", () => {
  it("parses cred,token, bare cred, and JSON credential strings", () => {
    expect(parseSklandCredentialInput("my_cred,my_tok")).toEqual({
      cred: "my_cred",
      token: "my_tok",
    });
    expect(parseSklandCredentialInput("bare_cred_only")).toEqual({
      cred: "bare_cred_only",
      token: null,
    });
    expect(
      parseSklandCredentialInput(JSON.stringify({ cred: "j_cred", token: "j_tok" })),
    ).toEqual({ cred: "j_cred", token: "j_tok" });
    expect(() => parseSklandCredentialInput("null,undefined")).toThrow();
  });

  it("routes verify-cred, roles, and bundle calls through /api/skland/* proxy", async () => {
    const calledPaths: string[] = [];
    const mockFetch: typeof fetch = async (input) => {
      const url = String(input);
      calledPaths.push(url);
      if (url === "/api/skland/verify-cred") {
        return jsonResponse({ ok: true, data: { region: "cn", cred: "c1", token: "t_refreshed" } });
      }
      if (url === "/api/skland/roles") {
        return jsonResponse({
          ok: true,
          data: {
            roles: [
              {
                uid: "551793698",
                roleId: "1519155162",
                serverId: "1",
                nickname: "Theodora",
                serverName: "China",
                channelName: "官服",
                level: 60,
                isDefault: true,
              },
            ],
          },
        });
      }
      if (url === "/api/skland/bundle") {
        return jsonResponse({
          ok: true,
          data: {
            cardDetail: { detail: { base: { roleId: "1519155162", name: "Theodora" }, chars: [] } },
            materialList: { materials: {} },
            userGameData: { userGameData: { itemCount: {} } },
          },
        });
      }
      return jsonResponse({ ok: false, message: "not found" }, 404);
    };

    const cred = await verifySklandCredential("c1", "cn", mockFetch);
    expect(cred).toEqual({ region: "cn", cred: "c1", token: "t_refreshed" });

    const { roles } = await fetchEndfieldRoles(cred, mockFetch);
    expect(roles).toHaveLength(1);
    expect(roles[0]!.roleId).toBe("1519155162");

    const bundle = await fetchEndfieldAccountBundle(cred, roles[0]!, mockFetch);
    expect(bundle.role.roleId).toBe("1519155162");
    expect(bundle.materialList).toEqual({ materials: {} });
    expect(calledPaths).toEqual([
      "/api/skland/verify-cred",
      "/api/skland/roles",
      "/api/skland/bundle",
    ]);
  });
});

describe("skland-parser", () => {
  const sampleCardDetail = {
    code: 0,
    data: {
      detail: {
        base: {
          roleId: "500123",
          name: "测试管理员",
          serverName: "官服",
          level: 60,
          charNum: 2,
          weaponNum: 2,
        },
        dungeon: { curStamina: 180, maxStamina: 240 },
        config: { charSwitch: true },
        chars: [
          {
            id: "chr_0002_endminm",
            level: 80,
            evolvePhase: 3,
            potentialLevel: 2,
            charData: {
              id: "chr_0002_endminm",
              name: "管理员",
              skills: [
                { id: "sk_atk", type: { key: "normal_attack" } },
                { id: "sk_battle", type: { key: "normal_skill" } },
                { id: "sk_combo", type: { key: "combo_skill" } },
                { id: "sk_ult", type: { key: "ultimate_skill" } },
              ],
            },
            userSkills: {
              sk_atk: { level: 7 },
              sk_battle: { level: 8 },
              sk_combo: { level: 9 },
              sk_ult: { level: 9 },
            },
            weapon: {
              level: 80,
              breakthroughLevel: 3,
              refineLevel: 2,
              weaponData: { id: "wpn_sword_0006", name: "熔铸火焰" },
            },
            bodyEquip: { equipData: { id: "item_equip_t4_suit_fire_natr_body_01" } },
            armEquip: { equipData: { id: "item_equip_t4_suit_fire_natr_hand_01" } },
            firstAccessory: { equipData: { id: "item_equip_t4_suit_fire_natr_edc_01" } },
            secondAccessory: { equipData: { id: "item_equip_t4_suit_fire_natr_edc_02" } },
          },
          {
            id: "chr_0004_pelica",
            level: 90,
            evolvePhase: 4,
            potentialLevel: 5,
            charData: { id: "chr_0004_pelica", name: "佩丽卡" },
            userSkills: {
              pelica_normal_attack: { level: 10 },
              pelica_normal_skill: { level: 11 },
              pelica_combo: { level: 12 },
              pelica_ultimate: { level: 12 },
            },
            talent: {
              latestSpaceshipSkillNodes: [
                "spaceship_skill_chr_0004_pelica_1_2",
                "spaceship_skill_chr_0004_pelica_2_2",
              ],
            },
          },
        ],
        spaceShip: {
          rooms: [
            { id: "ctrl_1", type: 0, level: 5 },
            { id: "mfg_1", type: 1, level: 3 },
            { id: "mfg_2", type: 1, level: 2 },
            { id: "grow_1", type: 2, level: 3 },
            { id: "guest_1", type: 5, level: 2 },
          ],
        },
      },
    },
  };

  const sampleUserGameData = {
    code: 0,
    data: {
      userGameData: {
        itemCount: {
          item_gold: 1_234_567,
          item_expcard_stage2_high: 42,
          item_nonexistent_junk: 999,
        },
        userWeapons: {
          wpn_lance_0017: {
            weaponId: "wpn_lance_0017",
            level: 70,
            breakthroughLevel: 3,
            refineLevel: 1,
          },
        },
      },
    },
  };

  it("identifies Skland payloads and parses operators, weapons, inventory (gold -> 万), and rooms", () => {
    expect(isSklandRawPayload(sampleCardDetail)).toBe(true);
    expect(isSklandRawPayload(sampleUserGameData)).toBe(true);
    expect(isSklandRawPayload({ kind: "efkit-archive", version: 2 })).toBe(false);

    const preview = parseSklandSyncData({
      cardDetail: sampleCardDetail,
      userGameData: sampleUserGameData,
    });

    expect(preview.sourceKind).toBe("bundle");
    expect(preview.rosterComplete).toBe(true);
    expect(preview.role?.nickname).toBe("测试管理员");
    expect(preview.operators).toHaveLength(2);

    const endmin = preview.operators.find((o) => o.id === OPERATOR_ID.endministrator);
    expect(endmin).toMatchObject({
      level: 80,
      elite: 3,
      potential: 2,
      skills: [7, 8, 9, 9],
      weaponId: "wpn_sword_0006",
    });
    const perlica = preview.operators.find((o) => o.id === OPERATOR_ID.perlica);
    expect(perlica?.latestSpaceshipSkillNodes).toEqual([
      "spaceship_skill_chr_0004_pelica_1_2",
      "spaceship_skill_chr_0004_pelica_2_2",
    ]);

    expect(preview.weapons).toHaveLength(2);
    expect(preview.inventory.item_gold).toBe(123.5);
    expect(preview.inventory.item_expcard_stage2_high).toBe(42);
    expect(preview.inventory.item_nonexistent_junk).toBeUndefined();
    expect(preview.facilityLevels).toEqual({
      center: 5,
      mfg1: 3,
      mfg2: 2,
      grow: 3,
      guest: 2,
    });

    const base = makeBaselineSnapshot();
    // Pre-seed wpn_sword_0006 with transitional essence ranks [6, 6, 2] (potential 0)
    base.weapons.wpn_sword_0006 = sanitizeWeaponProgressEntry("wpn_sword_0006", {
      weaponId: "wpn_sword_0006",
      owned: true,
      breakStage: 2,
      level: 60,
      ranks: [6, 6, 2],
    });

    const { snapshot, summary } = applySklandPreviewToSnapshot(base, preview, {
      syncOperators: true,
      replaceUnlistedOperators: true,
      syncWeapons: true,
      syncInventory: true,
      syncFacilities: true,
    });

    expect(snapshot.roster[OPERATOR_ID.endministrator].owned).toBe(true);
    expect(snapshot.roster[OPERATOR_ID.perlica].owned).toBe(true);
    expect(snapshot.roster[OPERATOR_ID.laevatain].owned).toBe(false);
    expect(snapshot.weapons.wpn_sword_0006?.count).toBe(1);
    // Syncing operators/weapons switches combat progressionSource to "roster"
    expect(snapshot.combat.progressionSource).toBe("roster");
    expect(summary).toContain("排轴已切至我的名册");
    // Inventory/facilities-only sync leaves combat progressionSource untouched
    const invOnly = applySklandPreviewToSnapshot(base, preview, {
      syncOperators: false,
      replaceUnlistedOperators: false,
      syncWeapons: false,
      syncInventory: true,
      syncFacilities: true,
    });
    expect(invOnly.snapshot.combat.progressionSource).toBe("benchmark_01");
    // Potential updated to 2 while keeping transitional essence ([6, 6, 2] + 2 -> [6, 6, 4])
    expect(snapshot.weapons.wpn_sword_0006.ranks).toEqual([6, 6, 4]);
    expect(snapshot.weapons.wpn_sword_0006.level).toBe(80);
    expect(snapshot.weapons.wpn_lance_0017.owned).toBe(true);
    expect(snapshot.inventory.item_gold).toBe(123.5);
    expect(snapshot.dijiang.levels).toEqual({
      center: 5,
      mfg1: 3,
      mfg2: 2,
      grow: 3,
      guest: 2,
    });
  });

  it("counts multiple copies of the same Skland weapon without double-counting bag + equipped entries", () => {
    const multiCopyBundle = {
      cardDetail: {
        code: 0,
        data: {
          detail: {
            chars: [
              {
                id: "chr_0002_endminm",
                level: 90,
                evolvePhase: 4,
                weapon: {
                  level: 90,
                  breakthroughLevel: 4,
                  refineLevel: 0,
                  weaponData: { id: "wpn_sword_0006", name: "熔铸火焰" },
                },
              },
              {
                id: "chr_0005_chen",
                level: 80,
                evolvePhase: 3,
                weapon: {
                  level: 80,
                  breakthroughLevel: 3,
                  refineLevel: 0,
                  weaponData: { id: "wpn_sword_0006", name: "熔铸火焰" },
                },
              },
            ],
          },
        },
      },
      userGameData: {
        code: 0,
        data: {
          userGameData: {
            userWeapons: [
              { weaponId: "wpn_sword_0006", level: 90, breakthroughLevel: 4, refineLevel: 0 },
              { weaponId: "wpn_sword_0006", level: 80, breakthroughLevel: 3, refineLevel: 0 },
            ],
          },
        },
      },
    };
    const preview = parseSklandSyncData(multiCopyBundle);
    const sword = preview.weapons.find((w) => w.weaponId === "wpn_sword_0006");
    expect(sword?.count).toBe(2);

    const { snapshot } = applySklandPreviewToSnapshot(makeBaselineSnapshot(), preview, {
      syncOperators: true,
      replaceUnlistedOperators: false,
      syncWeapons: true,
      syncInventory: false,
      syncFacilities: false,
    });
    expect(snapshot.weapons.wpn_sword_0006?.count).toBe(2);
  });

  it("refuses to wipe unlisted operators when Skland returns a partial showcase roster", () => {
    const partial = structuredClone(sampleCardDetail);
    partial.data.detail.base.charNum = 12;
    const preview = parseSklandSyncData({ cardDetail: partial });
    expect(preview.rosterComplete).toBe(false);

    const base = makeBaselineSnapshot();
    const { snapshot } = applySklandPreviewToSnapshot(base, preview, {
      syncOperators: true,
      replaceUnlistedOperators: true,
      syncWeapons: false,
      syncInventory: false,
      syncFacilities: false,
    });

    // Unlisted operator remains owned because rosterComplete === false
    expect(snapshot.roster[OPERATOR_ID.laevatain].owned).toBe(true);
  });

  it("maps real 32-char hex material-list & user-game-data counts, aggregates EXP books, and ignores cross-role data", () => {
    const materialList = {
      code: 0,
      data: {
        materials: {
          "746e48eab41365dc786c009692d4158c": { id: "746e48eab41365dc786c009692d4158c", name: "折金票" },
          "11111111111111111111111111111111": { id: "11111111111111111111111111111111", name: "协议圆盘" },
          "22222222222222222222222222222222": { id: "22222222222222222222222222222222", name: "中黯石" },
        },
        charExpMaterials: {
          exp_s1_lo: { id: "exp_s1_lo", name: "初级作战记录", exp: 200, startLevel: 1, maxLevel: 60 },
          exp_s1_md: { id: "exp_s1_md", name: "中级作战记录", exp: 1000, startLevel: 1, maxLevel: 60 },
          exp_s1_hi: { id: "exp_s1_hi", name: "高级作战记录", exp: 10000, startLevel: 1, maxLevel: 60 },
          exp_s2_lo: { id: "exp_s2_lo", name: "初级认知载体", exp: 1000, startLevel: 60, maxLevel: 90 },
          exp_s2_hi: { id: "exp_s2_hi", name: "高级认知载体", exp: 10000, startLevel: 60, maxLevel: 90 },
        },
        weaponExpMaterials: {
          wexp_lo: { id: "wexp_lo", name: "武器检查单元", exp: 200 },
          wexp_md: { id: "wexp_md", name: "武器检查装置", exp: 1000 },
          wexp_hi: { id: "wexp_hi", name: "武器检查套组", exp: 10000 },
        },
      },
    };
    const hexUserGameData = {
      code: 0,
      data: {
        userGameData: {
          roleId: "1519155162",
          serverId: "1",
          gameLevel: "60",
          itemCount: {
            "746e48eab41365dc786c009692d4158c": 8_914_081,
            "11111111111111111111111111111111": 88,
            "22222222222222222222222222222222": 19,
            exp_s1_lo: 15, // 3,000
            exp_s1_md: 7, // 7,000
            exp_s1_hi: 2, // 20,000 => 30,000 => 3 units
            exp_s2_lo: 15, // 15,000
            exp_s2_hi: 1, // 10,000 => 25,000 => 2 units
            wexp_lo: 25, // 5,000
            wexp_md: 5, // 5,000
            wexp_hi: 4, // 40,000 => 50,000 => 5 units
          },
          userWeapons: {
            "43cfa19fb2698d35514f5476a2010df3": {
              weaponId: "43cfa19fb2698d35514f5476a2010df3",
              level: "90",
              refineLevel: "0",
              breakthroughLevel: "4",
            },
          },
          userChars: {
            "0b199a0eaae5a9b37a5d3c990b6c8bca": {
              charId: "0b199a0eaae5a9b37a5d3c990b6c8bca",
              owned: true,
              level: "90",
              evolvePhase: 4,
              potentialLevel: 1,
              talent: {
                latestSpaceshipSkillNodes: ["spaceship_skill_chr_0016_laevat_1_2"],
              },
            },
          },
        },
      },
    };

    const preview = parseSklandSyncData({
      cardDetail: sampleCardDetail,
      materialList,
      userGameData: hexUserGameData,
      expectedRole: {
        roleId: "1519155162",
        serverId: "1",
        channelName: "官服",
      },
    });
    expect(preview.role?.channelName).toBe("官服");
    expect(preview.unmatchedWeapons).toEqual([]);
    // MD5-hashed bag weapons (43cfa19fb2698d35514f5476a2010df3 === md5("wpn_sword_0003")) must decode
    expect(preview.weapons.find((w) => w.weaponId === "wpn_sword_0003")).toMatchObject({
      weaponId: "wpn_sword_0003",
      level: 90,
      breakStage: 4,
      potential: 0,
      fromBag: true,
    });
    // Non-showcase operators in userChars (0b199a0eaae5a9b37a5d3c990b6c8bca === md5("chr_0016_laevat")) merge alongside cardDetail
    expect(preview.operators.find((o) => o.id === OPERATOR_ID.laevatain)).toMatchObject({
      id: OPERATOR_ID.laevatain,
      elite: 4,
      level: 90,
      potential: 1,
    });
    expect(preview.inventory).toEqual({
      item_gold: 891.4,
      item_char_break_stage_1_2: 88,
      item_plant_spcstone_1_2: 19,
      item_expcard_stage1_high: 3,
      item_expcard_stage2_high: 2,
      item_weapon_expcard_high: 5,
    });

    // Cross-role userGameData must be ignored
    const mismatched = parseSklandSyncData({
      cardDetail: sampleCardDetail,
      materialList,
      userGameData: hexUserGameData,
      expectedRole: { roleId: "9999999999", serverId: "1" },
    });
    expect(mismatched.inventoryItemCount).toBe(0);

    // Pasting user-game-data alone still extracts operators (via MD5 or talent nodes) + weapons + MD5 items without materialList
    const calcOnly = parseSklandSyncData({
      cardDetail: hexUserGameData,
    });
    expect(calcOnly.role?.roleId).toBe("1519155162");
    expect(calcOnly.operators.some((o) => o.id === OPERATOR_ID.laevatain)).toBe(true);
    expect(calcOnly.weapons.some((w) => w.weaponId === "wpn_sword_0003")).toBe(true);
    expect(calcOnly.inventory.item_gold).toBe(891.4);
  });

  it("decodes MD5 bag weapons, alias-hashed operators without talent nodes, upgrades rosterComplete, skips owned=false weapons, and replaces untouched factory weapons", () => {
    const funnelMd5 = md5Hex("wpn_funnel_0016");
    const swordMd5 = md5Hex("wpn_sword_0019");
    const endminMaleMd5 = md5Hex("chr_0002_endminm");
    const arcaneMd5 = md5Hex("chr_0032_lizhiyan");
    const goldMd5 = md5Hex("item_gold");

    // Partial showcase cardDetail (only 1 of 2 chars) + complete calculator userGameData
    const showcaseCard = {
      code: 0,
      data: {
        detail: {
          base: { roleId: "888", name: "展示测试", serverName: "官服", level: 60, charNum: 2 },
          config: { charSwitch: false },
          chars: [
            {
              id: "chr_0032_lizhiyan",
              level: 90,
              evolvePhase: 4,
              potentialLevel: 2,
              weapon: {
                level: 90,
                breakthroughLevel: 4,
                refineLevel: 1,
                weaponData: { id: funnelMd5, name: "四二式\u00b7肃阵" },
              },
            },
          ],
        },
      },
    };
    const calcPayload = {
      code: 0,
      data: {
        userGameData: {
          roleId: "888",
          serverId: "1",
          itemCount: {
            [goldMd5]: 500_000,
          },
          userChars: {
            [arcaneMd5]: { charId: arcaneMd5, owned: true, level: "90", evolvePhase: 4 },
            [endminMaleMd5]: { charId: endminMaleMd5, owned: true, level: "80", evolvePhase: 3, potentialLevel: 5 },
          },
          userWeapons: {
            [funnelMd5]: { weaponId: funnelMd5, level: "90", breakthroughLevel: "4", refineLevel: "1" },
            [swordMd5]: { weaponId: swordMd5, level: "60", breakthroughLevel: "2", refineLevel: "3" },
            [md5Hex("wpn_lance_0017")]: {
              weaponId: md5Hex("wpn_lance_0017"),
              owned: false,
              level: "1",
              breakthroughLevel: "0",
              refineLevel: "0",
            },
          },
        },
      },
    };

    const preview = parseSklandSyncData({
      cardDetail: showcaseCard,
      userGameData: calcPayload,
    });

    expect(preview.rosterComplete).toBe(true);
    expect(preview.operators).toHaveLength(2);
    expect(preview.operators.find((o) => o.id === OPERATOR_ID.endministrator)).toMatchObject({
      elite: 3,
      level: 80,
      potential: 5,
    });
    expect(preview.weapons.map((w) => w.weaponId).sort()).toEqual([
      "wpn_funnel_0016",
      "wpn_sword_0019",
    ]);
    expect(preview.weapons.find((w) => w.weaponId === "wpn_sword_0019")).toMatchObject({
      level: 60,
      breakStage: 2,
      potential: 3,
    });
    expect(preview.inventory.item_gold).toBe(50);

    // Syncing onto an untouched factory maxed baseline replaces the 34 fake factory weapons with real synced weapons
    const untouchedFactory = makeBaselineSnapshot();
    const { snapshot } = applySklandPreviewToSnapshot(untouchedFactory, preview, {
      syncOperators: true,
      replaceUnlistedOperators: true,
      syncWeapons: true,
      syncInventory: true,
      syncFacilities: false,
    });
    expect(Object.keys(snapshot.weapons).sort()).toEqual(["wpn_funnel_0016", "wpn_sword_0019"]);
  });

  it("normalizes weapon names with middle dots/dots/spaces, checks all ID candidates, parses userWeapons arrays, and heals equipped weapons when syncWeapons is off", () => {
    const sklandMiddleDotName = `四二式\u00b7肃阵`;
    const sklandObjVariant = `OBJ\u3000轻芒`;

    const bundle = {
      cardDetail: {
        code: 0,
        data: {
          detail: {
            base: { roleId: "777", name: "测试员", serverName: "官服", level: 60, charNum: 3 },
            chars: [
              {
                id: "chr_0032_lizhiyan",
                level: 90,
                evolvePhase: 4,
                weapon: {
                  level: 90,
                  breakthroughLevel: 4,
                  refineLevel: 1,
                  weaponData: {
                    id: "skland_opaque_999",
                    name: sklandMiddleDotName,
                  },
                },
              },
              {
                id: "chr_0002_endminm",
                level: 80,
                evolvePhase: 3,
                weapon: {
                  level: 80,
                  breakthroughLevel: 3,
                  refineLevel: 0,
                  weaponData: {
                    id: "skland_opaque_888",
                    name: sklandObjVariant,
                  },
                },
              },
              {
                id: "chr_0005_chen",
                level: 70,
                evolvePhase: 3,
                weapon: {
                  level: 70,
                  breakthroughLevel: 2,
                  refineLevel: 0,
                  templateId: "wpn_sword_0006",
                  weaponData: {
                    id: "skland_opaque_777",
                    name: "未知占位名",
                  },
                },
              },
            ],
          },
        },
      },
      userGameData: {
        code: 0,
        data: {
          userGameData: {
            userWeapons: [
              {
                id: "opaque_bag_1",
                weaponData: { id: "opaque_bag_wpn", name: "O.B.J.\u30fb尖峰" },
                level: 60,
                breakthroughLevel: 2,
                refineLevel: 0,
              },
            ],
          },
        },
      },
    };

    expect(isSklandRawPayload(bundle.userGameData)).toBe(true);

    const preview = parseSklandSyncData(bundle);
    expect(preview.unmatchedWeapons).toEqual([]);
    expect(preview.operators.find((o) => o.id === OPERATOR_ID.arcane)?.weaponId).toBe(
      "wpn_funnel_0016",
    );
    expect(preview.operators.find((o) => o.id === OPERATOR_ID.endministrator)?.weaponId).toBe(
      "wpn_sword_0019",
    );
    expect(preview.operators.find((o) => o.id === OPERATOR_ID.chen_qianyu)?.weaponId).toBe(
      "wpn_sword_0006",
    );
    expect(preview.weapons.some((w) => w.weaponId === "wpn_lance_0013")).toBe(true);

    // Operator-only sync (syncWeapons: false) still ensures equipped weapons are marked owned
    const base = makeBaselineSnapshot();
    base.weapons.wpn_funnel_0016 = sanitizeWeaponProgressEntry("wpn_funnel_0016", {
      weaponId: "wpn_funnel_0016",
      owned: false,
      count: 0,
      breakStage: 3,
      level: 80,
      ranks: [6, 6, 3],
    });
    delete base.weapons.wpn_sword_0019;

    const { snapshot } = applySklandPreviewToSnapshot(base, preview, {
      syncOperators: true,
      replaceUnlistedOperators: false,
      syncWeapons: false,
      syncInventory: false,
      syncFacilities: false,
    });

    expect(snapshot.weapons.wpn_funnel_0016.owned).toBe(true);
    expect(snapshot.weapons.wpn_funnel_0016.count).toBe(1);
    expect(snapshot.weapons.wpn_funnel_0016.ranks).toEqual([6, 6, 3]);
    expect(snapshot.weapons.wpn_sword_0019.owned).toBe(true);
    expect(snapshot.weapons.wpn_sword_0019.level).toBe(80);
  });
});

describe("riic-export bidirectional round-trip", () => {
  it("exports workspace and roster schemas that round-trip cleanly via parseRiicWebImport", () => {
    const base = makeBaselineSnapshot();
    base.roster[OPERATOR_ID.perlica] = {
      ...base.roster[OPERATOR_ID.perlica],
      owned: true,
      elite: 3,
      latestSpaceshipSkillNodes: ["spaceship_skill_chr_0004_pelica_1_2"],
    };
    base.roster[OPERATOR_ID.laevatain] = {
      ...base.roster[OPERATOR_ID.laevatain],
      owned: false,
    };
    base.dijiang = {
      ...base.dijiang,
      levels: { center: 5, mfg1: 3, mfg2: 2, grow: 2, guest: 3 },
      mfg: ["op_exp", "op_exp"],
      grow: { crystal: 2, fungus: 3, mineral: 1 },
      priority: ["clue", "grow", "op_exp", "wp_exp"],
      assist: true,
    };

    const workspace = buildRiicWorkspaceExport(base.roster, base.dijiang, shipCatalog);
    expect(workspace.options.mfg).toBe("2干员");
    expect(workspace.options.grow).toEqual({ 晶植: 2, 菌类: 3, 矿物: 1 });

    const importedWorkspace = parseRiicWebImport(workspace);
    expect(importedWorkspace).not.toBeNull();
    expect(importedWorkspace?.configPatch?.levels).toEqual(base.dijiang.levels);
    expect(importedWorkspace?.configPatch?.mfg).toEqual(["op_exp", "op_exp"]);
    expect(importedWorkspace?.configPatch?.grow).toEqual(base.dijiang.grow);
    expect(importedWorkspace?.configPatch?.assist).toBe(true);
    const perlica = importedWorkspace?.operators?.find((o) => o.id === OPERATOR_ID.perlica);
    expect(perlica?.elite).toBe(3);
    expect(perlica?.latestSpaceshipSkillNodes).toEqual([
      "spaceship_skill_chr_0004_pelica_1_2",
    ]);

    const rosterOnly = buildRiicRosterExport(base.roster, shipCatalog);
    const importedRoster = parseRiicWebImport(rosterOnly);
    expect(importedRoster?.operators?.length).toBe(workspace.operators.length);
  });
});

describe("endfield-is bidirectional share links", () => {
  it("round-trips special slugs, promotions, recipes, and growth category", () => {
    const base = makeBaselineSnapshot();
    for (const entry of Object.values(base.roster)) {
      entry.owned = false;
    }
    const chosen = [
      [OPERATOR_ID.chen_qianyu, 2],
      [OPERATOR_ID.da_pan, 3],
      [OPERATOR_ID.last_rite, 4],
      [OPERATOR_ID.zhuang_fangyi, 1],
      [OPERATOR_ID.argent_flow, 4],
    ] as const;
    for (const [id, elite] of chosen) {
      base.roster[id] = { ...base.roster[id], owned: true, elite };
    }
    base.dijiang = {
      ...base.dijiang,
      mfg: ["op_exp", "wp_exp"],
      grow: { crystal: 0, fungus: 6, mineral: 0 },
    };

    const exported = buildEndfieldIsShare(base.roster, base.dijiang, shipCatalog);
    expect(exported.url).toContain("https://www.endfieldis.dpdns.org/#config=");
    expect(exported.operatorCount).toBe(5);

    const parsed = parseEndfieldIsShare(exported.url, 6);
    expect(parsed).not.toBeNull();
    expect(parsed!.unmatchedIds).toEqual([]);
    expect(parsed!.mfg).toEqual(["op_exp", "wp_exp"]);
    expect(parsed!.grow).toEqual({ crystal: 0, fungus: 6, mineral: 0 });
    const byId = new Map(parsed!.operators.map((o) => [o.id, o.elite]));
    for (const [id, elite] of chosen) {
      expect(byId.get(id)).toBe(elite);
    }
  });
});

describe("maaend-essence inventory parser", () => {
  const sampleMaaEnd = {
    format: "maaend.essence_inventory",
    version: 1,
    updated_at: "2026-12-29T12:00:00Z",
    account_id: "acct_1",
    coverage_complete: true,
    items: [
      {
        id: "e1",
        quality: "flawless_gold",
        skills: [
          { id: "gat_passive_attr_wisd", level: 4 },
          { id: "gat_passive_attr_icedam", level: 3 },
          { id: "gst_passive_keyword", level: 2 },
        ],
      },
      {
        id: "e2",
        quality: "flawless_gold",
        skills: [
          { id: "gat_passive_attr_wisd", level: 6 },
          { id: "gat_passive_attr_atk", level: 5 },
          { id: "gst_passive_ult", level: 3 },
        ],
      },
      {
        id: "e3",
        quality: "purple",
        skills: [
          { id: "gat_passive_attr_agi", level: 2 },
          { id: "gat_passive_attr_atk", level: 2 },
          { id: "gst_passive_magabn", level: 1 },
        ],
      },
    ],
  };

  it("matches flawless gold 3-term essences, scores them, and graduates without marking unowned weapons owned", () => {
    expect(isMaaEndEssenceInventory(sampleMaaEnd)).toBe(true);

    const preview = parseMaaEndEssenceInventory(
      sampleMaaEnd,
      essenceCatalog,
      ["wpn_sword_0006"],
      new Set(["wpn_sword_0006", "wpn_claym_0018"]),
    );

    expect(preview.totalItemCount).toBe(3);
    expect(preview.flawlessGoldCount).toBe(2);
    expect(preview.skippedNonGoldCount).toBe(1);

    const sword = preview.matchedWeapons.find((w) => w.weaponId === "wpn_sword_0006");
    expect(sword?.alreadyGraduated).toBe(true);
    expect(sword?.bestScore).toBe(30 + 15 + 14);
    expect(sword?.bestLevels).toEqual([6, 5, 3]);

    // Both wpn_claym_0018 and wpn_claym_0019 share (wisd, icedam, keyword)
    expect(preview.newlyGraduableWeaponIds).toContain("wpn_claym_0018");
    expect(preview.newlyGraduableWeaponIds).toContain("wpn_claym_0019");
    expect(preview.ownedNewlyGraduableWeaponIds).toEqual(["wpn_claym_0018"]);

    const base = makeBaselineSnapshot();
    delete base.weapons.wpn_claym_0019;
    const { snapshot, addedCount } = applyMaaEndGraduationToSnapshot(
      base,
      ["wpn_claym_0018", "wpn_claym_0019"],
      essenceCatalog,
      true,
    );
    expect(addedCount).toBe(2);
    expect(snapshot.essence.graduatedWeaponIds).toContain("wpn_claym_0018");
    expect(snapshot.essence.graduatedWeaponIds).toContain("wpn_claym_0019");
    expect(snapshot.weapons.wpn_claym_0019.owned).toBe(false);
    expect(snapshot.weapons.wpn_claym_0019.ranks).toEqual([9, 9, 4]);
  });

  it("auto-detects all 5 formats through inspectExternalImport", () => {
    const base = makeBaselineSnapshot();
    const opts = { essenceCatalog, ownedWeaponIds: new Set(["wpn_sword_0006"]) };

    const efkitRes = inspectExternalImport(
      JSON.stringify(buildEfkitArchive(base)),
      base,
      opts,
    );
    expect(efkitRes.kind).toBe("efkit-archive");

    const maaRes = inspectExternalImport(JSON.stringify(sampleMaaEnd), base, opts);
    expect(maaRes.kind).toBe("maaend-essence");

    const riicRes = inspectExternalImport(
      JSON.stringify(buildRiicWorkspaceExport(base.roster, base.dijiang, shipCatalog)),
      base,
      opts,
    );
    expect(riicRes.kind).toBe("riic-web");

    const eisRes = inspectExternalImport(
      buildEndfieldIsShare(base.roster, base.dijiang, shipCatalog).url,
      base,
      opts,
    );
    expect(eisRes.kind).toBe("endfield-is");

    const sklandRes = inspectExternalImport(
      JSON.stringify({
        code: 0,
        data: { userGameData: { itemCount: { item_gold: 50000 } } },
      }),
      base,
      opts,
    );
    expect(sklandRes.kind).toBe("skland-raw");
  });
});
