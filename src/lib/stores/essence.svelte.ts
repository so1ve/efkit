import {
  defaultEssenceState,
  getEssenceCatalog,
  getEssenceWeapon,
  hasEssenceWeapon,
  isEssenceCatalogLoaded,
  sanitizeEssenceState,
  type EssencePlannerState,
} from "#lib/domains/essence/catalog";
import { isWeaponsMetaLoaded } from "#lib/domains/weapons/catalog";
import { createReversibleSlice } from "#lib/utils/history.svelte";
import { appHistory, toastWithUndo, type TxId } from "./history.svelte";
import { onWeaponRanksSync, rosterStore } from "./roster.svelte";

class EssenceStore {
  private readonly slice = createReversibleSlice<EssencePlannerState>(appHistory, {
    key: "efkit:essence",
    label: "基质刷取",
    fallback: () => defaultEssenceState(),
    sanitize: sanitizeEssenceState,
  });

  readonly pendingCount = $derived.by(() => {
    const grad = new Set(this.slice.current.graduatedWeaponIds);
    let count = 0;
    for (const id of this.slice.current.selectedWeaponIds) {
      if (!grad.has(id)) count++;
    }
    return count;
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

  get state(): EssencePlannerState {
    return this.slice.current;
  }

  get selectedWeaponIds(): readonly string[] {
    return this.slice.current.selectedWeaponIds;
  }

  get graduatedWeaponIds(): readonly string[] {
    return this.slice.current.graduatedWeaponIds;
  }

  get mode(): "engrave" | "raw" {
    return this.slice.current.mode;
  }

  private weaponLabel(weaponId: string): string {
    if (isEssenceCatalogLoaded()) {
      return getEssenceWeapon(getEssenceCatalog(), weaponId)?.name ?? weaponId;
    }
    return weaponId;
  }

  reconcileWithCatalog(): void {
    if (!isEssenceCatalogLoaded()) return;
    this.slice.setSilent((draft) => sanitizeEssenceState(draft));
    if (isWeaponsMetaLoaded()) {
      for (const wid of this.slice.current.graduatedWeaponIds) {
        rosterStore.syncGraduatedWeaponSilent(wid);
      }
    }
  }

  ensureInitialized(fallbackCandidates: readonly string[]): void {
    this.reconcileWithCatalog();
    if (this.slice.current.initialized) return;
    const seed = defaultEssenceState(fallbackCandidates).selectedWeaponIds;
    this.slice.setSilent((draft) => ({
      ...draft,
      selectedWeaponIds: seed,
      initialized: true,
    }));
  }

  setMode(mode: "engrave" | "raw"): TxId | null {
    return this.slice.update((draft) => ({ ...draft, mode }), {
      label: mode === "engrave" ? "切换基质刻写模式" : "切换基质原生模式",
    });
  }

  /**
   * Mirrors an already-applied weapon-ranks edit into `graduatedWeaponIds`
   * without calling back into `rosterStore`.
   */
  syncGraduationFromRanks(weaponId: string, graduated: boolean): void {
    if (isEssenceCatalogLoaded() && !hasEssenceWeapon(getEssenceCatalog(), weaponId)) {
      return;
    }
    const wasGrad = this.slice.current.graduatedWeaponIds.includes(weaponId);
    if (wasGrad === graduated) return;
    const label = this.weaponLabel(weaponId);
    const txLabel = graduated
      ? `标记「${label}」基质已毕业`
      : `取消「${label}」基质毕业标记`;
    this.slice.update(
      (draft) => ({
        ...draft,
        graduatedWeaponIds: graduated
          ? [...draft.graduatedWeaponIds, weaponId]
          : draft.graduatedWeaponIds.filter((id) => id !== weaponId),
      }),
      { label: txLabel },
    );
  }

  setGraduated(weaponId: string, graduated: boolean): TxId | null {
    const weapon = isEssenceCatalogLoaded()
      ? getEssenceWeapon(getEssenceCatalog(), weaponId)
      : undefined;
    if (isEssenceCatalogLoaded() && !weapon) {
      return null;
    }
    const label = this.weaponLabel(weaponId);
    const txLabel = graduated
      ? `标记「${label}」基质已毕业`
      : `取消「${label}」基质毕业标记`;

    return appHistory.transaction({ label: txLabel }, () => {
      this.syncGraduationFromRanks(weaponId, graduated);
      if (!weapon?.foresight) {
        rosterStore.setWeaponEssenceGraduation(weaponId, graduated);
      }
    });
  }

  toggleGraduated(weaponId: string): TxId | null {
    if (isEssenceCatalogLoaded() && !hasEssenceWeapon(getEssenceCatalog(), weaponId)) {
      return null;
    }
    const nextGrad = !this.slice.current.graduatedWeaponIds.includes(weaponId);
    const txId = this.setGraduated(weaponId, nextGrad);
    const label = this.weaponLabel(weaponId);
    toastWithUndo(
      nextGrad ? `已将「${label}」标为基质已毕业` : `已取消「${label}」基质毕业标记`,
      txId,
      "success",
    );
    return txId;
  }

  ensureSelected(weaponId: string): TxId | null {
    if (isEssenceCatalogLoaded() && !hasEssenceWeapon(getEssenceCatalog(), weaponId)) {
      return null;
    }
    if (
      this.slice.current.initialized &&
      this.slice.current.selectedWeaponIds.includes(weaponId)
    ) {
      return null;
    }
    const label = this.weaponLabel(weaponId);
    return this.slice.update(
      (draft) => {
        const base = draft.initialized ? draft.selectedWeaponIds : [];
        const next = base.includes(weaponId) ? base : [weaponId, ...base];
        return {
          ...draft,
          selectedWeaponIds: next,
          initialized: true,
        };
      },
      { label: `将「${label}」并入基质刷取` },
    );
  }

  toggleSelected(weaponId: string): TxId | null {
    if (isEssenceCatalogLoaded() && !hasEssenceWeapon(getEssenceCatalog(), weaponId)) {
      return null;
    }
    const wasInList =
      this.slice.current.initialized &&
      this.slice.current.selectedWeaponIds.includes(weaponId);
    const label = this.weaponLabel(weaponId);
    const txId = this.slice.update(
      (draft) => {
        const base = draft.initialized ? draft.selectedWeaponIds : [];
        return {
          ...draft,
          selectedWeaponIds: wasInList
            ? base.filter((id) => id !== weaponId)
            : [weaponId, ...base.filter((id) => id !== weaponId)],
          initialized: true,
        };
      },
      {
        label: wasInList
          ? `将「${label}」移出基质刷取`
          : `将「${label}」并入基质刷取`,
      },
    );
    if (txId !== null) {
      toastWithUndo(
        wasInList ? `已将「${label}」移出基质刷取` : `已将「${label}」并入基质刷取`,
        txId,
        "info",
      );
    }
    return txId;
  }

  mergeWeapons(weaponIds: readonly string[]): TxId | null {
    const base = this.slice.current.initialized
      ? this.slice.current.selectedWeaponIds
      : [];
    const catalog = isEssenceCatalogLoaded() ? getEssenceCatalog() : null;
    const missing = [...new Set(weaponIds)].filter(
      (id) => (!catalog || hasEssenceWeapon(catalog, id)) && !base.includes(id),
    );
    if (missing.length === 0) return null;
    const txId = this.slice.update(
      (draft) => ({
        ...draft,
        selectedWeaponIds: [
          ...missing,
          ...(draft.initialized ? draft.selectedWeaponIds : []),
        ],
        initialized: true,
      }),
      { label: `并入 ${missing.length} 把武器到基质刷取` },
    );
    if (txId !== null) {
      toastWithUndo(`已将 ${missing.length} 把武器并入基质刷取清单`, txId, "success");
    }
    return txId;
  }

  reorderSelected(nextIds: string[]): TxId | null {
    return this.slice.update(
      (draft) => ({ ...draft, selectedWeaponIds: nextIds, initialized: true }),
      { label: "调整基质刷取顺序" },
    );
  }

  clearSelected(): TxId | null {
    return this.slice.update(
      (draft) => ({ ...draft, selectedWeaponIds: [], initialized: true }),
      { label: "清空基质刷取清单" },
    );
  }

  replaceState(
    next: EssencePlannerState,
    label = "替换基质刷取配置",
  ): TxId | null {
    return this.slice.update(next, { label });
  }
}

export const essenceStore = new EssenceStore();

onWeaponRanksSync((weaponId, isFlawless) => {
  essenceStore.syncGraduationFromRanks(weaponId, isFlawless);
});
