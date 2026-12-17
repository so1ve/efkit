import { useMemo, useState } from "react";
import { Minus, Plus, Search, Trash2 } from "lucide-react";
import { PLANNER_CATALOG, type CatalogItem } from "../lib/planner-data";
import { ItemIconBox, SegmentedControl, SlashDivider } from "./OperatorControls";

interface InventoryPageProps {
  inventory: Record<string, number>;
  onChangeInventory: (next: Record<string, number>) => void;
  /** Gross item demand from active planner goals (keyed by itemId, in display units) */
  demandByItem: Record<string, number>;
}

function unitForItem(item: CatalogItem): string {
  if (item.id === "item_gold") return "万";
  if (item.category === "currency_exp") return "本";
  return "个";
}

const GROUPS: readonly {
  id: CatalogItem["category"];
  title: string;
}[] = [
  { id: "currency_exp", title: "折金票与经验书（1 本 = 1 万经验）" },
  { id: "grow_cabin", title: "培养舱质料（晶植 / 菌类 / 矿物）" },
  { id: "dungeon", title: "协议空间常规晋升与技能素材" },
  { id: "rare", title: "危境首领素材与存续的痕迹" },
];

export function InventoryPage({
  inventory,
  onChangeInventory,
  demandByItem,
}: InventoryPageProps) {
  const [query, setQuery] = useState("");
  const neededKindsCount = useMemo(
    () => Object.values(demandByItem).filter((v) => v > 0).length,
    [demandByItem]
  );
  const [scope, setScope] = useState<"needed" | "all">(() =>
    neededKindsCount > 0 ? "needed" : "all"
  );
  const effectiveScope = scope === "needed" && neededKindsCount > 0 ? "needed" : "all";

  const allItems = useMemo(
    () =>
      Object.values(PLANNER_CATALOG.items).sort(
        (a, b) => b.rarity - a.rarity || a.id.localeCompare(b.id)
      ),
    []
  );

  const setCount = (itemId: string, rawVal: number) => {
    const v = Math.max(0, Math.round(rawVal * 10) / 10);
    const next = { ...inventory };
    if (v <= 0) {
      delete next[itemId];
    } else {
      next[itemId] = v;
    }
    onChangeInventory(next);
  };

  const filledKinds = Object.keys(inventory).filter(
    (k) => (inventory[k] ?? 0) > 0
  ).length;

  return (
    <div className="space-y-4">
      {/* Header & Filter Bar */}
      <section className="flex flex-wrap items-center justify-between gap-2.5 rounded-md border border-[var(--border)] bg-[var(--surface)] px-4 py-3">
        <div className="flex flex-wrap items-center gap-2.5">
          <span
            aria-hidden="true"
            className="h-4 w-1 rounded-xs bg-[var(--accent-bright)]"
          />
          <h1 className="text-sm font-semibold text-[var(--ink)]">材料仓库</h1>
          <span className="rounded bg-[var(--surface-subtle)] px-2 py-0.5 text-xs font-semibold tabular-nums text-[var(--ink-secondary)]">
            已录入 {filledKinds} / {allItems.length} 种
          </span>

          <div data-tour="inventory-mode">
            <SegmentedControl
              value={effectiveScope}
              ariaLabel="仓库材料显示范围"
              options={[
                {
                  value: "needed",
                  label: `当前规划所需 (${neededKindsCount})`,
                  disabled: neededKindsCount === 0,
                },
                {
                  value: "all",
                  label: `全部材料 (${allItems.length})`,
                },
              ]}
              onChange={setScope}
            />
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <div className="relative w-52 sm:w-64">
            <Search className="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--ink-muted)]" />
            <input
              type="text"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="搜索材料名称..."
              className="h-7 w-full rounded border border-[var(--border)] bg-[var(--surface-subtle)] pl-8 pr-2.5 text-xs text-[var(--ink)] placeholder:text-[var(--ink-muted)]"
            />
          </div>

          {filledKinds > 0 && (
            <button
              type="button"
              onClick={() => onChangeInventory({})}
              className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2.5 text-xs text-[var(--ink-muted)] hover:border-[var(--danger)]/40 hover:text-[var(--danger)]"
            >
              <Trash2 className="h-3 w-3" />
              清空仓库
            </button>
          )}
        </div>
      </section>

      {/* Categorized Item Grids */}
      <div data-tour="inventory-grid" className="space-y-4">
        {GROUPS.map((grp) => {
          const q = query.trim().toLowerCase();
          const items = allItems.filter((item) => {
            if (item.category !== grp.id) return false;
            if (effectiveScope === "needed" && !(demandByItem[item.id] > 0)) {
              return false;
            }
            if (q && !item.name.toLowerCase().includes(q)) return false;
            return true;
          });

          if (items.length === 0) return null;

          return (
            <section
              key={grp.id}
              className="overflow-hidden rounded-md border border-[var(--border)] bg-[var(--surface)]"
            >
              <header className="border-b border-[var(--border-subtle)] bg-[var(--surface-raised)] px-4 py-2 text-xs font-semibold text-[var(--ink-secondary)]">
                {grp.title}
              </header>

              <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3">
                {items.map((item) => {
                  const owned = inventory[item.id] ?? 0;
                  const need = demandByItem[item.id] ?? 0;
                  const deficit = Math.max(0, Math.ceil((need - owned) * 10) / 10);
                  const unit = unitForItem(item);

                  return (
                    <div
                      key={item.id}
                      className="flex items-center justify-between gap-2.5 border-b border-r border-[var(--border-subtle)] px-3.5 py-2.5"
                    >
                      <div className="flex min-w-0 items-center gap-2.5">
                        <ItemIconBox
                          icon={item.icon}
                          name={item.name}
                          rarity={item.rarity}
                        />

                        <div className="min-w-0">
                          <div className="truncate text-xs font-semibold text-[var(--ink)]">
                            {item.name}
                          </div>
                          <div className="truncate text-[11px] tabular-nums text-[var(--ink-muted)]">
                            {need > 0 ? (
                              deficit <= 0 ? (
                                <span className="text-[var(--ok)]">
                                  规划需 {need}
                                  {unit}
                                  <SlashDivider />
                                  已够
                                </span>
                              ) : (
                                <span>
                                  规划需 {need}
                                  {unit}
                                  <SlashDivider />
                                  还缺{" "}
                                  <strong className="text-[var(--ink)]">
                                    {deficit}
                                  </strong>
                                </span>
                              )
                            ) : item.grow ? (
                              item.grow.kind === "crystal"
                                ? "培养舱 晶植"
                                : item.grow.kind === "fungus"
                                  ? "培养舱 菌类"
                                  : "培养舱 矿物"
                            ) : item.dungeon ? (
                              item.dungeon.dungeon
                            ) : (
                              item.sourceHint ?? unit
                            )}
                          </div>
                        </div>
                      </div>

                      <div className="flex shrink-0 items-center gap-1">
                        <button
                          type="button"
                          aria-label={`减少 ${item.name}`}
                          disabled={owned <= 0}
                          onClick={() => setCount(item.id, Math.max(0, owned - 1))}
                          className="flex h-7 w-7 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-muted)] hover:text-[var(--ink)] disabled:opacity-30"
                        >
                          <Minus className="h-3 w-3" />
                        </button>
                        <input
                          type="number"
                          min={0}
                          step={1}
                          aria-label={`库存 ${item.name} (${unit})`}
                          value={owned > 0 ? owned : ""}
                          placeholder="0"
                          onChange={(e) =>
                            setCount(item.id, Number(e.target.value) || 0)
                          }
                          className="h-7 w-16 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-right text-xs font-semibold tabular-nums text-[var(--ink)] placeholder:text-[var(--ink-muted)]"
                        />
                        <button
                          type="button"
                          aria-label={`增加 10 ${item.name}`}
                          title={`+10 ${unit}`}
                          onClick={() => setCount(item.id, owned + 10)}
                          className="flex h-7 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 text-[11px] font-semibold tabular-nums text-[var(--ink-secondary)] hover:text-[var(--ink)]"
                        >
                          <Plus className="h-2.5 w-2.5" />
                          10
                        </button>
                      </div>
                    </div>
                  );
                })}
              </div>
            </section>
          );
        })}
      </div>
    </div>
  );
}
