import { snapshotClone } from "#lib/utils/snapshot.svelte";
import { PersistedState } from "runed";
import {
  ALL_OPERATOR_IDS,
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import type { CatalogOperator } from "#lib/domains/dijiang/catalog";
import type { RosterSolverEntry } from "#lib/domains/dijiang/types";
import {
  createDefaultProfileRoster,
  mergeSolverEntriesIntoProfile,
  sanitizeProfileEntry,
  sanitizeProfileRoster,
  type OperatorProfileEntry,
  type ProfileRosterMap,
} from "#lib/domains/roster/profile";
import { createMemoizedJsonSerializer } from "#lib/utils/storage";

class RosterStore {
  private readonly persisted = new PersistedState<ProfileRosterMap>(
    "efkit:roster",
    createDefaultProfileRoster("maxed"),
    {
      serializer: createMemoizedJsonSerializer<ProfileRosterMap>({
        label: "干员名册",
        fallback: () => createDefaultProfileRoster("maxed"),
        sanitize: sanitizeProfileRoster,
      }),
    },
  );

  get roster(): ProfileRosterMap {
    return this.persisted.current;
  }

  get ownedCount(): number {
    let count = 0;
    const map = this.persisted.current;
    for (const id of ALL_OPERATOR_IDS) {
      if (map[id]?.owned) count += 1;
    }
    return count;
  }

  get totalCount(): number {
    return ALL_OPERATOR_IDS.length;
  }

  get weaponIds(): string[] {
    const out: string[] = [];
    const map = this.persisted.current;
    for (const id of ALL_OPERATOR_IDS) {
      const e = map[id];
      if (e?.owned && e.weaponId) out.push(e.weaponId);
    }
    return out;
  }

  getEntry(idOrName: string | null | undefined): OperatorProfileEntry | undefined {
    const id = resolveOperatorId(idOrName);
    return id ? this.persisted.current[id] : undefined;
  }

  isOwned(idOrName: string | null | undefined): boolean {
    return Boolean(this.getEntry(idOrName)?.owned);
  }

  updateEntry(id: OperatorId, patch: Partial<OperatorProfileEntry>): void {
    const cur = snapshotClone(this.persisted.current);
    const prev = cur[id];
    cur[id] = sanitizeProfileEntry({ ...prev, ...patch, id });
    this.persisted.current = cur;
  }

  replaceRoster(next: ProfileRosterMap): void {
    this.persisted.current = sanitizeProfileRoster(next);
  }

  applySolverEntries(entries: readonly RosterSolverEntry[], shipCatalog?: readonly CatalogOperator[]): void {
    const cur = snapshotClone(this.persisted.current);
    this.persisted.current = mergeSolverEntriesIntoProfile(cur, entries, shipCatalog);
  }

  applyMaxedAll(): void {
    this.persisted.current = createDefaultProfileRoster("maxed");
  }

  applyFreshStart(): void {
    this.persisted.current = createDefaultProfileRoster("fresh");
  }
}

export const rosterStore = new RosterStore();
