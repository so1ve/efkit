import type { CombatRosterEntry, CombatWeaponEntry } from "#lib/domains/combat/types";
import {
  getShipCatalogOperator,
  isShipCatalogLoaded,
  maxSkillNodesFor,
  type CatalogOperator,
} from "#lib/domains/dijiang/catalog";
import type { RosterSolverEntry } from "#lib/domains/dijiang/types";
import {
  ALL_OPERATOR_IDS,
  defaultWeaponForOperator,
  OPERATOR_META,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import {
  clampEquipForge,
  clampPotential,
  clampSkillsForElite,
  clampStageAndLevel,
  clampWeaponRanks,
  ELITE_MIN_LEVEL,
  isWeaponEssenceFlawless,
  type EquipForgeLevel,
  type OperatorPotential,
} from "#lib/domains/operators/progression";
import {
  createDefaultProfileRoster,
  hasPersonalRosterData,
  mergeSolverEntriesIntoProfile,
  projectProfileToCombatRoster,
  projectWeaponsToCombatMap,
  resolveOperatorBuild,
  sanitizeEquipIds,
  sanitizeProfileEntry,
  sanitizeProfileRoster,
  type OperatorProfileEntry,
  type ProfileRosterMap,
  type ResolvedOperatorBuild,
} from "#lib/domains/roster/profile";
import {
  applyWeaponEssenceGraduation,
  createDefaultWeaponProgress,
  createDefaultWeaponProgressMap,
  isWeaponOwned,
  resolveWeaponProgress,
  sanitizeWeaponId,
  sanitizeWeaponProgressEntry,
  sanitizeWeaponProgressMap,
  weaponSkillCountFor,
  type WeaponProgressEntry,
  type WeaponProgressMap,
} from "#lib/domains/roster/weapons";
import { getWeaponMeta } from "#lib/domains/weapons/catalog";
import { createReversibleSlice } from "#lib/utils/history.svelte";
import { clampInt } from "#lib/utils/math";
import { snapshotClone } from "#lib/utils/snapshot.svelte";
import {
  appHistory,
  type TransactionMeta,
  type TxId,
  type WriteReason,
} from "./history.svelte";

export interface CombatSlotWritebackPayload {
  elite: number;
  level: number;
  potential: OperatorPotential;
  skillLevels: readonly [number, number, number, number];
  weaponId: string;
  weaponLevel: number;
  weaponRanks: readonly [number, number, number];
  equipIds?: readonly [string, string, string, string];
  equipForge: EquipForgeLevel;
}

type RosterAfterWriteListener = (reason: WriteReason) => void;
type WeaponRanksSyncListener = (weaponId: string, graduated: boolean) => void;

const rosterAfterWriteListeners = new Set<RosterAfterWriteListener>();
const weaponRanksSyncListeners = new Set<WeaponRanksSyncListener>();

export function onRosterAfterWrite(listener: RosterAfterWriteListener): () => void {
  rosterAfterWriteListeners.add(listener);
  return () => {
    rosterAfterWriteListeners.delete(listener);
  };
}

export function onWeaponRanksSync(listener: WeaponRanksSyncListener): () => void {
  weaponRanksSyncListeners.add(listener);
  return () => {
    weaponRanksSyncListeners.delete(listener);
  };
}

function weaponNameFor(weaponId: string): string {
  return getWeaponMeta(weaponId)?.name ?? weaponId;
}

function describeOperatorPatch(
  id: OperatorId,
  patch: Partial<OperatorProfileEntry>,
): TransactionMeta {
  const name = OPERATOR_META[id].name;
  const keys = (Object.keys(patch) as (keyof OperatorProfileEntry)[]).filter(
    (k) => k !== "id",
  );
  if (keys.length === 1 && keys[0] === "owned") {
    return { label: patch.owned ? `标记持有「${name}」` : `取消持有「${name}」` };
  }
  if (keys.length > 0 && keys.every((k) => k === "level" || k === "elite")) {
    return { label: `调整「${name}」等级`, mergeKey: `roster:op:${id}:level` };
  }
  if (keys.length === 1 && keys[0] === "skills") {
    return { label: `调整「${name}」技能等级`, mergeKey: `roster:op:${id}:skills` };
  }
  if (keys.length === 1 && keys[0] === "potential") {
    return { label: `调整「${name}」潜能`, mergeKey: `roster:op:${id}:potential` };
  }
  if (keys.length === 1 && keys[0] === "equipForge") {
    return { label: `调整「${name}」金装精锻`, mergeKey: `roster:op:${id}:equipForge` };
  }
  if (keys.length === 1 && keys[0] === "equipIds") {
    return {
      label: patch.equipIds ? `调整「${name}」金装配装` : `清除「${name}」金装配装`,
    };
  }
  if (keys.length === 1 && keys[0] === "latestSpaceshipSkillNodes") {
    return { label: `调整「${name}」基建技能` };
  }
  return { label: `更新「${name}」练度` };
}

function describeWeaponPatch(
  weaponId: string,
  patch: Partial<Omit<WeaponProgressEntry, "weaponId">>,
): TransactionMeta {
  const name = weaponNameFor(weaponId);
  const keys = Object.keys(patch) as (keyof Omit<WeaponProgressEntry, "weaponId">)[];
  if (keys.length > 0 && keys.every((k) => k === "level" || k === "breakStage")) {
    return { label: `调整「${name}」等级`, mergeKey: `roster:weapon:${weaponId}:level` };
  }
  if (keys.length === 1 && keys[0] === "ranks") {
    return { label: `调整「${name}」词条等级`, mergeKey: `roster:weapon:${weaponId}:ranks` };
  }
  if (keys.length === 1 && keys[0] === "count") {
    return { label: `调整「${name}」持有数量`, mergeKey: `roster:weapon:${weaponId}:count` };
  }
  return { label: `更新「${name}」练度` };
}

class RosterStore {
  private readonly rosterSlice = createReversibleSlice<ProfileRosterMap>(appHistory, {
    key: "efkit:roster",
    label: "干员名册",
    fallback: () => createDefaultProfileRoster("maxed"),
    sanitize: sanitizeProfileRoster,
    onAfterWrite: (_next, _prev, reason) => {
      for (const listener of [...rosterAfterWriteListeners]) {
        listener(reason);
      }
    },
  });

  private readonly weaponsSlice = createReversibleSlice<WeaponProgressMap>(appHistory, {
    key: "efkit:weapons",
    label: "武器练度",
    fallback: () => createDefaultWeaponProgressMap("maxed"),
    sanitize: sanitizeWeaponProgressMap,
  });

  constructor() {
    this.reconcileEquippedWeapons();
  }

  private reconcileEquippedWeapons(): void {
    const roster = this.rosterSlice.current;
    const weapons = this.weaponsSlice.current;
    let patch: WeaponProgressMap | null = null;
    for (const id of ALL_OPERATOR_IDS) {
      const entry = roster[id];
      if (!entry?.owned || !entry.weaponId) continue;
      const wid = entry.weaponId;
      const cur = patch?.[wid] ?? weapons[wid];
      if (cur && cur.owned !== false) continue;
      if (!patch) patch = snapshotClone(weapons);
      patch[wid] = cur
        ? sanitizeWeaponProgressEntry(wid, {
            ...cur,
            owned: true,
            count: Math.max(1, cur.count || 1),
          })
        : resolveWeaponProgress(wid, patch, {
            owned: true,
            breakStage: entry.elite,
            level: entry.level,
          });
    }
    if (patch) {
      this.weaponsSlice.setSilent(patch);
    }
  }

  get isMemoryFallback(): boolean {
    return this.rosterSlice.isMemoryFallback || this.weaponsSlice.isMemoryFallback;
  }

  get lastPersistError(): unknown {
    return this.rosterSlice.lastPersistError ?? this.weaponsSlice.lastPersistError;
  }

  clearLastPersistError(): void {
    this.rosterSlice.clearLastPersistError();
    this.weaponsSlice.clearLastPersistError();
  }

  get roster(): ProfileRosterMap {
    return this.rosterSlice.current;
  }

  get weapons(): WeaponProgressMap {
    return this.weaponsSlice.current;
  }

  readonly ownedCount = $derived.by((): number => {
    let count = 0;
    const map = this.rosterSlice.current;
    for (const id of ALL_OPERATOR_IDS) {
      if (map[id]?.owned) count += 1;
    }
    return count;
  });

  get totalCount(): number {
    return ALL_OPERATOR_IDS.length;
  }

  readonly ownedWeaponIds = $derived.by((): string[] => {
    const out: string[] = [];
    for (const [wid, entry] of Object.entries(this.weaponsSlice.current)) {
      if (entry && entry.owned !== false) out.push(wid);
    }
    return out;
  });

  readonly ownedWeaponCount = $derived(this.ownedWeaponIds.length);

  readonly equippedByWeapon: ReadonlyMap<string, OperatorId[]> = $derived.by(() => {
    const map = new Map<string, OperatorId[]>();
    const roster = this.rosterSlice.current;
    for (const id of ALL_OPERATOR_IDS) {
      const entry = roster[id];
      if (!entry?.owned || !entry.weaponId) continue;
      const list = map.get(entry.weaponId);
      if (list) list.push(id);
      else map.set(entry.weaponId, [id]);
    }
    return map;
  });

  readonly weaponIds = $derived.by((): string[] => {
    const seen = new Set<string>();
    const out: string[] = [];
    for (const wid of this.ownedWeaponIds) {
      seen.add(wid);
      out.push(wid);
    }
    const map = this.rosterSlice.current;
    for (const id of ALL_OPERATOR_IDS) {
      const e = map[id];
      if (!e?.owned) continue;
      const wid = e.weaponId || defaultWeaponForOperator(id);
      if (wid && !seen.has(wid)) {
        seen.add(wid);
        out.push(wid);
      }
    }
    return out;
  });

  isWeaponOwned(weaponId: string): boolean {
    return isWeaponOwned(weaponId, this.weaponsSlice.current);
  }

  getWeaponProgress(
    weaponId: string,
    fallback?: { owned?: boolean; breakStage?: number; level?: number; graduated?: boolean },
  ): WeaponProgressEntry {
    return resolveWeaponProgress(weaponId, this.weaponsSlice.current, fallback);
  }

  resolveBuild(
    operatorId: OperatorId,
    graduatedWeaponIds?: readonly string[],
  ): ResolvedOperatorBuild {
    const entry = this.rosterSlice.current[operatorId];
    return resolveOperatorBuild(entry, this.weaponsSlice.current, graduatedWeaponIds);
  }

  readonly hasPersonalData = $derived(
    hasPersonalRosterData(this.rosterSlice.current, this.weaponsSlice.current),
  );

  toCombatRoster(
    graduatedWeaponIds?: readonly string[],
  ): Record<OperatorId, CombatRosterEntry> {
    return projectProfileToCombatRoster(
      this.rosterSlice.current,
      this.weaponsSlice.current,
      graduatedWeaponIds,
    );
  }

  toCombatWeapons(): Record<string, CombatWeaponEntry> {
    return projectWeaponsToCombatMap(this.weaponsSlice.current);
  }

  updateEntry(id: OperatorId, patch: Partial<OperatorProfileEntry>): TxId | null {
    return this.rosterSlice.update(
      (draft) => {
        draft[id] = sanitizeProfileEntry({ ...draft[id], ...patch, id });
        return draft;
      },
      describeOperatorPatch(id, patch),
    );
  }

  equipWeapon(
    operatorId: OperatorId,
    weaponId: string,
    opts?: { graduated?: boolean },
  ): TxId | null {
    const validId = sanitizeWeaponId(weaponId, operatorId);
    if (!validId) return null;
    const opName = OPERATOR_META[operatorId].name;
    const wpnName = weaponNameFor(validId);

    return appHistory.transaction({ label: `为「${opName}」装备「${wpnName}」` }, () => {
      this.rosterSlice.update((draft) => {
        draft[operatorId] = sanitizeProfileEntry({
          ...draft[operatorId],
          id: operatorId,
          owned: true,
          weaponId: validId,
        });
        return draft;
      });

      if (!isWeaponOwned(validId, this.weaponsSlice.current)) {
        this.weaponsSlice.update((draft) => {
          const existingWpn = draft[validId];
          draft[validId] = existingWpn
            ? sanitizeWeaponProgressEntry(validId, { ...existingWpn, owned: true })
            : resolveWeaponProgress(validId, draft, {
                owned: true,
                breakStage: 0,
                level: 1,
                graduated: opts?.graduated,
              });
          return draft;
        });
      }
    });
  }

  unequipWeapon(operatorId: OperatorId): TxId | null {
    const prev = this.rosterSlice.current[operatorId];
    if (!prev?.weaponId) return null;
    const opName = OPERATOR_META[operatorId].name;
    const wpnName = weaponNameFor(prev.weaponId);
    return this.rosterSlice.update(
      (draft) => {
        draft[operatorId] = sanitizeProfileEntry({
          ...draft[operatorId],
          id: operatorId,
          weaponId: "",
        });
        return draft;
      },
      { label: `卸下「${opName}」装备的「${wpnName}」` },
    );
  }

  setWeaponOwned(
    weaponId: string,
    owned: boolean,
    opts?: { graduated?: boolean },
  ): TxId | null {
    const validId = sanitizeWeaponId(weaponId);
    if (!validId) return null;
    const prevEntry = this.weaponsSlice.current[validId];
    const wasOwned = isWeaponOwned(validId, this.weaponsSlice.current);
    if (wasOwned === owned && (owned || !this.equippedByWeapon.has(validId))) {
      return null;
    }

    const wpnName = weaponNameFor(validId);
    return appHistory.transaction(
      { label: owned ? `标记持有武器「${wpnName}」` : `取消持有武器「${wpnName}」` },
      () => {
        if (owned || prevEntry) {
          this.weaponsSlice.update((draft) => {
            const cur = draft[validId];
            if (owned) {
              const next = cur
                ? sanitizeWeaponProgressEntry(validId, {
                    ...cur,
                    owned: true,
                    count: Math.max(1, cur.count || 1),
                  })
                : createDefaultWeaponProgress(validId, "fresh", opts?.graduated);
              draft[validId] = sanitizeWeaponProgressEntry(validId, {
                ...next,
                owned: true,
                count: Math.max(1, next.count || 1),
              });
            } else if (cur) {
              draft[validId] = sanitizeWeaponProgressEntry(validId, {
                ...cur,
                owned: false,
                count: 0,
              });
            }
            return draft;
          });
        }

        if (!owned) {
          this.rosterSlice.update((draft) => {
            for (const id of ALL_OPERATOR_IDS) {
              if (draft[id]?.weaponId === validId) {
                draft[id] = sanitizeProfileEntry({ ...draft[id], id, weaponId: "" });
              }
            }
            return draft;
          });
        }
      },
    );
  }

  updateWeaponProgress(
    weaponId: string,
    patch: Partial<Omit<WeaponProgressEntry, "weaponId">>,
    fallback?: { owned?: boolean; breakStage?: number; level?: number; graduated?: boolean },
  ): TxId | null {
    const validId = sanitizeWeaponId(weaponId);
    if (!validId) return null;
    return this.weaponsSlice.update(
      (draft) => {
        const base = resolveWeaponProgress(validId, draft, fallback);
        const nextOwned =
          patch.owned !== undefined
            ? patch.owned
            : patch.count !== undefined
              ? patch.count > 0
              : true;
        draft[validId] = sanitizeWeaponProgressEntry(validId, {
          ...base,
          ...patch,
          owned: nextOwned,
          ...(nextOwned && patch.count === undefined ? { count: Math.max(1, base.count || 1) } : {}),
        });
        return draft;
      },
      describeWeaponPatch(validId, patch),
    );
  }

  setWeaponCount(weaponId: string, count: number): TxId | null {
    const validId = sanitizeWeaponId(weaponId);
    if (!validId) return null;
    if (count <= 0) {
      return this.setWeaponOwned(validId, false);
    }
    return this.updateWeaponProgress(validId, {
      owned: true,
      count: clampInt(count, 1, 99, 1),
    });
  }

  setWeaponRanks(
    weaponId: string,
    ranks: readonly [number, number, number],
    fallback?: { owned?: boolean; breakStage?: number; level?: number; graduated?: boolean },
  ): TxId | null {
    const validId = sanitizeWeaponId(weaponId);
    if (!validId) return null;
    const wpnName = weaponNameFor(validId);

    return appHistory.transaction(
      {
        label: `调整「${wpnName}」基质与潜能`,
        mergeKey: `roster:weapon:${validId}:ranks`,
      },
      () => {
        const base = resolveWeaponProgress(validId, this.weaponsSlice.current, fallback);
        const sanitized = sanitizeWeaponProgressEntry(validId, {
          ...base,
          owned: true,
          ranks: [ranks[0], ranks[1], ranks[2]],
        });
        this.weaponsSlice.update((draft) => {
          draft[validId] = sanitized;
          return draft;
        });
        const isMaxRanks = isWeaponEssenceFlawless(
          sanitized.ranks,
          weaponSkillCountFor(validId),
        );
        for (const listener of weaponRanksSyncListeners) {
          listener(validId, isMaxRanks);
        }
      },
    );
  }

  syncGraduatedWeaponSilent(weaponId: string): void {
    const validId = sanitizeWeaponId(weaponId);
    if (!validId) return;
    this.weaponsSlice.setSilent((draft) => {
      const cur = draft[validId];
      const base = cur ?? createDefaultWeaponProgress(validId, "fresh", true);
      const updated = applyWeaponEssenceGraduation(base, true);
      if (
        cur &&
        updated.ranks[0] === cur.ranks[0] &&
        updated.ranks[1] === cur.ranks[1] &&
        updated.ranks[2] === cur.ranks[2]
      ) {
        return draft;
      }
      draft[validId] = updated;
      return draft;
    });
  }

  setWeaponEssenceGraduation(weaponId: string, graduated: boolean): TxId | null {
    const validId = sanitizeWeaponId(weaponId);
    if (!validId) return null;
    const existing = this.weaponsSlice.current[validId];
    if (!existing && !graduated) return null;
    const wpnName = weaponNameFor(validId);

    return this.weaponsSlice.update(
      (draft) => {
        const cur = draft[validId];
        if (!cur && !graduated) return draft;
        const base = cur ?? createDefaultWeaponProgress(validId, "fresh", graduated);
        const updated = applyWeaponEssenceGraduation(base, graduated);
        if (
          cur &&
          updated.ranks[0] === cur.ranks[0] &&
          updated.ranks[1] === cur.ranks[1] &&
          updated.ranks[2] === cur.ranks[2]
        ) {
          return draft;
        }
        draft[validId] = updated;
        return draft;
      },
      {
        label: graduated
          ? `同步「${wpnName}」基质毕业词条`
          : `取消「${wpnName}」基质毕业词条`,
      },
    );
  }

  saveFromCombatSlot(
    operatorId: OperatorId,
    payload: CombatSlotWritebackPayload,
  ): TxId | null {
    const opName = OPERATOR_META[operatorId].name;
    return appHistory.transaction({ label: `保存「${opName}」排轴练度到名册` }, () => {
      const validWpn = sanitizeWeaponId(payload.weaponId, operatorId);
      const { level, stage: elite } = clampStageAndLevel(
        payload.level,
        payload.elite,
        90,
        4,
      );

      this.rosterSlice.update((draft) => {
        const prev = draft[operatorId];
        const validEquips = payload.equipIds
          ? sanitizeEquipIds(payload.equipIds)
          : prev.equipIds;
        draft[operatorId] = sanitizeProfileEntry({
          ...prev,
          id: operatorId,
          owned: true,
          elite,
          level,
          potential: clampPotential(payload.potential, prev.potential),
          skills: clampSkillsForElite(payload.skillLevels, elite),
          ...(validWpn ? { weaponId: validWpn } : {}),
          ...(validEquips ? { equipIds: validEquips } : {}),
          equipForge: clampEquipForge(payload.equipForge, prev.equipForge),
        });
        return draft;
      });

      if (validWpn) {
        this.weaponsSlice.update((draft) => {
          const prevWpn = draft[validWpn];
          const wpnLvStage = clampStageAndLevel(
            payload.weaponLevel,
            prevWpn?.breakStage,
            90,
          );
          draft[validWpn] = sanitizeWeaponProgressEntry(validWpn, {
            weaponId: validWpn,
            owned: true,
            breakStage: wpnLvStage.stage,
            level: wpnLvStage.level,
            ranks: clampWeaponRanks(payload.weaponRanks, prevWpn?.ranks ?? [9, 9, 4]),
          });
          return draft;
        });
      }
    });
  }

  maxOperatorBuild(operatorId: OperatorId, shipOp?: CatalogOperator): TxId | null {
    const opName = OPERATOR_META[operatorId].name;
    return appHistory.transaction({ label: `满配「${opName}」练度与武器` }, () => {
      const prev = this.rosterSlice.current[operatorId];
      const wid = prev.weaponId || defaultWeaponForOperator(operatorId);
      const catOp =
        shipOp ?? (isShipCatalogLoaded() ? getShipCatalogOperator(operatorId) : undefined);

      this.rosterSlice.update((draft) => {
        const cur = draft[operatorId];
        draft[operatorId] = sanitizeProfileEntry({
          ...cur,
          id: operatorId,
          owned: true,
          elite: 4,
          level: 90,
          skills: [12, 12, 12, 12],
          weaponId: wid,
          equipForge: 3,
          ...(catOp ? { latestSpaceshipSkillNodes: maxSkillNodesFor(catOp, 4) } : {}),
        });
        return draft;
      });

      if (wid) {
        this.weaponsSlice.update((draft) => {
          const prevWpn = draft[wid];
          draft[wid] = sanitizeWeaponProgressEntry(wid, {
            weaponId: wid,
            owned: true,
            breakStage: 4,
            level: 90,
            ranks: prevWpn?.ranks ?? [9, 9, 4],
          });
          return draft;
        });
      }
    });
  }

  resetWeapons(): TxId | null {
    return appHistory.transaction({ label: "重置武器库" }, () => {
      this.weaponsSlice.update({});
      this.rosterSlice.update((draft) => {
        for (const id of ALL_OPERATOR_IDS) {
          if (draft[id]?.weaponId) {
            draft[id] = sanitizeProfileEntry({ ...draft[id], id, weaponId: "" });
          }
        }
        return draft;
      });
    });
  }

  toggleShipSkillNode(
    operatorId: OperatorId,
    skillId: string,
    shipOp?: CatalogOperator,
  ): TxId | null {
    const entry = this.rosterSlice.current[operatorId];
    const catOp =
      shipOp ?? (isShipCatalogLoaded() ? getShipCatalogOperator(operatorId) : undefined);
    if (!entry || !catOp) return null;
    const skill = catOp.skills.find((s) => s.skillId === skillId);
    if (!skill) return null;

    const current = new Set(
      entry.latestSpaceshipSkillNodes ?? maxSkillNodesFor(catOp, entry.elite),
    );
    if (current.has(skillId)) {
      current.delete(skillId);
    } else {
      for (const s of catOp.skills) {
        if (s.slot === skill.slot) current.delete(s.skillId);
      }
      current.add(skillId);
    }
    const nextElite = Math.max(entry.elite, skill.unlock);
    const opName = OPERATOR_META[operatorId].name;
    return this.rosterSlice.update(
      (draft) => {
        const cur = draft[operatorId];
        draft[operatorId] = sanitizeProfileEntry({
          ...cur,
          id: operatorId,
          elite: nextElite,
          level: Math.max(cur.level, ELITE_MIN_LEVEL[nextElite]),
          latestSpaceshipSkillNodes: [...current],
        });
        return draft;
      },
      { label: `切换「${opName}」基建技能` },
    );
  }

  replaceRoster(
    next: ProfileRosterMap,
    nextWeapons?: WeaponProgressMap,
    label = "替换干员名册",
  ): TxId | null {
    return appHistory.transaction({ label }, () => {
      this.rosterSlice.update(next);
      if (nextWeapons !== undefined) {
        this.weaponsSlice.update(nextWeapons);
      }
    });
  }

  applySolverEntries(
    entries: readonly RosterSolverEntry[],
    shipCatalog?: readonly CatalogOperator[],
  ): TxId | null {
    return this.rosterSlice.update(
      (draft) => mergeSolverEntriesIntoProfile(draft, entries, shipCatalog),
      { label: "更新排班名册" },
    );
  }

  /**
   * Dijiang-scoped max: marks all 35 ship-eligible operators owned at E4 with all
   * spaceship skill nodes unlocked WITHOUT overwriting combat skills, potentials, or weapons.
   */
  applyMaxedDijiang(shipCatalog: readonly CatalogOperator[]): TxId | null {
    return this.rosterSlice.update(
      (draft) => {
        for (const op of shipCatalog) {
          const prev = draft[op.id];
          draft[op.id] = sanitizeProfileEntry(
            {
              ...prev,
              id: op.id,
              owned: true,
              elite: 4,
              level: Math.max(prev?.level ?? 80, 80),
              latestSpaceshipSkillNodes: maxSkillNodesFor(op, 4),
            },
            { shipOperator: op },
          );
        }
        return draft;
      },
      { label: "满配帝江号干员" },
    );
  }

  applyMaxedAll(): TxId | null {
    return appHistory.transaction({ label: "全员满级满配" }, () => {
      this.rosterSlice.update(createDefaultProfileRoster("maxed"));
      this.weaponsSlice.update(createDefaultWeaponProgressMap("maxed"));
    });
  }

  applyFreshStart(): TxId | null {
    return appHistory.transaction({ label: "重置为初始名册" }, () => {
      this.rosterSlice.update(createDefaultProfileRoster("fresh"));
      this.weaponsSlice.update(createDefaultWeaponProgressMap("fresh"));
    });
  }
}

export const rosterStore = new RosterStore();
