import {
  getShipCatalogOperator,
  isShipCatalogLoaded,
  maxSkillNodesFor,
  type CatalogOperator,
} from "#lib/domains/dijiang/catalog";
import type { RosterSolverEntry } from "#lib/domains/dijiang/types";
import {
  ALL_OPERATOR_IDS,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import { ELITE_MIN_LEVEL } from "#lib/domains/operators/progression";
import {
  createDefaultProfileRoster,
  mergeSolverEntriesIntoProfile,
  sanitizeProfileEntry,
  sanitizeProfileRoster,
  type OperatorProfileEntry,
  type ProfileRosterMap,
} from "#lib/domains/roster/profile";
import { defaultWeaponForOperator } from "#lib/domains/weapons/catalog";
import { snapshotClone } from "#lib/utils/snapshot.svelte";
import { createPersistedSlice } from "#lib/utils/storage";

class RosterStore {
  private readonly slice = createPersistedSlice<ProfileRosterMap>({
    key: "efkit:roster",
    label: "干员名册",
    fallback: () => createDefaultProfileRoster("maxed"),
    sanitize: sanitizeProfileRoster,
  });

  get isMemoryFallback(): boolean {
    return this.slice.isMemoryFallback;
  }

  get lastPersistError(): unknown {
    return this.slice.lastPersistError;
  }

  clearLastPersistError(): void {
    this.slice.clearLastPersistError();
  }

  get roster(): ProfileRosterMap {
    return this.slice.current;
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

  readonly weaponIds = $derived.by((): string[] => {
    const seen = new Set<string>();
    const out: string[] = [];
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

  updateEntry(id: OperatorId, patch: Partial<OperatorProfileEntry>): void {
    const cur = snapshotClone(this.slice.current);
    const prev = cur[id];
    cur[id] = sanitizeProfileEntry({ ...prev, ...patch, id });
    this.slice.current = cur;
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

  replaceRoster(next: ProfileRosterMap): void {
    this.slice.current = sanitizeProfileRoster(next);
  }

  applySolverEntries(
    entries: readonly RosterSolverEntry[],
    shipCatalog?: readonly CatalogOperator[],
  ): void {
    const cur = snapshotClone(this.slice.current);
    this.slice.current = mergeSolverEntriesIntoProfile(cur, entries, shipCatalog);
  }

  applyMaxedAll(): void {
    this.slice.current = createDefaultProfileRoster("maxed");
  }

  applyFreshStart(): void {
    this.slice.current = createDefaultProfileRoster("fresh");
  }
}

export const rosterStore = new RosterStore();
