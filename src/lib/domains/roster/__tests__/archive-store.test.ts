import { describe, expect, it, vi } from "vitest";
import { buildEfkitArchive, parseImportedArchive } from "#lib/domains/archive";
import { createDefaultCombatState } from "#lib/domains/combat/state";
import { defaultDijiangConfig } from "#lib/domains/dijiang/config";
import { defaultEssenceState } from "#lib/domains/essence/catalog";
import { OPERATOR_ID } from "#lib/domains/operators/operators.gen";
import { defaultPlannerState } from "#lib/domains/planner/goal";
import {
  createDefaultProfileRoster,
  projectProfileToCombatRoster,
} from "#lib/domains/roster/profile";
import { createDefaultWeaponProgressMap } from "#lib/domains/roster/weapons";

vi.mock("$app/env", () => ({ browser: true }));
vi.mock("svelte-sonner", () => ({
  toast: {
    info: vi.fn(),
    success: vi.fn(),
    warning: vi.fn(),
    error: vi.fn(),
  },
}));
vi.mock("#lib/wasm-hmr", () => ({ registerWasmHotReload: vi.fn() }));
vi.mock("#lib/domains/combat/combat-worker-client", () => ({}));
vi.mock("#lib/domains/dijiang/dijiang.worker?worker", () => ({
  default: class MockWorker {
    addEventListener() {}
    postMessage() {}
    terminate() {}
  },
}));

