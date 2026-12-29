import type { CombatRosterEntry } from "#lib/domains/combat/types";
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
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import {
  clampEquipForge,
  clampPotential,
  clampSkillsForElite,
  clampStageAndLevel,
  clampWeaponRanks,
  ELITE_MIN_LEVEL,
  type EquipForgeLevel,
  type OperatorPotential,
} from "#lib/domains/operators/progression";
import {
  createDefaultProfileRoster,
  mergeSolverEntriesIntoProfile,
  projectProfileToCombatRoster,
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
  type WeaponProgressEntry,
  type WeaponProgressMap,
} from "#lib/domains/roster/weapons";
import { getWeaponsMeta, isWeaponsMetaLoaded } from "#lib/domains/weapons/catalog";
import { snapshotClone } from "#lib/utils/snapshot.svelte";
import { createPersistedSlice } from "#lib/utils/storage";

const HISTORY_CAPACITY = 40;

interface RosterHistorySnapshot {
  roster: ProfileRosterMap;
  weapons: WeaponProgressMap;
}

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

class RosterStore {
  private readonly slice = createPersistedSlice<ProfileRosterMap>({
    key: "efkit:roster",
    label: "干员名册",
    fallback: () => createDefaultProfileRoster("maxed"),
    sanitize: sanitizeProfileRoster,
  });

  private readonly weaponsSlice = createPersistedSlice<WeaponProgressMap>({
    key: "efkit:weapons",
    label: "武器练度",
    fallback: () => createDefaultWeaponProgressMap("maxed"),
    sanitize: sanitizeWeaponProgressMap,
  });

  private undoStack = $state.raw<RosterHistorySnapshot[]>([]);
  private redoStack = $state.raw<RosterHistorySnapshot[]>([]);

  constructor() {
    this.reconcileEquippedWeapons();
  }

  private reconcileEquippedWeapons(): void {
    const roster = this.slice.current;
    const weapons = this.weaponsSlice.current;
    let patch: WeaponProgressMap | null = null;
    for (const id of ALL_OPERATOR_IDS) {
      const entry = roster[id];
      if (!entry?.owned || !entry.weaponId) continue;
      const wid = entry.weaponId;
      if (weapons[wid] || patch?.[wid]) continue;
      if (!patch) patch = snapshotClone(weapons);
      patch[wid] = resolveWeaponProgress(wid, patch, {
        owned: true,
        breakStage: entry.elite,
        level: entry.level,
      });
    }
    if (patch) {
      this.weaponsSlice.current = patch;
    }
  }

  get isMemoryFallback(): boolean {
    return this.slice.isMemoryFallback || this.weaponsSlice.isMemoryFallback;
  }

  get lastPersistError(): unknown {
    return this.slice.lastPersistError ?? this.weaponsSlice.lastPersistError;
  }

  clearLastPersistError(): void {
    this.slice.clearLastPersistError();
    this.weaponsSlice.clearLastPersistError();
  }

  get roster(): ProfileRosterMap {
    return this.slice.current;
  }

  get weapons(): WeaponProgressMap {
    return this.weaponsSlice.current;
  }

  get canUndo(): boolean {
    return this.undoStack.length > 0;
  }

  get canRedo(): boolean {
    return this.redoStack.length > 0;
  }

  private pushUndoSnapshot(): void {
    const snap: RosterHistorySnapshot = {
      roster: snapshotClone(this.slice.current),
      weapons: snapshotClone(this.weaponsSlice.current),
    };
    const next = [...this.undoStack, snap];
    this.undoStack =
      next.length > HISTORY_CAPACITY ? next.slice(next.length - HISTORY_CAPACITY) : next;
    this.redoStack = [];
  }

  undo(): void {
    if (this.undoStack.length === 0) return;
    const prev = this.undoStack[this.undoStack.length - 1];
    this.undoStack = this.undoStack.slice(0, -1);
    this.redoStack = [
      ...this.redoStack,
      {
        roster: snapshotClone(this.slice.current),
        weapons: snapshotClone(this.weaponsSlice.current),
      },
    ];
    this.slice.current = sanitizeProfileRoster(prev.roster);
    this.weaponsSlice.current = sanitizeWeaponProgressMap(prev.weapons);
  }

