import { createHash, createHmac } from "node:crypto";
import { beforeAll, describe, expect, it } from "vitest";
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
} from "#lib/domains/integrations/skland-client";
import {
  buildSklandSignedHeaders,
  md5Hex,
} from "#lib/domains/integrations/skland-crypto";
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
  pollSklandQrSession,
  SklandProxyError,
} from "#lib/server/skland-proxy";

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

describe("skland-crypto", () => {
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
      path: "/api/v1/game/endfield/card/detail",
      query: "roleId=1001&serverId=1",
      now,
    });

    const ts = "1750000000";
    const fieldJson = JSON.stringify({
      platform: "3",
      timestamp: ts,
      dId: "",
      vName: "1.0.0",
    });
    const payload = `/api/v1/game/endfield/card/detailroleId=1001&serverId=1${ts}${fieldJson}`;
    const expectedHmac = createHmac("sha256", "secret-signing-token")
      .update(payload)
      .digest("hex");
    const expectedSign = createHash("md5").update(expectedHmac).digest("hex");

    expect(headers.cred).toBe("test-cred-123");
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

  it("creates and polls QR login sessions through full cred exchange", async () => {
    const mockFetch: typeof fetch = async (input) => {
      const url = String(input);
      if (url.endsWith("/general/v1/gen_scan/login")) {
        return jsonResponse({
          status: 0,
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
        return jsonResponse({ status: 0, data: { token: "hg_acct_tok" } });
      }
      if (url.endsWith("/user/oauth2/v2/grant")) {
        return jsonResponse({ status: 0, data: { code: "oauth_code_1" } });
      }
      if (url.endsWith("/web/v1/user/auth/generate_cred_by_code")) {
        return jsonResponse({
          code: 0,
          data: { cred: "cred_final", token: "sign_tok_final", userId: "424242" },
        });
      }
      return jsonResponse({ status: 404 }, 404);
    };

    const created = await createSklandQrSession(mockFetch);
    expect(created.scanId).toBe("scan_12345678");
    expect(await pollSklandQrSession("scan_waiting1", mockFetch)).toEqual({
      status: "waiting",
    });
    expect(await pollSklandQrSession("scan_scanned1", mockFetch)).toEqual({
      status: "scanned",
    });
    expect(await pollSklandQrSession("scan_expired1", mockFetch)).toEqual({
      status: "expired",
    });
    await expect(pollSklandQrSession("bad id!", mockFetch)).rejects.toThrow(
      SklandProxyError,
    );

    const ready = await pollSklandQrSession("scan_12345678", mockFetch);
    expect(ready).toEqual({
      status: "ready",
      region: "cn",
      cred: "cred_final",
      token: "sign_tok_final",
      userId: "424242",
    });
  });

  it("exchanges Global Gryphline token and falls back to /api/v1/auth/refresh when token omitted", async () => {
    const seenUrls: string[] = [];
    const mockFetch: typeof fetch = async (input) => {
      const url = String(input);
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

    const res = await exchangeHgToken(
      JSON.stringify({ data: { content: "gryph_tok" } }),
      "global",
      mockFetch,
    );
    expect(res).toEqual({
      region: "global",
      cred: "global_cred",
      token: "refreshed_global_token",
      userId: "99001",
    });
    expect(seenUrls).toContain("https://zonai.skport.com/api/v1/auth/refresh");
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

  it("fetches bound Endfield roles and falls back to /web/v1 card/detail", async () => {
    let seenRoleHeader = "";
    const mockFetch: typeof fetch = async (input, init) => {
      const url = String(input);
      const headers = new Headers(init?.headers);
      if (headers.get("sk-game-role")) {
        seenRoleHeader = headers.get("sk-game-role")!;
      }
      if (url.includes("/api/v1/game/player/binding")) {
        return jsonResponse({
          code: 0,
          data: {
            list: [
              {
                appCode: "arknights",
                bindingList: [{ uid: "ak1", roles: [{ roleId: "ak1", serverId: "1" }] }],
              },
              {
                appCode: "endfield",
                bindingList: [
                  {
                    uid: "u_777",
                    roles: [
                      {
                        roleId: "500123",
                        serverId: "1",
                        nickname: "管理员一号",
                        serverName: "官方服",
                        level: 58,
                        isDefault: true,
                      },
                    ],
                  },
                ],
              },
            ],
          },
        });
      }
      if (url.includes("/api/v1/user/teenager")) {
        return jsonResponse({ code: 0, data: { teenager: { userId: "uid_900" } } });
      }
      if (url.includes("/api/v1/game/endfield/card/detail")) {
        return jsonResponse({ code: 500, message: "retry web endpoint" }, 500);
      }
      if (url.includes("/web/v1/game/endfield/card/detail")) {
        return jsonResponse({
          code: 0,
          data: { detail: { base: { roleId: "500123", name: "管理员一号" }, chars: [] } },
        });
      }
      if (url.includes("/web/v1/game/endfield/calculate/user-game-data")) {
        return jsonResponse({
          code: 0,
          data: { userGameData: { itemCount: { item_gold: 250000 } } },
        });
      }
      return jsonResponse({ code: 0, data: {} });
    };

    const cred = { region: "cn" as const, cred: "c1", token: "t1" };
    const { userId, roles } = await fetchEndfieldRoles(cred, mockFetch);
    expect(userId).toBe("uid_900");
    expect(roles).toHaveLength(1);
    expect(roles[0]!.roleId).toBe("500123");

    const bundle = await fetchEndfieldAccountBundle(cred, roles[0]!, userId, mockFetch);
    expect(seenRoleHeader).toBe("3_500123_1");
    expect(bundle.cardDetail).toBeTruthy();
    expect(bundle.userGameData).toBeTruthy();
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

    const { snapshot } = applySklandPreviewToSnapshot(base, preview, {
      syncOperators: true,
      replaceUnlistedOperators: true,
      syncWeapons: true,
      syncInventory: true,
      syncFacilities: true,
    });

    expect(snapshot.roster[OPERATOR_ID.endministrator].owned).toBe(true);
    expect(snapshot.roster[OPERATOR_ID.perlica].owned).toBe(true);
    expect(snapshot.roster[OPERATOR_ID.laevatain].owned).toBe(false);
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