describe("archive persistence rollback, atomic history undo/redo, and SecurityError fallback", () => {
  it("A-P0-1: rolls back all 6 stores atomically when localStorage throws QuotaExceededError on import without polluting appHistory", async () => {
    vi.resetModules();
    const backing = new Map<string, string>();
    let failInventoryWrite = false;

    const localStorage: Storage = {
      get length() {
        return backing.size;
      },
      clear: () => backing.clear(),
      getItem: (key) => backing.get(key) ?? null,
      key: (idx) => [...backing.keys()][idx] ?? null,
      removeItem: (key) => {
        backing.delete(key);
      },
      setItem: (key, val) => {
        if (failInventoryWrite && key === "efkit:inventory") {
          const err = new Error("QuotaExceededError");
          err.name = "QuotaExceededError";
          throw err;
        }
        backing.set(key, val);
      },
    };

    vi.stubGlobal("window", {
      localStorage,
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
    });

    const { captureCurrentSnapshot, commitSnapshotAtomically } = await import(
      "#lib/stores/archive-actions"
    );
    const { appHistory } = await import("#lib/stores/history.svelte");
    const { inventoryStore } = await import("#lib/stores/inventory.svelte");
    const { plannerStore } = await import("#lib/stores/planner.svelte");
    const { rosterStore } = await import("#lib/stores/roster.svelte");
    const { dijiangStore } = await import("#lib/stores/dijiang.svelte");
    const { essenceStore } = await import("#lib/stores/essence.svelte");
    const { combatStore } = await import("#lib/stores/combat.svelte");

    // Seed initial baseline state across stores
    const baseRoster = createDefaultProfileRoster("maxed");
    const baseWeapons = createDefaultWeaponProgressMap("maxed");
    rosterStore.replaceRoster(baseRoster, baseWeapons);
    inventoryStore.replaceAll({ item_gold: 42.5 });
    plannerStore.replaceState({ ...defaultPlannerState(), dailySanity: 200 });
    dijiangStore.updateConfig({ ...defaultDijiangConfig(), assist: false });
    essenceStore.replaceState(defaultEssenceState(["wpn_sword_0006"]));
    combatStore.replaceState(
      createDefaultCombatState(projectProfileToCombatRoster(baseRoster, baseWeapons)),
    );
    appHistory.clear();

    // Create 1 prior undoable edit + 1 redoable edit to verify failed import leaves history completely untouched
    inventoryStore.setCount("item_expcard_stage1_high", 3);
    inventoryStore.setCount("item_weapon_expcard_high", 2);
    appHistory.undo();
    expect(appHistory.undoCount).toBe(1);
    expect(appHistory.redoCount).toBe(1);

    const nextRoster = createDefaultProfileRoster("fresh");
    const nextWeapons = createDefaultWeaponProgressMap("fresh");
    const incomingArchive = buildEfkitArchive({
      roster: nextRoster,
      weapons: nextWeapons,
      inventory: { item_gold: 50 },
      dijiang: { ...defaultDijiangConfig(), assist: true },
      planner: { ...defaultPlannerState(), dailySanity: 320 },
      essence: defaultEssenceState(["wpn_lance_0017"]),
      combat: createDefaultCombatState(projectProfileToCombatRoster(nextRoster, nextWeapons)),
    });

    failInventoryWrite = true;
    const { snapshot, summary } = parseImportedArchive(
      JSON.stringify(incomingArchive),
      captureCurrentSnapshot(),
    );
    const ok = commitSnapshotAtomically(snapshot, summary);

    // Import MUST return false, roll back ALL stores + localStorage, AND leave appHistory clean!
    expect(ok).toBe(false);
    expect(appHistory.undoCount).toBe(1);
    expect(appHistory.redoCount).toBe(1);
    expect(inventoryStore.getCount("item_gold")).toBe(42.5);
    expect(inventoryStore.getCount("item_expcard_stage1_high")).toBe(3);
    expect(plannerStore.state.dailySanity).toBe(200);
    expect(dijiangStore.config.assist).toBe(false);
    expect(rosterStore.roster[OPERATOR_ID.laevatain].owned).toBe(true);
    expect(essenceStore.selectedWeaponIds).toEqual(["wpn_sword_0006"]);
    expect(JSON.parse(backing.get("efkit:planner")!).dailySanity).toBe(200);
    expect(JSON.parse(backing.get("efkit:inventory")!).item_gold).toBe(42.5);
  });

  it("commits full-archive import as ONE atomic undoable appHistory transaction with toastWithUndo support", async () => {
    vi.resetModules();
    const backing = new Map<string, string>();
    const localStorage: Storage = {
      get length() {
        return backing.size;
      },
      clear: () => backing.clear(),
      getItem: (key) => backing.get(key) ?? null,
      key: (idx) => [...backing.keys()][idx] ?? null,
      removeItem: (key) => {
        backing.delete(key);
      },
      setItem: (key, val) => {
        backing.set(key, val);
      },
    };

    vi.stubGlobal("window", {
      localStorage,
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
    });

    const { toast } = await import("svelte-sonner");
    vi.mocked(toast.success).mockClear();

    const { captureCurrentSnapshot, commitSnapshotAtomically } = await import(
      "#lib/stores/archive-actions"
    );
    const { appHistory } = await import("#lib/stores/history.svelte");
    const { inventoryStore } = await import("#lib/stores/inventory.svelte");
    const { plannerStore } = await import("#lib/stores/planner.svelte");
    const { rosterStore } = await import("#lib/stores/roster.svelte");
    const { dijiangStore } = await import("#lib/stores/dijiang.svelte");
    const { essenceStore } = await import("#lib/stores/essence.svelte");
    const { combatStore } = await import("#lib/stores/combat.svelte");

    const baseRoster = createDefaultProfileRoster("maxed");
    const baseWeapons = createDefaultWeaponProgressMap("maxed");
    rosterStore.replaceRoster(baseRoster, baseWeapons);
    inventoryStore.replaceAll({ item_gold: 42.5 });
    plannerStore.replaceState({ ...defaultPlannerState(), dailySanity: 200 });
    dijiangStore.updateConfig({ ...defaultDijiangConfig(), assist: false });
    essenceStore.replaceState(defaultEssenceState(["wpn_sword_0006"]));
    combatStore.replaceState(
      createDefaultCombatState(projectProfileToCombatRoster(baseRoster, baseWeapons)),
    );
    appHistory.clear();

    const nextRoster = createDefaultProfileRoster("fresh");
    const nextWeapons = createDefaultWeaponProgressMap("fresh");
    const incomingArchive = buildEfkitArchive({
      roster: nextRoster,
      weapons: nextWeapons,
      inventory: { item_gold: 88 },
      dijiang: { ...defaultDijiangConfig(), assist: true },
      planner: { ...defaultPlannerState(), dailySanity: 320 },
      essence: defaultEssenceState(["wpn_lance_0017"]),
      combat: {
        ...createDefaultCombatState(projectProfileToCombatRoster(nextRoster, nextWeapons)),
        timedSeconds: 90,
      },
    });

    const { snapshot, summary } = parseImportedArchive(
      JSON.stringify(incomingArchive),
      captureCurrentSnapshot(),
    );
    const ok = commitSnapshotAtomically(snapshot, summary);

    expect(ok).toBe(true);
    expect(appHistory.undoCount).toBe(1);
    expect(rosterStore.roster[OPERATOR_ID.laevatain].owned).toBe(false);
    expect(rosterStore.ownedWeaponCount).toBe(0);
    expect(inventoryStore.getCount("item_gold")).toBe(88);
    expect(dijiangStore.config.assist).toBe(true);
    expect(plannerStore.state.dailySanity).toBe(320);
    expect(essenceStore.selectedWeaponIds).toEqual(["wpn_lance_0017"]);
    expect(combatStore.state.timedSeconds).toBe(90);

    // Toast offers one-click undo wired to the committed TxId
    expect(toast.success).toHaveBeenCalledTimes(1);
    const [toastMsg, toastOpts] = vi.mocked(toast.success).mock.calls[0] as [
      string,
      { action?: { label: string; onClick: () => void } },
    ];
    expect(toastMsg).not.toContain("\u00b7");
    expect(toastOpts?.action?.label).toBe("撤销");

    // Clicking the toast Undo action reverts all 6 stores atomically in 1 step
    toastOpts!.action!.onClick();
    expect(appHistory.undoCount).toBe(0);
    expect(appHistory.redoCount).toBe(1);
    expect(rosterStore.roster[OPERATOR_ID.laevatain].owned).toBe(true);
    expect(rosterStore.ownedWeaponCount).toBeGreaterThan(0);
    expect(inventoryStore.getCount("item_gold")).toBe(42.5);
    expect(dijiangStore.config.assist).toBe(false);
    expect(plannerStore.state.dailySanity).toBe(200);
    expect(essenceStore.selectedWeaponIds).toEqual(["wpn_sword_0006"]);
    expect(combatStore.state.timedSeconds).not.toBe(90);

    // Redo re-applies the full import atomically across all 6 stores
    appHistory.redo();
    expect(rosterStore.roster[OPERATOR_ID.laevatain].owned).toBe(false);
    expect(rosterStore.ownedWeaponCount).toBe(0);
    expect(inventoryStore.getCount("item_gold")).toBe(88);
    expect(dijiangStore.config.assist).toBe(true);
    expect(plannerStore.state.dailySanity).toBe(320);
    expect(essenceStore.selectedWeaponIds).toEqual(["wpn_lance_0017"]);
    expect(combatStore.state.timedSeconds).toBe(90);
  });

  it("A-P0-1: degrades gracefully to reactive in-memory fallback when localStorage throws SecurityError", async () => {
    vi.resetModules();
    const secErr = () => {
      const err = new Error("Storage access denied");
      err.name = "SecurityError";
      throw err;
    };
    const throwingStorage: Storage = {
      get length() {
        return secErr();
      },
      clear: secErr,
      getItem: secErr,
      key: secErr,
      removeItem: secErr,
      setItem: secErr,
    };

    vi.stubGlobal("window", {
      localStorage: throwingStorage,
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
    });

    const { rosterStore } = await import("#lib/stores/roster.svelte");
    const { inventoryStore } = await import("#lib/stores/inventory.svelte");

    expect(rosterStore.isMemoryFallback).toBe(true);
    expect(inventoryStore.isMemoryFallback).toBe(true);

    // Mutations continue working in memory without throwing
    inventoryStore.setCount("item_gold", 12.5);
    rosterStore.updateEntry(OPERATOR_ID.laevatain, { level: 85 });

    expect(inventoryStore.getCount("item_gold")).toBe(12.5);
    expect(rosterStore.roster[OPERATOR_ID.laevatain].level).toBe(85);
  });

  it("P1-15: checks and clears lastPersistError and warns on isMemoryFallback across all 6 stores (including dijiangStore and combatStore)", async () => {
    for (const failingKey of ["efkit:dijiang", "efkit:combat"] as const) {
      vi.resetModules();
      const backing = new Map<string, string>();
      let failTargetWrite = false;

      const localStorage: Storage = {
        get length() {
          return backing.size;
        },
        clear: () => backing.clear(),
        getItem: (key) => backing.get(key) ?? null,
        key: (idx) => [...backing.keys()][idx] ?? null,
        removeItem: (key) => {
          backing.delete(key);
        },
        setItem: (key, val) => {
          if (failTargetWrite && key === failingKey) {
            const err = new Error("QuotaExceededError");
            err.name = "QuotaExceededError";
            throw err;
          }
          backing.set(key, val);
        },
      };

      vi.stubGlobal("window", {
        localStorage,
        addEventListener: vi.fn(),
        removeEventListener: vi.fn(),
      });

      const { captureCurrentSnapshot, commitSnapshotAtomically } = await import(
      "#lib/stores/archive-actions"
    );
      const { appHistory } = await import("#lib/stores/history.svelte");
      const { inventoryStore } = await import("#lib/stores/inventory.svelte");
      const { dijiangStore } = await import("#lib/stores/dijiang.svelte");
      const { combatStore } = await import("#lib/stores/combat.svelte");
      const { rosterStore } = await import("#lib/stores/roster.svelte");
      const { plannerStore } = await import("#lib/stores/planner.svelte");
      const { essenceStore } = await import("#lib/stores/essence.svelte");

      const baseRoster = createDefaultProfileRoster("maxed");
      const baseWeapons = createDefaultWeaponProgressMap("maxed");
      const baseCombatRoster = projectProfileToCombatRoster(baseRoster, baseWeapons);
      rosterStore.replaceRoster(baseRoster, baseWeapons);
      inventoryStore.replaceAll({ item_gold: 15 });
      dijiangStore.updateConfig({ ...defaultDijiangConfig(), assist: false });
      plannerStore.replaceState({ ...defaultPlannerState(), dailySanity: 180 });
      essenceStore.replaceState(defaultEssenceState(["wpn_sword_0006"]));
      combatStore.replaceState(createDefaultCombatState(baseCombatRoster));
      appHistory.clear();

      const incoming = buildEfkitArchive({
        roster: createDefaultProfileRoster("fresh"),
        weapons: createDefaultWeaponProgressMap("fresh"),
        inventory: { item_gold: 99 },
        dijiang: { ...defaultDijiangConfig(), assist: true },
        planner: { ...defaultPlannerState(), dailySanity: 300 },
        essence: defaultEssenceState(["wpn_lance_0017"]),
        combat: { ...createDefaultCombatState(baseCombatRoster), timedSeconds: 90 },
      });

      failTargetWrite = true;
      const { snapshot, summary } = parseImportedArchive(
        JSON.stringify(incoming),
        captureCurrentSnapshot(),
      );
      const ok = commitSnapshotAtomically(snapshot, summary);

      expect(ok).toBe(false);
      expect(appHistory.undoCount).toBe(0);
      expect(inventoryStore.getCount("item_gold")).toBe(15);
      expect(dijiangStore.config.assist).toBe(false);
      expect(dijiangStore.lastPersistError).toBeNull();
      expect(combatStore.lastPersistError).toBeNull();
    }

    // Memory fallback solely on dijiangStore must trigger toast.warning instead of toast.success
    vi.resetModules();
    const backing = new Map<string, string>();
    const partialSecurityStorage: Storage = {
      get length() {
        return backing.size;
      },
      clear: () => backing.clear(),
      getItem: (key) => {
        if (key === "efkit:dijiang") {
          const err = new Error("SecurityError");
          err.name = "SecurityError";
          throw err;
        }
        return backing.get(key) ?? null;
      },
      key: (idx) => [...backing.keys()][idx] ?? null,
      removeItem: (key) => {
        backing.delete(key);
      },
      setItem: (key, val) => {
        if (key === "efkit:dijiang") {
          const err = new Error("SecurityError");
          err.name = "SecurityError";
          throw err;
        }
        backing.set(key, val);
      },
    };
    vi.stubGlobal("window", {
      localStorage: partialSecurityStorage,
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
    });

    const { toast } = await import("svelte-sonner");
    vi.mocked(toast.warning).mockClear();
    vi.mocked(toast.success).mockClear();
    const { captureCurrentSnapshot, commitSnapshotAtomically } = await import(
      "#lib/stores/archive-actions"
    );
    const { dijiangStore } = await import("#lib/stores/dijiang.svelte");
    expect(dijiangStore.isMemoryFallback).toBe(true);

    const baseRoster = createDefaultProfileRoster("maxed");
    const baseWeapons = createDefaultWeaponProgressMap("maxed");
    const incoming = buildEfkitArchive({
      roster: baseRoster,
      weapons: baseWeapons,
      inventory: { item_gold: 20 },
      dijiang: { ...defaultDijiangConfig(), assist: true },
      planner: defaultPlannerState(),
      essence: defaultEssenceState(["wpn_sword_0006"]),
      combat: createDefaultCombatState(projectProfileToCombatRoster(baseRoster, baseWeapons)),
    });
    const { snapshot, summary } = parseImportedArchive(
      JSON.stringify(incoming),
      captureCurrentSnapshot(),
    );
    const ok = commitSnapshotAtomically(snapshot, summary);
    expect(ok).toBe(true);
    expect(toast.warning).toHaveBeenCalled();
  });

  it("reconciles persisted owned operators whose equipped weapon was saved as owned=false", async () => {
    vi.resetModules();
    const backing = new Map<string, string>();
    const seededRoster = createDefaultProfileRoster("fresh");
    seededRoster[OPERATOR_ID.arcane] = {
      ...seededRoster[OPERATOR_ID.arcane],
      owned: true,
      elite: 4,
      level: 90,
      weaponId: "wpn_funnel_0016",
    };
    const seededWeapons = {
      wpn_funnel_0016: {
        weaponId: "wpn_funnel_0016",
        owned: false,
        count: 0,
        breakStage: 4,
        level: 90,
        ranks: [9, 9, 4],
      },
    };
    backing.set("efkit:roster", JSON.stringify(seededRoster));
    backing.set("efkit:weapons", JSON.stringify(seededWeapons));

    const localStorage: Storage = {
      get length() {
        return backing.size;
      },
      clear: () => backing.clear(),
      getItem: (key) => backing.get(key) ?? null,
      key: (idx) => [...backing.keys()][idx] ?? null,
      removeItem: (key) => {
        backing.delete(key);
      },
      setItem: (key, val) => {
        backing.set(key, val);
      },
    };
    vi.stubGlobal("window", {
      localStorage,
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
    });

    const { rosterStore } = await import("#lib/stores/roster.svelte");
    expect(rosterStore.isWeaponOwned("wpn_funnel_0016")).toBe(true);
    expect(rosterStore.weapons.wpn_funnel_0016?.count).toBe(1);
    expect(rosterStore.weapons.wpn_funnel_0016?.ranks).toEqual([9, 9, 4]);
  });
});
