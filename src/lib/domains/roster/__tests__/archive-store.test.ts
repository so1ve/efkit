import { flushSync } from "svelte";
import { describe, expect, it, vi } from "vitest";
import { buildEfkitArchive } from "#lib/domains/archive";
import { createDefaultCombatState } from "#lib/domains/combat/state";
import { defaultDijiangConfig } from "#lib/domains/dijiang/types";
import { defaultEssenceState } from "#lib/domains/essence/catalog";
import { OPERATOR_ID } from "#lib/domains/operators/operators.gen";
import { defaultPlannerState } from "#lib/domains/planner/goal";
import { createDefaultProfileRoster } from "#lib/domains/roster/profile";
import { buildTourSteps } from "#lib/tour/steps";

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

describe("archive persistence rollback, SecurityError fallback, and tour selectors", () => {
  it("A-P0-1: rolls back all 6 stores atomically when localStorage throws QuotaExceededError on import", async () => {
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

    const { importArchiveFile } = await import("#lib/stores/archive-actions");
    const { inventoryStore } = await import("#lib/stores/inventory.svelte");
    const { plannerStore } = await import("#lib/stores/planner.svelte");
    const { rosterStore } = await import("#lib/stores/roster.svelte");
    const { dijiangStore } = await import("#lib/stores/dijiang.svelte");
    const { essenceStore } = await import("#lib/stores/essence.svelte");
    const { combatStore } = await import("#lib/stores/combat.svelte");

    // Seed initial baseline state across stores
    const baseRoster = createDefaultProfileRoster("maxed");
    rosterStore.replaceRoster(baseRoster);
    inventoryStore.replaceAll({ item_gold: 42.5 });
    plannerStore.replaceState({ ...defaultPlannerState(), dailySanity: 200 });
    dijiangStore.updateConfig({ ...defaultDijiangConfig(), assist: false });
    essenceStore.replaceState(defaultEssenceState(["wpn_sword_0006"]));
    combatStore.replaceState(createDefaultCombatState(baseRoster));
    flushSync();

    // Prepare incoming archive updating roster, inventory (42.5 -> 50), planner (200 -> 320), dijiang (assist -> true)
    const nextRoster = createDefaultProfileRoster("fresh");
    const incomingArchive = buildEfkitArchive({
      roster: nextRoster,
      inventory: { item_gold: 50 },
      dijiang: { ...defaultDijiangConfig(), assist: true },
      planner: { ...defaultPlannerState(), dailySanity: 320 },
      essence: defaultEssenceState(["wpn_lance_0017"]),
      combat: createDefaultCombatState(nextRoster),
    });

    failInventoryWrite = true;
    const file = new File([JSON.stringify(incomingArchive)], "efkit-profile.json", {
      type: "application/json",
    });
    const ok = await importArchiveFile(file);
    flushSync();

    // Import MUST return false and roll back ALL stores + localStorage!
    expect(ok).toBe(false);
    expect(inventoryStore.getCount("item_gold")).toBe(42.5);
    expect(plannerStore.state.dailySanity).toBe(200);
    expect(dijiangStore.config.assist).toBe(false);
    expect(rosterStore.roster[OPERATOR_ID.laevatain].owned).toBe(true);
    expect(JSON.parse(backing.get("efkit:planner")!).dailySanity).toBe(200);
    expect(JSON.parse(backing.get("efkit:inventory")!).item_gold).toBe(42.5);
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
    flushSync();

    expect(inventoryStore.getCount("item_gold")).toBe(12.5);
    expect(rosterStore.roster[OPERATOR_ID.laevatain].level).toBe(85);
  });

  it("P2 #16: tour steps distinguish /operators list vs /operators/[slug] detail and omit stale combat drag-swap copy", () => {
    const ctx = {
      isCompact: false,
      setMobileConfigOpen: () => {},
      moveNext: () => {},
      movePrev: () => {},
    };

    // Simulate /operators list page (no atlas-skills/atlas-directory in DOM)
    vi.stubGlobal("document", {
      querySelector: () => null,
      querySelectorAll: () => [],
      body: {},
    });
    const listSteps = buildTourSteps("operators", ctx);
    expect(listSteps.map((s) => s.popover?.title)).toContain("筛选干员与批量维护");
    expect(listSteps.map((s) => s.popover?.title)).toContain("截图识别导入名册");

    // Simulate /operators/[slug] detail page
    vi.stubGlobal("document", {
      querySelector: (sel: string) => (sel.includes("atlas-skills") ? {} : null),
      querySelectorAll: () => [],
      body: {},
    });
    const detailSteps = buildTourSteps("operators", ctx);
    expect(detailSteps.map((s) => s.popover?.title)).toContain("触发条件与技能效果分栏展示");

    // Combat tour must not mention stale drag-swap copy
    const combatSteps = buildTourSteps("combat", ctx);
    const allCombatCopy = combatSteps
      .map((s) => `${s.popover?.title ?? ""} ${s.popover?.description ?? ""}`)
      .join(" ");
    expect(allCombatCopy).not.toContain("拖拽互换");
  });
});
