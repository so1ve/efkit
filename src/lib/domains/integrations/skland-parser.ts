/**
 * Pure parser and merge projection for Skland / Skport Endfield data.
 * Shared identically by live online sync and raw JSON file/text import.
 */

import type { CombatPlannerState } from "#lib/domains/combat/types";
import {
  clampGrowAllocation,
  filterLocksByOwnedOperators,
  sanitizeDijiangConfig,
} from "#lib/domains/dijiang/config";
import type { DijiangConfig, FacilityLevels } from "#lib/domains/dijiang/types";
import { sanitizeInventoryMap } from "#lib/domains/inventory";
import {
  ALL_OPERATOR_IDS,
  OPERATOR_ID,
  OPERATOR_META,
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import { getPlannerCatalog, isPlannerCatalogLoaded } from "#lib/domains/planner/catalog";
import { CURRENCY_EXP_STAGES, CURRENCY_EXP_UNIT_VALUE } from "#lib/domains/planner/constants";
import {
  clampPotential,
  clampSkillsForElite,
  clampStageAndLevel,
  weaponRanksForPotential,
  type OperatorPotential,
} from "#lib/domains/operators/progression";
import {
  sanitizeEquipIds,
  sanitizeProfileEntry,
  type ProfileRosterMap,
} from "#lib/domains/roster/profile";
import {
  sanitizeWeaponId,
  sanitizeWeaponProgressEntry,
  weaponSkillCountFor,
  type WeaponProgressMap,
} from "#lib/domains/roster/weapons";
import { getWeaponsMeta, isWeaponsMetaLoaded } from "#lib/domains/weapons/catalog";
import { isPlainObject } from "#lib/utils/json";
import { clampInt } from "#lib/utils/math";

export interface SklandParsedOperator {
  id: OperatorId;
  name: string;
  elite: number;
  level: number;
  potential: OperatorPotential;
  skills: [number, number, number, number] | null;
  weaponId: string;
  equipIds: [string, string, string, string] | null;
  latestSpaceshipSkillNodes: string[] | null;
}

export interface SklandParsedWeapon {
  weaponId: string;
  count: number;
  breakStage: number;
  level: number;
  potential: OperatorPotential;
  fromBag: boolean;
}

interface MergedSklandWeapon extends SklandParsedWeapon {
  bagCount: number;
  equippedCount: number;
}

export interface SklandRoleSummary {
  roleId: string;
  nickname: string;
  serverName: string;
  channelName?: string;
  level: number;
  worldLevel: number | null;
  charNum: number | null;
  weaponNum: number | null;
  curStamina: number | null;
  maxStamina: number | null;
}

export interface SklandSyncPreview {
  sourceKind: "card-detail" | "user-game-data" | "bundle";
  role: SklandRoleSummary | null;
  rosterComplete: boolean;
  operators: SklandParsedOperator[];
  weapons: SklandParsedWeapon[];
  inventory: Record<string, number>;
  inventoryItemCount: number;
  facilityLevels: FacilityLevels | null;
  unmatchedOperators: string[];
  unmatchedWeapons: string[];
}

export interface SklandApplyOptions {
  syncOperators: boolean;
  replaceUnlistedOperators: boolean;
  syncWeapons: boolean;
  syncInventory: boolean;
  syncFacilities: boolean;
}

function asObj(value: unknown): Record<string, unknown> | null {
  return isPlainObject(value) ? value : null;
}

function readStr(value: unknown, maxLen = 256): string {
  return typeof value === "string" && value.length <= maxLen ? value.trim() : "";
}

function readInt(value: unknown, min: number, max: number): number | null {
  const n = typeof value === "string" && /^\d{1,12}$/.test(value.trim()) ? Number(value) : value;
  return typeof n === "number" && Number.isInteger(n) && n >= min && n <= max ? n : null;
}

function unwrapEnvelope(raw: unknown): Record<string, unknown> | null {
  const top = asObj(raw);
  if (!top) return null;
  if ("code" in top && typeof top.code === "number" && top.code !== 0) {
    throw new Error(
      typeof top.message === "string" && top.message
        ? `森空岛数据返回错误：${top.message}`
        : `森空岛数据包含错误状态（code=${top.code}）`,
    );
  }
  const data = asObj(top.data);
  return data ?? top;
}

/**
 * Fast discriminator for raw JSON auto-detection (Skland `card/detail` or `user-game-data`).
 */
export function isSklandRawPayload(raw: unknown): boolean {
  const top = asObj(raw);
  if (!top || top.kind === "efkit-archive" || top.format === "maaend.essence_inventory") {
    return false;
  }
  const data = asObj(top.data) ?? top;
  const detail = asObj(data.detail) ?? data;
  if (Array.isArray(detail.chars) && asObj(detail.base)) {
    const base = asObj(detail.base)!;
    if (readStr(base.roleId) || readStr(base.name)) return true;
  }
  const userGameData = asObj(data.userGameData);
  if (userGameData && (asObj(userGameData.itemCount) || asObj(userGameData.userWeapons))) {
    return true;
  }
  return false;
}

function resolveWeaponIdByIdOrName(
  rawId: unknown,
  rawName: unknown,
  operatorId?: OperatorId,
): string {
  const byId = sanitizeWeaponId(rawId, operatorId);
  if (byId) return byId;
  const name = readStr(rawName);
  if (!name || !isWeaponsMetaLoaded()) return "";
  for (const meta of Object.values(getWeaponsMeta().weapons)) {
    if (meta.name === name) {
      return sanitizeWeaponId(meta.id, operatorId);
    }
  }
  return "";
}

function classifySkillSlot(skillMeta: Record<string, unknown>, idx: number): number | null {
  const typeObj = asObj(skillMeta.type);
  const typeKey = (readStr(typeObj?.key) || readStr(skillMeta.type)).toLowerCase();
  const skillId = readStr(skillMeta.id).toLowerCase();
  const probe = `${typeKey} ${skillId}`;
  if (probe.includes("normal_attack") || probe.includes("_attack")) return 0;
  if (probe.includes("normal_skill") || probe.includes("battle") || probe.includes("_skill_")) return 1;
  if (probe.includes("combo")) return 2;
  if (probe.includes("ultimate") || probe.includes("ult")) return 3;
  return idx >= 0 && idx < 4 ? idx : null;
}

function parseCharacterSkills(
  charObj: Record<string, unknown>,
  charData: Record<string, unknown>,
  elite: number,
): [number, number, number, number] | null {
  const userSkills = asObj(charObj.userSkills);
  if (!userSkills) return null;

  const out: Array<number | null> = [null, null, null, null];
  let foundAny = false;
  const staticSkills = Array.isArray(charData.skills) ? charData.skills : [];
  for (let i = 0; i < staticSkills.length; i++) {
    const sk = asObj(staticSkills[i]);
    if (!sk) continue;
    const skId = readStr(sk.id);
    const userEntry = skId ? asObj(userSkills[skId]) : null;
    const lv = readInt(userEntry?.level, 1, 15);
    if (lv === null) continue;
    const slot = classifySkillSlot(sk, i);
    if (slot !== null && out[slot] === null) {
      out[slot] = lv;
      foundAny = true;
    }
  }

  // Fallback: match keys directly inside userSkills if static charData.skills omitted
  if (!foundAny) {
    for (const [skId, val] of Object.entries(userSkills)) {
      const userEntry = asObj(val);
      const lv = readInt(userEntry?.level ?? val, 1, 15);
      if (lv === null) continue;
      const slot = classifySkillSlot({ id: skId }, -1);
      if (slot !== null && out[slot] === null) {
        out[slot] = lv;
        foundAny = true;
      }
    }
  }

  if (!foundAny) return null;
  const fallback = out.find((v) => v !== null) ?? 1;
  return clampSkillsForElite(
    [out[0] ?? fallback, out[1] ?? fallback, out[2] ?? fallback, out[3] ?? fallback],
    elite,
    fallback,
  );
}

function extractEquipId(slotObj: unknown): string {
  const obj = asObj(slotObj);
  if (!obj) return "";
  const equipData = asObj(obj.equipData);
  const candidates = [
    readStr(equipData?.id),
    readStr(equipData?.equipId),
    readStr(obj.equipId),
    readStr(obj.templateId),
    readStr(obj.id),
  ];
  return candidates.find((c) => c.startsWith("item_equip_")) ?? "";
}

function parseCharacterEquips(
  charObj: Record<string, unknown>,
): [string, string, string, string] | null {
  const rawIds = [
    extractEquipId(charObj.bodyEquip),
    extractEquipId(charObj.armEquip),
    extractEquipId(charObj.firstAccessory),
    extractEquipId(charObj.secondAccessory),
  ];
  if (rawIds.every((id) => !id)) return null;
  return sanitizeEquipIds(rawIds) ?? null;
}

function parseFacilityLevels(detail: Record<string, unknown>): FacilityLevels | null {
  const rootShip = asObj(detail.spaceShip);
  const roomLists: unknown[] = [];
  if (rootShip && Array.isArray(rootShip.rooms)) {
    roomLists.push(rootShip.rooms);
  } else if (Array.isArray(detail.domain)) {
    for (const d of detail.domain) {
      const ship = asObj(asObj(d)?.spaceShip);
      if (ship && Array.isArray(ship.rooms)) {
        roomLists.push(ship.rooms);
      }
    }
  }
  if (roomLists.length === 0) return null;

  const rooms: Array<{ id: string; type: number; level: number }> = [];
  const seenIds = new Set<string>();
  const ordinals = new Map<number, number>();
  for (const list of roomLists) {
    if (!Array.isArray(list)) return null;
    for (const rawRoom of list) {
      const room = asObj(rawRoom);
      if (!room) continue;
      const type = readInt(room.type, 0, 1000);
      const level = readInt(room.level, 0, 20);
      if (type === null || level === null) return null;
      const ord = (ordinals.get(type) ?? 0) + 1;
      ordinals.set(type, ord);
      const id = readStr(room.id) || `room-${type}-${ord}`;
      if (seenIds.has(id)) continue;
      seenIds.add(id);
      rooms.push({ id, type, level });
    }
  }

  const byType = (t: number) =>
    rooms.filter((r) => r.type === t).sort((a, b) => a.id.localeCompare(b.id));
  const centers = byType(0);
  const mfgs = byType(1);
  const grows = byType(2);
  const guests = byType(5).length ? byType(5) : byType(3);

  if (centers.length !== 1 || mfgs.length !== 2 || grows.length > 1 || guests.length > 1) {
    return null;
  }
  const center = centers[0]!.level;
  if (center < 1 || center > 5) return null;
  const maxMfg = center >= 4 ? 3 : center >= 2 ? 2 : 1;
  const maxGrow = center >= 5 ? 3 : center >= 3 ? 2 : center >= 2 ? 1 : 0;
  const maxGuest = center >= 5 ? 3 : center >= 4 ? 2 : center >= 3 ? 1 : 0;

  const levels: FacilityLevels = {
    center,
    mfg1: clampInt(mfgs[0]!.level, 1, maxMfg, maxMfg),
    mfg2: clampInt(mfgs[1]!.level, 1, maxMfg, maxMfg),
    grow: clampInt(grows[0]?.level ?? 0, 0, maxGrow, 0),
    guest: clampInt(guests[0]?.level ?? 0, 0, maxGuest, 0),
  };
  return levels;
}

function mergeParsedWeapon(
  map: Map<string, MergedSklandWeapon>,
  candidate: Omit<SklandParsedWeapon, "count"> & { copyCount?: number },
): void {
  const copies = Math.max(1, Math.min(99, Math.round(candidate.copyCount ?? 1)));
  const prev = map.get(candidate.weaponId);
  if (!prev) {
    const bagCount = candidate.fromBag ? copies : 0;
    const equippedCount = candidate.fromBag ? 0 : copies;
    map.set(candidate.weaponId, {
      weaponId: candidate.weaponId,
      count: Math.max(bagCount, equippedCount, 1),
      bagCount,
      equippedCount,
      breakStage: candidate.breakStage,
      level: candidate.level,
      potential: candidate.potential,
      fromBag: candidate.fromBag,
    });
    return;
  }
  const bagCount = prev.bagCount + (candidate.fromBag ? copies : 0);
  const equippedCount = prev.equippedCount + (candidate.fromBag ? 0 : copies);
  const betterProgress =
    candidate.breakStage > prev.breakStage ||
    (candidate.breakStage === prev.breakStage && candidate.level > prev.level) ||
    (candidate.breakStage === prev.breakStage &&
      candidate.level === prev.level &&
      candidate.potential > prev.potential);
  map.set(candidate.weaponId, {
    weaponId: candidate.weaponId,
    count: Math.min(99, Math.max(bagCount, equippedCount, 1)),
    bagCount,
    equippedCount,
    breakStage: betterProgress ? candidate.breakStage : prev.breakStage,
    level: betterProgress ? candidate.level : prev.level,
    potential: Math.max(prev.potential, candidate.potential) as OperatorPotential,
    fromBag: prev.fromBag || candidate.fromBag,
  });
}

const HEX32_RE = /^[0-9a-f]{32}$/i;
const CHR_NODE_ID_RE = /(?:^|_)(chr_\d{4}_[a-z0-9]+)(?:_|$)/i;

type MaterialCatalogEntry =
  | { kind: "material"; name: string }
  | { kind: "char-exp-stage1"; exp: number }
  | { kind: "char-exp-stage2"; exp: number }
  | { kind: "weapon-exp"; exp: number };

function buildMaterialCatalog(rawMaterialList: unknown): Map<string, MaterialCatalogEntry> {
  const map = new Map<string, MaterialCatalogEntry>();
  const data = unwrapEnvelope(rawMaterialList);
  if (!data) return map;

  const materials = asObj(data.materials);
  if (materials) {
    for (const [id, rawItem] of Object.entries(materials)) {
      const item = asObj(rawItem);
      if (!item) continue;
      const name = readStr(item.name);
      if (name) map.set(id, { kind: "material", name });
    }
  }

  const charExp = asObj(data.charExpMaterials);
  if (charExp) {
    for (const [id, rawItem] of Object.entries(charExp)) {
      const item = asObj(rawItem);
      if (!item) continue;
      const exp = readInt(item.exp, 1, 10_000_000);
      if (exp === null) continue;
      const name = readStr(item.name);
      const startLevel = readInt(item.startLevel, 0, 200);
      const maxLevel = readInt(item.maxLevel, 0, 200);
      const isStage2 =
        (startLevel !== null && startLevel >= 60) ||
        name.includes("认知载体");
      const isStage1 =
        !isStage2 &&
        ((maxLevel !== null && maxLevel <= 60) || name.includes("作战记录"));
      if (isStage2) {
        map.set(id, { kind: "char-exp-stage2", exp });
      } else if (isStage1) {
        map.set(id, { kind: "char-exp-stage1", exp });
      }
    }
  }

  const weaponExp = asObj(data.weaponExpMaterials);
  if (weaponExp) {
    for (const [id, rawItem] of Object.entries(weaponExp)) {
      const item = asObj(rawItem);
      if (!item) continue;
      const exp = readInt(item.exp, 1, 10_000_000);
      if (exp !== null) {
        map.set(id, { kind: "weapon-exp", exp });
      }
    }
  }

  return map;
}

function buildEfkitItemIdByName(): Map<string, string> {
  const byName = new Map<string, string>();
  if (!isPlannerCatalogLoaded()) return byName;
  for (const item of Object.values(getPlannerCatalog().items)) {
    byName.set(item.name, item.id);
  }
  return byName;
}

function extractOperatorIdFromCalcChar(charObj: Record<string, unknown>): OperatorId | null {
  const direct = resolveOperatorId(readStr(charObj.charId));
  if (direct) return direct;
  const talent = asObj(charObj.talent);
  if (!talent) return null;
  const pools = [
    talent.latestSpaceshipSkillNodes,
    talent.latestFactorySkillNodes,
    talent.attrNodes,
    talent.latestPassiveSkillNodes,
  ];
  for (const pool of pools) {
    if (!Array.isArray(pool)) continue;
    for (const node of pool) {
      if (typeof node !== "string") continue;
      const match = CHR_NODE_ID_RE.exec(node);
      if (!match?.[1]) continue;
      const opId = resolveOperatorId(match[1]);
      if (opId) return opId;
    }
  }
  return null;
}

function parseCalcUserCharsFallback(
  game: Record<string, unknown>,
  operators: SklandParsedOperator[],
): void {
  const rawChars = asObj(game.userChars);
  if (!rawChars) return;
  const seenOps = new Set<OperatorId>(operators.map((op) => op.id));

  for (const val of Object.values(rawChars)) {
    const charObj = asObj(val);
    if (!charObj || charObj.owned === false) continue;
    const opId = extractOperatorIdFromCalcChar(charObj);
    if (!opId || seenOps.has(opId)) continue;
    seenOps.add(opId);

    const rawLevel = readInt(charObj.level, 1, 90) ?? 1;
    const rawElite = readInt(charObj.evolvePhase, 0, 4);
    const { level, stage: elite } = clampStageAndLevel(rawLevel, rawElite, rawLevel);
    const potential = clampPotential(charObj.potentialLevel, 0);

    let latestSpaceshipSkillNodes: string[] | null = null;
    const talent = asObj(charObj.talent);
    if (talent && Array.isArray(talent.latestSpaceshipSkillNodes)) {
      latestSpaceshipSkillNodes = [
        ...new Set(
          talent.latestSpaceshipSkillNodes.filter(
            (n): n is string =>
              typeof n === "string" && n.startsWith("spaceship_skill_") && n.length <= 128,
          ),
        ),
      ];
    }

    operators.push({
      id: opId,
      name: OPERATOR_META[opId].name,
      elite,
      level,
      potential,
      skills: null,
      weaponId: "",
      equipIds: null,
      latestSpaceshipSkillNodes,
    });
  }
}

function parseInventoryAndBagWeapons(
  rawUserGameData: unknown,
  rawMaterialList: unknown,
  expectedRole: { roleId: string; serverId: string } | undefined,
  weaponMap: Map<string, MergedSklandWeapon>,
  unmatchedWeapons: Set<string>,
): { inventory: Record<string, number>; game: Record<string, unknown> | null } {
  const data = unwrapEnvelope(rawUserGameData);
  const game = asObj(data?.userGameData) ?? data;
  if (!game) return { inventory: {}, game: null };

  if (expectedRole) {
    const returnedRoleId = readStr(game.roleId);
    const returnedServerId = readStr(game.serverId);
    if (
      (returnedRoleId && returnedRoleId !== expectedRole.roleId) ||
      (returnedServerId && returnedServerId !== expectedRole.serverId)
    ) {
      return { inventory: {}, game: null };
    }
  }

  const rawWeapons = asObj(game.userWeapons);
  if (rawWeapons) {
    for (const [key, val] of Object.entries(rawWeapons)) {
      const w = asObj(val);
      if (!w) continue;
      const wData = asObj(w.weaponData);
      const rawId = [w.weaponId, wData?.id, w.templateId, w.id, key].find(
        (x) => typeof x === "string" && x.startsWith("wpn_"),
      );
      const rawName = wData?.name ?? w.name;
      const weaponId = resolveWeaponIdByIdOrName(rawId, rawName);
      if (!weaponId) {
        // Ignore opaque 32-char hex weapon IDs from calculator payloads when unmapped
        if (typeof rawId === "string" && rawId && !HEX32_RE.test(rawId)) {
          unmatchedWeapons.add(rawId);
        } else if (typeof rawName === "string" && rawName.trim()) {
          unmatchedWeapons.add(rawName.trim());
        }
        continue;
      }
      const rawLevel = readInt(w.level, 1, 90) ?? 1;
      const rawBreak = readInt(w.breakthroughLevel ?? w.breakthrough, 0, 4);
      const { level, stage: breakStage } = clampStageAndLevel(rawLevel, rawBreak, rawLevel);
      const potential = clampPotential(w.refineLevel ?? w.refine, 0);
      const copyCount = readInt(w.count ?? w.num, 1, 99) ?? 1;
      mergeParsedWeapon(weaponMap, {
        weaponId,
        copyCount,
        breakStage,
        level,
        potential,
        fromBag: true,
      });
    }
  }

  const rawCounts = asObj(game.itemCount);
  if (!rawCounts) return { inventory: {}, game };

  const materialCatalog = buildMaterialCatalog(rawMaterialList);
  const efkitItemIdByName = buildEfkitItemIdByName();
  const converted: Record<string, number> = {};
  let goldRaw = 0;
  let stage1ExpRaw = 0;
  let stage2ExpRaw = 0;
  let weaponExpRaw = 0;

  for (const [itemId, val] of Object.entries(rawCounts)) {
    const rawNum = readInt(val, 0, 1_000_000_000);
    if (rawNum === null || rawNum <= 0) continue;

    const meta = materialCatalog.get(itemId);
    if (meta) {
      if (meta.kind === "char-exp-stage1") {
        stage1ExpRaw += rawNum * meta.exp;
      } else if (meta.kind === "char-exp-stage2") {
        stage2ExpRaw += rawNum * meta.exp;
      } else if (meta.kind === "weapon-exp") {
        weaponExpRaw += rawNum * meta.exp;
      } else {
        const efkitId = efkitItemIdByName.get(meta.name);
        if (efkitId === "item_gold" || meta.name === "折金票") {
          goldRaw += rawNum;
        } else if (efkitId) {
          converted[efkitId] = (converted[efkitId] ?? 0) + rawNum;
        }
      }
      continue;
    }

    if (itemId === "item_gold") {
      goldRaw += rawNum;
    } else if (!HEX32_RE.test(itemId)) {
      converted[itemId] = (converted[itemId] ?? 0) + rawNum;
    }
  }

  if (goldRaw > 0) {
    converted.item_gold = Math.round((goldRaw / CURRENCY_EXP_UNIT_VALUE) * 10) / 10;
  }
  if (stage1ExpRaw > 0) {
    const units = Math.floor(stage1ExpRaw / CURRENCY_EXP_UNIT_VALUE);
    if (units > 0) {
      const id = CURRENCY_EXP_STAGES.combatExp.itemId;
      converted[id] = (converted[id] ?? 0) + units;
    }
  }
  if (stage2ExpRaw > 0) {
    const units = Math.floor(stage2ExpRaw / CURRENCY_EXP_UNIT_VALUE);
    if (units > 0) {
      const id = CURRENCY_EXP_STAGES.cognitiveExp.itemId;
      converted[id] = (converted[id] ?? 0) + units;
    }
  }
  if (weaponExpRaw > 0) {
    const units = Math.floor(weaponExpRaw / CURRENCY_EXP_UNIT_VALUE);
    if (units > 0) {
      const id = CURRENCY_EXP_STAGES.weaponExp.itemId;
      converted[id] = (converted[id] ?? 0) + units;
    }
  }

  return { inventory: sanitizeInventoryMap(converted), game };
}

/**
 * Parses either a combined online Skland bundle or a single raw pasted JSON payload.
 */
export function parseSklandSyncData(input: {
  cardDetail?: unknown;
  materialList?: unknown;
  userGameData?: unknown;
  expectedRole?: {
    roleId: string;
    serverId: string;
    nickname?: string;
    serverName?: string;
    channelName?: string;
  };
}): SklandSyncPreview {
  const operators: SklandParsedOperator[] = [];
  const unmatchedOperators: string[] = [];
  const weaponMap = new Map<string, MergedSklandWeapon>();
  const unmatchedWeapons = new Set<string>();

  let role: SklandRoleSummary | null = null;
  let rosterComplete = false;
  let facilityLevels: FacilityLevels | null = null;
  let hasCardDetail = false;

  if (input.cardDetail !== undefined && input.cardDetail !== null) {
    const data = unwrapEnvelope(input.cardDetail);
    const detail = asObj(data?.detail) ?? data;
    if (detail && Array.isArray(detail.chars)) {
      hasCardDetail = true;
      const base = asObj(detail.base);
      const dungeon = asObj(detail.dungeon);
      const config = asObj(detail.config);

      if (base) {
        const charNum = readInt(base.charNum, 0, 1000);
        const roleId = readStr(base.roleId) || input.expectedRole?.roleId || "";
        role = {
          roleId,
          nickname:
            readStr(base.name) ||
            input.expectedRole?.nickname ||
            roleId ||
            "终末地管理员",
          serverName: readStr(base.serverName) || input.expectedRole?.serverName || "",
          ...(input.expectedRole?.channelName
            ? { channelName: input.expectedRole.channelName }
            : {}),
          level: readInt(base.level, 0, 1000) ?? 0,
          worldLevel: readInt(base.worldLevel, 0, 100),
          charNum,
          weaponNum: readInt(base.weaponNum, 0, 5000),
          curStamina: readInt(dungeon?.curStamina, 0, 10000),
          maxStamina: readInt(dungeon?.maxStamina, 0, 10000),
        };
        rosterComplete =
          config?.charSwitch !== false &&
          !(charNum !== null && charNum > 0 && detail.chars.length < charNum);
      } else {
        rosterComplete = false;
      }

      const seenOps = new Set<OperatorId>();
      for (const rawChar of detail.chars) {
        const charObj = asObj(rawChar);
        if (!charObj) continue;
        const charData = asObj(charObj.charData) ?? {};
        const opId =
          resolveOperatorId(readStr(charData.id)) ??
          resolveOperatorId(readStr(charObj.id)) ??
          resolveOperatorId(readStr(charData.name)) ??
          resolveOperatorId(readStr(charData.charName));
        if (!opId) {
          const unknownLabel = readStr(charData.name) || readStr(charData.id) || readStr(charObj.id);
          if (unknownLabel) unmatchedOperators.push(unknownLabel);
          continue;
        }
        if (seenOps.has(opId)) continue;
        seenOps.add(opId);

        const rawLevel = readInt(charObj.level, 1, 90) ?? 1;
        const rawElite = readInt(charObj.evolvePhase, 0, 4);
        const { level, stage: elite } = clampStageAndLevel(rawLevel, rawElite, rawLevel);
        const potential = clampPotential(charObj.potentialLevel, 0);
        const skills = parseCharacterSkills(charObj, charData, elite);
        const equipIds = parseCharacterEquips(charObj);

        let latestSpaceshipSkillNodes: string[] | null = null;
        const talent = asObj(charObj.talent);
        if (talent && Array.isArray(talent.latestSpaceshipSkillNodes)) {
          latestSpaceshipSkillNodes = [
            ...new Set(
              talent.latestSpaceshipSkillNodes.filter(
                (n): n is string =>
                  typeof n === "string" && n.startsWith("spaceship_skill_") && n.length <= 128,
              ),
            ),
          ];
        }

        let weaponId = "";
        const wObj = asObj(charObj.weapon);
        if (wObj) {
          const wData = asObj(wObj.weaponData) ?? {};
          weaponId = resolveWeaponIdByIdOrName(
            wData.id ?? wObj.weaponId ?? wObj.templateId ?? wObj.id,
            wData.name ?? wData.weaponName,
            opId,
          );
          if (weaponId) {
            const wLvRaw = readInt(wObj.level, 1, 90) ?? 1;
            const wBreakRaw = readInt(wObj.breakthroughLevel ?? wObj.breakthrough, 0, 4);
            const wStage = clampStageAndLevel(wLvRaw, wBreakRaw, wLvRaw);
            const wPot = clampPotential(wObj.refineLevel ?? wObj.refine, 0);
            mergeParsedWeapon(weaponMap, {
              weaponId,
              breakStage: wStage.stage,
              level: wStage.level,
              potential: wPot,
              fromBag: false,
            });
          } else {
            const unknownWpn = readStr(wData.name) || readStr(wData.id);
            if (unknownWpn) unmatchedWeapons.add(unknownWpn);
          }
        }

        operators.push({
          id: opId,
          name: OPERATOR_META[opId].name,
          elite,
          level,
          potential,
          skills,
          weaponId,
          equipIds,
          latestSpaceshipSkillNodes,
        });
      }

      facilityLevels = parseFacilityLevels(detail);
    }
  }

  let hasUserGameData = false;
  let inventory: Record<string, number> = {};
  const rawCalcSource =
    input.userGameData !== undefined && input.userGameData !== null
      ? input.userGameData
      : !hasCardDetail && input.cardDetail !== undefined && input.cardDetail !== null
        ? input.cardDetail
        : null;

  if (rawCalcSource !== null) {
    const parsedCalc = parseInventoryAndBagWeapons(
      rawCalcSource,
      input.materialList,
      input.expectedRole,
      weaponMap,
      unmatchedWeapons,
    );
    inventory = parsedCalc.inventory;
    const game = parsedCalc.game;
    hasUserGameData = Boolean(
      game && (asObj(game.itemCount) || asObj(game.userWeapons) || asObj(game.userChars)),
    );
    if (game && !hasCardDetail) {
      parseCalcUserCharsFallback(game, operators);
      const calcRoleId = readStr(game.roleId);
      if (!role && calcRoleId) {
        role = {
          roleId: calcRoleId,
          nickname: input.expectedRole?.nickname || `UID ${calcRoleId}`,
          serverName: input.expectedRole?.serverName || "",
          ...(input.expectedRole?.channelName
            ? { channelName: input.expectedRole.channelName }
            : {}),
          level: readInt(game.gameLevel, 0, 1000) ?? 0,
          worldLevel: null,
          charNum: null,
          weaponNum: null,
          curStamina: null,
          maxStamina: null,
        };
      }
    }
  }

  const weapons: SklandParsedWeapon[] = [...weaponMap.values()].map(
    ({ bagCount: _b, equippedCount: _e, ...rest }) => rest,
  );
  const inventoryItemCount = Object.keys(inventory).length;
  if (!hasCardDetail && !hasUserGameData) {
    throw new Error("未识别到有效的森空岛终末地数据（请确认是终末地而非明日方舟本篇数据）");
  }

  const sourceKind =
    hasCardDetail && hasUserGameData
      ? "bundle"
      : hasCardDetail
        ? "card-detail"
        : "user-game-data";

  return {
    sourceKind,
    role,
    rosterComplete,
    operators,
    weapons,
    inventory,
    inventoryItemCount,
    facilityLevels,
    unmatchedOperators,
    unmatchedWeapons: [...unmatchedWeapons],
  };
}

export interface SklandSnapshotTarget {
  roster: ProfileRosterMap;
  weapons: WeaponProgressMap;
  inventory: Record<string, number>;
  dijiang: DijiangConfig;
  combat?: CombatPlannerState;
}

/**
 * Purely applies selected sections of a `SklandSyncPreview` onto the current EFKit snapshot.
 */
export function applySklandPreviewToSnapshot<T extends SklandSnapshotTarget>(
  current: T,
  preview: SklandSyncPreview,
  options: SklandApplyOptions,
): {
  snapshot: T;
  summary: string;
} {
  const nextRoster: ProfileRosterMap = { ...current.roster };
  const nextWeapons: WeaponProgressMap = { ...current.weapons };
  let nextInventory = current.inventory;
  let nextDijiang = current.dijiang;
  let nextCombat = current.combat;
  const appliedParts: string[] = [];
  let syncedCombatRelevant = false;

  if (options.syncOperators && preview.operators.length > 0) {
    const incomingById = new Map(preview.operators.map((op) => [op.id, op]));
    const shouldMarkUnlistedUnowned = options.replaceUnlistedOperators && preview.rosterComplete;

    for (const id of ALL_OPERATOR_IDS) {
      const prev = nextRoster[id];
      const inc = incomingById.get(id);
      if (inc) {
        nextRoster[id] = sanitizeProfileEntry({
          ...prev,
          id,
          owned: true,
          elite: inc.elite,
          level: inc.level,
          potential: inc.potential,
          ...(inc.skills ? { skills: inc.skills } : {}),
          ...(inc.weaponId ? { weaponId: inc.weaponId } : {}),
          ...(inc.equipIds ? { equipIds: inc.equipIds } : {}),
          ...(inc.latestSpaceshipSkillNodes !== null
            ? { latestSpaceshipSkillNodes: inc.latestSpaceshipSkillNodes }
            : {}),
        });
      } else if (shouldMarkUnlistedUnowned && id !== OPERATOR_ID.endministrator) {
        nextRoster[id] = sanitizeProfileEntry({
          ...prev,
          id,
          owned: false,
        });
      }
    }
    appliedParts.push(`${preview.operators.length} 名干员`);
    syncedCombatRelevant = true;
  }

  if (options.syncWeapons && preview.weapons.length > 0) {
    for (const w of preview.weapons) {
      const prev = nextWeapons[w.weaponId];
      const skillCount = weaponSkillCountFor(w.weaponId);
      const ranks = weaponRanksForPotential(w.potential, prev?.ranks, skillCount);
      nextWeapons[w.weaponId] = sanitizeWeaponProgressEntry(w.weaponId, {
        weaponId: w.weaponId,
        owned: true,
        count: w.count,
        breakStage: w.breakStage,
        level: w.level,
        ranks,
      });
    }
    appliedParts.push(`${preview.weapons.length} 把武器`);
    syncedCombatRelevant = true;
  }

  if (options.syncInventory && preview.inventoryItemCount > 0) {
    nextInventory = { ...current.inventory, ...preview.inventory };
    appliedParts.push(`${preview.inventoryItemCount} 项材料`);
  }

  if (options.syncFacilities && preview.facilityLevels) {
    const lv = preview.facilityLevels;
    const prevMax = current.dijiang.levels.grow * 3;
    const nextMax = lv.grow * 3;
    const prevUsed =
      current.dijiang.grow.crystal +
      current.dijiang.grow.fungus +
      current.dijiang.grow.mineral;
    const nextGrow =
      lv.grow === 0
        ? { crystal: 0, fungus: 0, mineral: 0 }
        : prevMax === 0 && prevUsed === 0
          ? { crystal: nextMax, fungus: 0, mineral: 0 }
          : clampGrowAllocation(current.dijiang.grow, nextMax);
    nextDijiang = sanitizeDijiangConfig({
      ...current.dijiang,
      levels: lv,
      grow: nextGrow,
    });
    appliedParts.push(`帝江号设施（中枢 Lv.${lv.center}）`);
  }

  // Always keep Dijiang locks consistent with owned ship operators
  const ownedShip = new Set<OperatorId>();
  for (const entry of Object.values(nextRoster)) {
    if (entry.owned && entry.id !== OPERATOR_ID.endministrator) {
      ownedShip.add(entry.id);
    }
  }
  nextDijiang = {
    ...nextDijiang,
    locks: filterLocksByOwnedOperators(nextDijiang.locks, ownedShip),
  };

  let switchedCombatToRoster = false;
  if (syncedCombatRelevant && nextCombat && nextCombat.progressionSource !== "roster") {
    nextCombat = {
      ...nextCombat,
      progressionSource: "roster",
    };
    switchedCombatToRoster = true;
  }

  const summary =
    appliedParts.length > 0
      ? `已从森空岛同步：${appliedParts.join("、")}${switchedCombatToRoster ? "（排轴已切至我的名册）" : ""}`
      : "未勾选需要同步的数据分区";

  return {
    snapshot: {
      ...current,
      roster: nextRoster,
      weapons: nextWeapons,
      inventory: nextInventory,
      dijiang: nextDijiang,
      ...(nextCombat !== undefined ? { combat: nextCombat } : {}),
    } as T,
    summary,
  };
}
