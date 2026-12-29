import { toast } from "svelte-sonner";
import {
  defaultEssenceState,
  getEssenceCatalog,
  getEssenceWeapon,
  hasEssenceWeapon,
  isEssenceCatalogLoaded,
  sanitizeEssenceState,
  type EssencePlannerState,
} from "#lib/domains/essence/catalog";
import { snapshotClone } from "#lib/utils/snapshot.svelte";
import { createPersistedSlice } from "#lib/utils/storage";
import { rosterStore } from "./roster.svelte";

class EssenceStore {
  private readonly persisted = createPersistedSlice<EssencePlannerState>({
    key: "efkit:essence",
    label: "基质刷取",
    fallback: () => defaultEssenceState(),
    sanitize: sanitizeEssenceState,
  });

  readonly pendingCount = $derived.by(() => {
    const grad = new Set(this.persisted.current.graduatedWeaponIds);
    let count = 0;
    for (const id of this.persisted.current.selectedWeaponIds) {
      if (!grad.has(id)) count++;
    }
    return count;
  });

  get isMemoryFallback(): boolean {
    return this.persisted.isMemoryFallback;
  }

  get lastPersistError(): unknown {
    return this.persisted.lastPersistError;
  }

  clearLastPersistError(): void {
    this.persisted.clearLastPersistError();
  }

  get state(): EssencePlannerState {
    return this.persisted.current;
  }

  get selectedWeaponIds(): readonly string[] {
    return this.persisted.current.selectedWeaponIds;
  }

  get graduatedWeaponIds(): readonly string[] {
    return this.persisted.current.graduatedWeaponIds;
  }

  get mode(): "engrave" | "raw" {
    return this.persisted.current.mode;
  }

  private mutate(updater: (prev: EssencePlannerState) => EssencePlannerState): void {
    const prev = snapshotClone(this.persisted.current);
    this.persisted.current = sanitizeEssenceState(updater(prev));
  }

  private weaponLabel(weaponId: string): string {
    if (isEssenceCatalogLoaded()) {
      return getEssenceWeapon(getEssenceCatalog(), weaponId)?.name ?? weaponId;
    }
    return weaponId;
  }

  reconcileWithCatalog(): void {
    if (!isEssenceCatalogLoaded()) return;
    const prev = snapshotClone(this.persisted.current);
    const clean = sanitizeEssenceState(prev);
    const sameSelected =
      clean.selectedWeaponIds.length === prev.selectedWeaponIds.length &&
      clean.selectedWeaponIds.every((id, i) => id === prev.selectedWeaponIds[i]);
    const sameGraduated =
      clean.graduatedWeaponIds.length === prev.graduatedWeaponIds.length &&
      clean.graduatedWeaponIds.every((id, i) => id === prev.graduatedWeaponIds[i]);
    if (!sameSelected || !sameGraduated) {
      this.persisted.current = clean;
    }
  }

  ensureInitialized(fallbackCandidates: readonly string[]): void {
    this.reconcileWithCatalog();
    if (this.persisted.current.initialized) return;
    const seed = defaultEssenceState(fallbackCandidates).selectedWeaponIds;
    this.mutate((prev) => ({
      ...prev,
      selectedWeaponIds: seed,
      initialized: true,
    }));
  }

  setMode(mode: "engrave" | "raw"): void {
    this.mutate((prev) => ({ ...prev, mode }));
  }

  setGraduated(weaponId: string, graduated: boolean, syncRoster = false): void {
    const weapon = isEssenceCatalogLoaded()
      ? getEssenceWeapon(getEssenceCatalog(), weaponId)
      : undefined;
    if (isEssenceCatalogLoaded() && !weapon) {
      return;
    }
    const wasGrad = this.persisted.current.graduatedWeaponIds.includes(weaponId);
    if (wasGrad !== graduated) {
      this.mutate((prev) => ({
        ...prev,
        graduatedWeaponIds: graduated
          ? [...prev.graduatedWeaponIds, weaponId]
          : prev.graduatedWeaponIds.filter((id) => id !== weaponId),
      }));
    }
    if (syncRoster && !weapon?.foresight) {
      rosterStore.setWeaponEssenceGraduation(weaponId, graduated);
    }
  }

  toggleGraduated(weaponId: string): boolean {
    if (isEssenceCatalogLoaded() && !hasEssenceWeapon(getEssenceCatalog(), weaponId)) {
      return false;
    }
    const nextGrad = !this.persisted.current.graduatedWeaponIds.includes(weaponId);
    this.setGraduated(weaponId, nextGrad, true);
    const label = this.weaponLabel(weaponId);
    toast.success(nextGrad ? `已将「${label}」标为基质已毕业` : `已取消「${label}」基质毕业标记`);
    return nextGrad;
  }

  ensureSelected(weaponId: string): void {
    if (isEssenceCatalogLoaded() && !hasEssenceWeapon(getEssenceCatalog(), weaponId)) return;
    if (this.persisted.current.initialized && this.persisted.current.selectedWeaponIds.includes(weaponId)) {
      return;
    }
    this.mutate((prev) => {
      const base = prev.initialized ? prev.selectedWeaponIds : [];
      const next = base.includes(weaponId) ? base : [weaponId, ...base];
      return {
        ...prev,
        selectedWeaponIds: next,
        initialized: true,
      };
    });
  }

  toggleSelected(weaponId: string): boolean {
    if (isEssenceCatalogLoaded() && !hasEssenceWeapon(getEssenceCatalog(), weaponId)) {
      return false;
    }
    const wasInList =
      this.persisted.current.initialized &&
      this.persisted.current.selectedWeaponIds.includes(weaponId);
    this.mutate((prev) => {
      const base = prev.initialized ? prev.selectedWeaponIds : [];
      return {
        ...prev,
        selectedWeaponIds: wasInList
          ? base.filter((id) => id !== weaponId)
          : [weaponId, ...base.filter((id) => id !== weaponId)],
        initialized: true,
      };
    });
    const label = this.weaponLabel(weaponId);
    toast.info(wasInList ? `已将「${label}」移出基质刷取` : `已将「${label}」并入基质刷取`);
    return !wasInList;
  }

  mergeWeapons(weaponIds: readonly string[]): number {
    const base = this.persisted.current.initialized
      ? this.persisted.current.selectedWeaponIds
      : [];
    const catalog = isEssenceCatalogLoaded() ? getEssenceCatalog() : null;
    const missing = [...new Set(weaponIds)].filter(
      (id) => (!catalog || hasEssenceWeapon(catalog, id)) && !base.includes(id),
    );
    if (missing.length === 0) return 0;
    this.mutate((prev) => ({
      ...prev,
      selectedWeaponIds: [...missing, ...(prev.initialized ? prev.selectedWeaponIds : [])],
      initialized: true,
    }));
    toast.success(`已将 ${missing.length} 把武器并入基质刷取清单`);
    return missing.length;
  }

  reorderSelected(nextIds: string[]): void {
    this.mutate((prev) => ({ ...prev, selectedWeaponIds: nextIds, initialized: true }));
  }

  clearSelected(): void {
    this.mutate((prev) => ({ ...prev, selectedWeaponIds: [], initialized: true }));
  }

  replaceState(next: EssencePlannerState): void {
    this.persisted.current = sanitizeEssenceState(next);
  }
}

export const essenceStore = new EssenceStore();