  redo(): void {
    if (this.redoStack.length === 0) return;
    const next = this.redoStack[this.redoStack.length - 1];
    this.redoStack = this.redoStack.slice(0, -1);
    this.undoStack = [
      ...this.undoStack,
      {
        roster: snapshotClone(this.slice.current),
        weapons: snapshotClone(this.weaponsSlice.current),
      },
    ];
    this.slice.current = sanitizeProfileRoster(next.roster);
    this.weaponsSlice.current = sanitizeWeaponProgressMap(next.weapons);
  }

  readonly ownedCount = $derived.by((): number => {
    let count = 0;
    const map = this.slice.current;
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
    const roster = this.slice.current;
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
    const map = this.slice.current;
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
    const entry = this.slice.current[operatorId];
    return resolveOperatorBuild(entry, this.weaponsSlice.current, graduatedWeaponIds);
  }

  toCombatRoster(
    graduatedWeaponIds?: readonly string[],
  ): Record<OperatorId, CombatRosterEntry> {
    return projectProfileToCombatRoster(
      this.slice.current,
      this.weaponsSlice.current,
      graduatedWeaponIds,
    );
  }

  updateEntry(id: OperatorId, patch: Partial<OperatorProfileEntry>): void {
    this.pushUndoSnapshot();
    const cur = snapshotClone(this.slice.current);
    const prev = cur[id];
    cur[id] = sanitizeProfileEntry({ ...prev, ...patch, id });
    this.slice.current = cur;
  }

  equipWeapon(
    operatorId: OperatorId,
    weaponId: string,
    opts?: { graduated?: boolean },
  ): void {
    const validId = sanitizeWeaponId(weaponId, operatorId);
    if (!validId) return;
    this.pushUndoSnapshot();
    const curRoster = snapshotClone(this.slice.current);
    const prev = curRoster[operatorId];
    curRoster[operatorId] = sanitizeProfileEntry({ ...prev, id: operatorId, weaponId: validId });
    this.slice.current = curRoster;

    const existingWpn = this.weaponsSlice.current[validId];
    if (!isWeaponOwned(validId, this.weaponsSlice.current)) {
      const curWeapons = snapshotClone(this.weaponsSlice.current);
      curWeapons[validId] = existingWpn
        ? sanitizeWeaponProgressEntry(validId, { ...existingWpn, owned: true })
        : resolveWeaponProgress(validId, curWeapons, {
            owned: true,
            breakStage: 0,
            level: 1,
            graduated: opts?.graduated,
          });
      this.weaponsSlice.current = curWeapons;
    }
  }

  unequipWeapon(operatorId: OperatorId): void {
    const prev = this.slice.current[operatorId];
    if (!prev?.weaponId) return;
    this.pushUndoSnapshot();
    const curRoster = snapshotClone(this.slice.current);
    curRoster[operatorId] = sanitizeProfileEntry({ ...prev, id: operatorId, weaponId: "" });
    this.slice.current = curRoster;
  }

  setWeaponOwned(
    weaponId: string,
    owned: boolean,
    opts?: { graduated?: boolean },
  ): void {
    const validId = sanitizeWeaponId(weaponId);
    if (!validId) return;
    const prevEntry = this.weaponsSlice.current[validId];
    const wasOwned = isWeaponOwned(validId, this.weaponsSlice.current);
    if (wasOwned === owned && (owned || !this.equippedByWeapon.has(validId))) return;

    this.pushUndoSnapshot();
    const curWeapons = snapshotClone(this.weaponsSlice.current);
    if (owned) {
      curWeapons[validId] = prevEntry
        ? sanitizeWeaponProgressEntry(validId, { ...prevEntry, owned: true })
        : createDefaultWeaponProgress(validId, "fresh", opts?.graduated);
      curWeapons[validId] = sanitizeWeaponProgressEntry(validId, {
        ...curWeapons[validId],
        owned: true,
      });
    } else if (prevEntry) {
      curWeapons[validId] = sanitizeWeaponProgressEntry(validId, {
        ...prevEntry,
        owned: false,
      });
    }
    this.weaponsSlice.current = curWeapons;

    if (!owned) {
      const curRoster = snapshotClone(this.slice.current);
      let rosterChanged = false;
      for (const id of ALL_OPERATOR_IDS) {
        if (curRoster[id]?.weaponId === validId) {
          curRoster[id] = sanitizeProfileEntry({ ...curRoster[id], id, weaponId: "" });
          rosterChanged = true;
        }
      }
      if (rosterChanged) {
        this.slice.current = curRoster;
      }
    }
  }

  updateWeaponProgress(
    weaponId: string,
    patch: Partial<Omit<WeaponProgressEntry, "weaponId">>,
    fallback?: { owned?: boolean; breakStage?: number; level?: number; graduated?: boolean },
  ): void {
    const validId = sanitizeWeaponId(weaponId);
    if (!validId) return;
    this.pushUndoSnapshot();
    const curWeapons = snapshotClone(this.weaponsSlice.current);
    const base = resolveWeaponProgress(validId, curWeapons, fallback);
    curWeapons[validId] = sanitizeWeaponProgressEntry(validId, {
      ...base,
      owned: patch.owned ?? true,
      ...patch,
    });
    this.weaponsSlice.current = curWeapons;
  }

  setWeaponEssenceGraduation(weaponId: string, graduated: boolean): void {
    const validId = sanitizeWeaponId(weaponId);
    if (!validId) return;
    const curWeapons = snapshotClone(this.weaponsSlice.current);
    const existing = curWeapons[validId];
    if (!existing && !graduated) return;
    const base = existing ?? createDefaultWeaponProgress(validId, "fresh", graduated);
    const updated = applyWeaponEssenceGraduation(base, graduated);
    if (
      existing &&
      updated.ranks[0] === existing.ranks[0] &&
      updated.ranks[1] === existing.ranks[1] &&
      updated.ranks[2] === existing.ranks[2]
    ) {
      return;
    }
    curWeapons[validId] = updated;
    this.weaponsSlice.current = curWeapons;
  }

  saveFromCombatSlot(
    operatorId: OperatorId,
    payload: CombatSlotWritebackPayload,
  ): void {
    this.pushUndoSnapshot();
    const curRoster = snapshotClone(this.slice.current);
    const prev = curRoster[operatorId];
    const { level, stage: elite } = clampStageAndLevel(payload.level, payload.elite, 90, 4);
    const validWpn = sanitizeWeaponId(payload.weaponId, operatorId);
    const validEquips = payload.equipIds ? sanitizeEquipIds(payload.equipIds) : prev.equipIds;

    curRoster[operatorId] = sanitizeProfileEntry({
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
    this.slice.current = curRoster;

    if (validWpn) {
      const curWeapons = snapshotClone(this.weaponsSlice.current);
      const prevWpn = curWeapons[validWpn];
      const wpnLvStage = clampStageAndLevel(
        payload.weaponLevel,
        prevWpn?.breakStage,
        90,
      );
      curWeapons[validWpn] = sanitizeWeaponProgressEntry(validWpn, {
        weaponId: validWpn,
        owned: true,
        breakStage: wpnLvStage.stage,
        level: wpnLvStage.level,
        ranks: clampWeaponRanks(payload.weaponRanks, prevWpn?.ranks ?? [9, 9, 4]),
      });
      this.weaponsSlice.current = curWeapons;
    }
  }

  maxOperatorBuild(operatorId: OperatorId, shipOp?: CatalogOperator): void {
    this.pushUndoSnapshot();
    const curRoster = snapshotClone(this.slice.current);
    const prev = curRoster[operatorId];
    const wid = prev.weaponId || defaultWeaponForOperator(operatorId);
    const catOp =
      shipOp ?? (isShipCatalogLoaded() ? getShipCatalogOperator(operatorId) : undefined);

    curRoster[operatorId] = sanitizeProfileEntry({
      ...prev,
      id: operatorId,
      owned: true,
      elite: 4,
      level: 90,
      skills: [12, 12, 12, 12],
      weaponId: wid,
      equipForge: 3,
      ...(catOp ? { latestSpaceshipSkillNodes: maxSkillNodesFor(catOp, 4) } : {}),
    });
    this.slice.current = curRoster;

    if (wid) {
      const curWeapons = snapshotClone(this.weaponsSlice.current);
      const prevWpn = curWeapons[wid];
      curWeapons[wid] = sanitizeWeaponProgressEntry(wid, {
        weaponId: wid,
        owned: true,
        breakStage: 4,
        level: 90,
        ranks: prevWpn?.ranks ?? [9, 9, 4],
      });
      this.weaponsSlice.current = curWeapons;
    }
  }

  maxAllWeapons(): void {
    this.pushUndoSnapshot();
    const curWeapons = snapshotClone(this.weaponsSlice.current);
    const targetIds = new Set<string>(this.ownedWeaponIds);
    for (const opId of ALL_OPERATOR_IDS) {
      const wid = defaultWeaponForOperator(opId);
      if (wid) targetIds.add(wid);
    }
    if (isWeaponsMetaLoaded()) {
      for (const w of Object.values(getWeaponsMeta().weapons)) {
        if (w.signatureFor.length > 0) targetIds.add(w.id);
      }
    }
    for (const wid of targetIds) {
      const prev = curWeapons[wid];
      curWeapons[wid] = sanitizeWeaponProgressEntry(wid, {
        weaponId: wid,
        owned: true,
        breakStage: 4,
        level: 90,
        ranks: prev?.ranks ?? createDefaultWeaponProgress(wid, "maxed").ranks,
      });
    }
    this.weaponsSlice.current = curWeapons;
  }

  resetWeapons(): void {
    this.pushUndoSnapshot();
    this.weaponsSlice.current = {};
    const curRoster = snapshotClone(this.slice.current);
    let rosterChanged = false;
    for (const id of ALL_OPERATOR_IDS) {
      if (curRoster[id]?.weaponId) {
        curRoster[id] = sanitizeProfileEntry({ ...curRoster[id], id, weaponId: "" });
        rosterChanged = true;
      }
    }
    if (rosterChanged) {
      this.slice.current = curRoster;
    }
  }

  toggleShipSkillNode(
    operatorId: OperatorId,
    skillId: string,
    shipOp?: CatalogOperator,
  ): void {
    const entry = this.slice.current[operatorId];
    const catOp =
      shipOp ?? (isShipCatalogLoaded() ? getShipCatalogOperator(operatorId) : undefined);
    if (!entry || !catOp) return;
    const skill = catOp.skills.find((s) => s.skillId === skillId);
    if (!skill) return;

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
    this.updateEntry(operatorId, {
      elite: nextElite,
      level: Math.max(entry.level, ELITE_MIN_LEVEL[nextElite]),
      latestSpaceshipSkillNodes: [...current],
    });
  }

  restoreEntry(id: OperatorId, exact: OperatorProfileEntry): void {
    const cur = snapshotClone(this.slice.current);
    cur[id] = sanitizeProfileEntry({ ...exact, id });
    this.slice.current = cur;
  }

  restoreWeapon(weaponId: string, exact: WeaponProgressEntry | undefined): void {
    const cur = snapshotClone(this.weaponsSlice.current);
    if (!exact) {
      delete cur[weaponId];
    } else {
      cur[weaponId] = sanitizeWeaponProgressEntry(weaponId, exact);
    }
    this.weaponsSlice.current = cur;
  }

  replaceRoster(
    next: ProfileRosterMap,
    nextWeapons?: WeaponProgressMap,
    opts?: { recordHistory?: boolean },
  ): void {
    if (opts?.recordHistory) {
      this.pushUndoSnapshot();
    } else {
      this.undoStack = [];
      this.redoStack = [];
    }
    this.slice.current = sanitizeProfileRoster(next);
    if (nextWeapons !== undefined) {
      this.weaponsSlice.current = sanitizeWeaponProgressMap(nextWeapons);
    }
  }

  applySolverEntries(
    entries: readonly RosterSolverEntry[],
    shipCatalog?: readonly CatalogOperator[],
  ): void {
    this.pushUndoSnapshot();
    const cur = snapshotClone(this.slice.current);
    this.slice.current = mergeSolverEntriesIntoProfile(cur, entries, shipCatalog);
  }

  /**
   * Dijiang-scoped max: marks all 35 ship-eligible operators owned at E4 with all
   * spaceship skill nodes unlocked WITHOUT overwriting combat skills, potentials, or weapons.
   */
  applyMaxedDijiang(shipCatalog: readonly CatalogOperator[]): void {
    this.pushUndoSnapshot();
    const cur = snapshotClone(this.slice.current);
    for (const op of shipCatalog) {
      const prev = cur[op.id];
      cur[op.id] = sanitizeProfileEntry(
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
    this.slice.current = cur;
  }

  applyMaxedAll(): void {
    this.pushUndoSnapshot();
    this.slice.current = createDefaultProfileRoster("maxed");
    this.weaponsSlice.current = createDefaultWeaponProgressMap("maxed");
  }

  applyFreshStart(): void {
    this.pushUndoSnapshot();
    this.slice.current = createDefaultProfileRoster("fresh");
    this.weaponsSlice.current = createDefaultWeaponProgressMap("fresh");
  }
}

export const rosterStore = new RosterStore();
