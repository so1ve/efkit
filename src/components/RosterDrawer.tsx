import { useMemo, useState } from "react";
import { Check, Download, Plus, Search, Sparkles, Trash2, Upload, X } from "lucide-react";
import {
  CATALOG,
  createMaxedRoster,
  maxSkillNodesFor,
  operatorTagSummary,
  type CatalogOperator,
} from "../lib/game-data";
import { downloadJson } from "../lib/storage";
import type { RosterEntry } from "../lib/types";

interface RosterDrawerProps {
  open: boolean;
  onClose: () => void;
  operators: RosterEntry[];
  onChangeOperators: (next: RosterEntry[]) => void;
  onTriggerImport: () => void;
}

export function RosterDrawer({
  open,
  onClose,
  operators,
  onChangeOperators,
  onTriggerImport,
}: RosterDrawerProps) {
  const [query, setQuery] = useState("");
  const [rarityFilter, setRarityFilter] = useState<number | "all">("all");
  const [roomFilter, setRoomFilter] = useState<string>("all");
  const [onlyOwned, setOnlyOwned] = useState(false);

  const ownedMap = useMemo(
    () => new Map(operators.map((op) => [op.name, op])),
    [operators]
  );

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return CATALOG.filter((op) => {
      if (onlyOwned && !ownedMap.has(op.name)) return false;
      if (rarityFilter !== "all" && op.rarity !== rarityFilter) return false;
      if (roomFilter !== "all" && !op.skills.some((s) => s.roomName === roomFilter)) {
        return false;
      }
      if (!q) return true;
      const hay = `${op.name} ${op.enName} ${op.profession} ${op.skills
        .map((s) => `${s.name} ${s.desc} ${s.roomName}`)
        .join(" ")}`.toLowerCase();
      return hay.includes(q);
    });
  }, [query, rarityFilter, roomFilter, onlyOwned, ownedMap]);

  if (!open) return null;

  const toggleOwned = (op: CatalogOperator) => {
    if (ownedMap.has(op.name)) {
      onChangeOperators(operators.filter((x) => x.name !== op.name));
    } else {
      onChangeOperators([
        ...operators,
        { name: op.name, elite: 4, latestSpaceshipSkillNodes: maxSkillNodesFor(op, 4) },
      ]);
    }
  };

  const setElite = (op: CatalogOperator, elite: number) => {
    onChangeOperators(
      operators.map((x) =>
        x.name === op.name
          ? { ...x, elite, latestSpaceshipSkillNodes: maxSkillNodesFor(op, elite) }
          : x
      )
    );
  };

  const toggleSkillNode = (op: CatalogOperator, skillId: string, slot: number, unlock: number) => {
    const entry = ownedMap.get(op.name);
    if (!entry) return;
    const current = new Set(
      entry.latestSpaceshipSkillNodes ?? maxSkillNodesFor(op, entry.elite)
    );
    const sameSlotIds = op.skills.filter((s) => s.slot === slot).map((s) => s.skillId);
    if (current.has(skillId)) {
      current.delete(skillId);
    } else {
      sameSlotIds.forEach((id) => current.delete(id));
      current.add(skillId);
    }
    const nextElite = Math.max(entry.elite, unlock);
    onChangeOperators(
      operators.map((x) =>
        x.name === op.name
          ? { ...x, elite: nextElite, latestSpaceshipSkillNodes: [...current] }
          : x
      )
    );
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-end justify-center bg-black/50 backdrop-blur-[2px] sm:items-stretch sm:justify-end sm:p-3"
      role="dialog"
      aria-modal="true"
      aria-label="干员名册管理"
      onClick={onClose}
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="flex max-h-[88dvh] w-full flex-col overflow-hidden rounded-t-2xl border-t border-[var(--border-strong)] bg-[var(--surface)] shadow-2xl sm:h-full sm:max-h-none sm:max-w-3xl sm:rounded-lg sm:border"
      >
        <div className="flex justify-center pt-2 pb-0.5 sm:hidden">
          <span
            aria-hidden="true"
            className="h-1 w-10 rounded-full bg-[var(--border-strong)]"
          />
        </div>
        {/* Header */}
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border)] px-5 py-3.5">
          <div className="flex items-center gap-2.5">
            <h2 className="text-base font-semibold text-[var(--ink)]">干员名册</h2>
            <span className="rounded bg-[var(--surface-subtle)] border border-[var(--border)] px-2 py-0.5 text-xs tabular-nums text-[var(--ink-muted)]">
              已选 {operators.length} / {CATALOG.length}
            </span>
          </div>
          <div className="flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              onClick={() => onChangeOperators(createMaxedRoster())}
              className="inline-flex items-center gap-1.5 rounded-md bg-[var(--accent)] px-2.5 py-1.5 text-xs font-semibold text-[var(--accent-ink)] hover:opacity-90"
            >
              <Sparkles className="h-3.5 w-3.5" />
              全员精四满技能
            </button>
            <button
              type="button"
              onClick={onTriggerImport}
              className="inline-flex items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] px-2.5 py-1.5 text-xs font-medium text-[var(--ink)] hover:border-[var(--border-strong)]"
            >
              <Upload className="h-3.5 w-3.5" />
              导入 JSON
            </button>
            <button
              type="button"
              onClick={() => downloadJson("endfield-roster.json", { operators })}
              className="inline-flex items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] px-2.5 py-1.5 text-xs font-medium text-[var(--ink)] hover:border-[var(--border-strong)]"
            >
              <Download className="h-3.5 w-3.5" />
              导出
            </button>
            <button
              type="button"
              onClick={() => onChangeOperators([])}
              className="inline-flex items-center gap-1 rounded-md border border-[var(--border)] px-2 py-1.5 text-xs text-[var(--danger)] hover:bg-[var(--danger-bg)]"
              title="清空已选干员"
            >
              <Trash2 className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={onClose}
              aria-label="关闭干员名册"
              className="ml-1 flex h-8 w-8 items-center justify-center rounded-md text-[var(--ink-muted)] hover:bg-[var(--surface-subtle)] hover:text-[var(--ink)]"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        {/* Filters */}
        <div className="border-b border-[var(--border)] bg-[var(--surface-subtle)] px-5 py-3 space-y-2.5">
          <div className="relative">
            <Search className="pointer-events-none absolute left-2.5 top-1/2 h-4 w-4 -translate-y-1/2 text-[var(--ink-muted)]" />
            <input
              type="text"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="搜索干员名、英文名或技能效果（如 小刻、线索、武器经验）"
              className="w-full rounded-md border border-[var(--border)] bg-[var(--surface)] py-1.5 pl-8 pr-8 text-sm text-[var(--ink)] placeholder:text-[var(--ink-muted)]"
            />
            {query && (
              <button
                type="button"
                onClick={() => setQuery("")}
                aria-label="清空搜索"
                className="absolute right-2 top-1/2 -translate-y-1/2 text-[var(--ink-muted)] hover:text-[var(--ink)]"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            )}
          </div>
          <div className="flex flex-wrap items-center gap-2 text-xs">
            <div className="flex items-center gap-1">
              {(["all", 6, 5, 4] as const).map((r) => (
                <button
                  key={String(r)}
                  type="button"
                  onClick={() => setRarityFilter(r)}
                  className={`rounded px-2 py-1 font-medium ${
                    rarityFilter === r
                      ? "bg-[var(--ink)] text-[var(--surface)]"
                      : "bg-[var(--surface)] border border-[var(--border)] text-[var(--ink-muted)] hover:text-[var(--ink)]"
                  }`}
                >
                  {r === "all" ? "全星级" : `${r}★`}
                </button>
              ))}
            </div>
            <div className="flex flex-wrap items-center gap-1">
              {["all", "总控中枢", "会客室", "制造舱", "培养舱"].map((rm) => (
                <button
                  key={rm}
                  type="button"
                  onClick={() => setRoomFilter(rm)}
                  className={`rounded px-2 py-1 font-medium ${
                    roomFilter === rm
                      ? "bg-[var(--ink)] text-[var(--surface)]"
                      : "bg-[var(--surface)] border border-[var(--border)] text-[var(--ink-muted)] hover:text-[var(--ink)]"
                  }`}
                >
                  {rm === "all" ? "全舱室" : rm}
                </button>
              ))}
            </div>
            <label className="ml-auto inline-flex items-center gap-1.5 cursor-pointer text-[var(--ink)]">
              <input
                type="checkbox"
                checked={onlyOwned}
                onChange={(e) => setOnlyOwned(e.target.checked)}
              />
              仅看已选
            </label>
          </div>
        </div>

        {/* Grid */}
        <div className="flex-1 overflow-y-auto p-5">
          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
            {filtered.map((op) => {
              const entry = ownedMap.get(op.name);
              const owned = Boolean(entry);
              const activeNodes = new Set(
                entry
                  ? entry.latestSpaceshipSkillNodes ?? maxSkillNodesFor(op, entry.elite)
                  : []
              );
              const tags = operatorTagSummary(op);

              return (
                <article
                  key={op.id}
                  className={`rounded-lg border p-3 transition-colors ${
                    owned
                      ? "border-[var(--border-strong)] bg-[var(--surface)]"
                      : "border-[var(--border)] bg-[var(--surface-subtle)] opacity-75"
                  }`}
                >
                  <div className="flex items-center gap-2.5">
                    <img
                      src={op.portrait}
                      alt={op.name}
                      className="h-11 w-11 shrink-0 rounded-md object-cover bg-[var(--border)]"
                      loading="lazy"
                    />
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-1.5">
                        <span className="font-semibold text-sm text-[var(--ink)] truncate">
                          {op.name}
                        </span>
                        <span className="text-xs font-medium text-[var(--accent)]">
                          {op.rarity}★
                        </span>
                        <span className="text-xs text-[var(--ink-muted)]">{op.profession}</span>
                      </div>
                      <div className="mt-0.5 flex flex-wrap gap-1">
                        {tags.map((t) => (
                          <span
                            key={t}
                            className="rounded bg-[var(--surface-subtle)] border border-[var(--border)] px-1.5 py-0.5 text-[10px] text-[var(--ink-muted)]"
                          >
                            {t}
                          </span>
                        ))}
                      </div>
                    </div>
                    <button
                      type="button"
                      onClick={() => toggleOwned(op)}
                      aria-pressed={owned}
                      className={`flex h-8 w-8 shrink-0 items-center justify-center rounded-full border transition-colors ${
                        owned
                          ? "border-[var(--ink)] bg-[var(--ink)] text-[var(--surface)]"
                          : "border-[var(--border-strong)] bg-[var(--surface)] text-[var(--ink-muted)] hover:text-[var(--ink)]"
                      }`}
                    >
                      {owned ? <Check className="h-4 w-4" /> : <Plus className="h-4 w-4" />}
                    </button>
                  </div>

                  {owned && entry && (
                    <div className="mt-2.5 pt-2.5 border-t border-[var(--border)] space-y-2">
                      <div className="flex items-center justify-between text-xs">
                        <span className="text-[var(--ink-muted)]">精英化阶段</span>
                        <div className="flex items-center gap-1">
                          {[0, 1, 2, 3, 4].map((lv) => (
                            <button
                              key={lv}
                              type="button"
                              onClick={() => setElite(op, lv)}
                              className={`h-6 w-7 rounded text-xs font-medium tabular-nums ${
                                entry.elite === lv
                                  ? "bg-[var(--ink)] text-[var(--surface)]"
                                  : "bg-[var(--surface-subtle)] border border-[var(--border)] text-[var(--ink-muted)] hover:text-[var(--ink)]"
                              }`}
                            >
                              E{lv}
                            </button>
                          ))}
                        </div>
                      </div>
                      <div className="grid grid-cols-2 gap-1">
                        {op.skills.map((s) => {
                          const active = activeNodes.has(s.skillId);
                          return (
                            <button
                              key={s.skillId}
                              type="button"
                              title={s.desc}
                              onClick={() =>
                                toggleSkillNode(op, s.skillId, s.slot, s.unlock)
                              }
                              className={`flex items-center gap-1.5 rounded border px-1.5 py-1 text-left text-[11px] transition-colors ${
                                active
                                  ? "border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)]"
                                  : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-muted)]"
                              }`}
                            >
                              {s.icon && (
                                <img
                                  src={s.icon}
                                  alt=""
                                  className="h-4 w-4 shrink-0 rounded-sm"
                                />
                              )}
                              <span className="truncate flex-1">{s.name}</span>
                              <span className="shrink-0 text-[10px] opacity-75">
                                E{s.unlock}
                              </span>
                            </button>
                          );
                        })}
                      </div>
                    </div>
                  )}
                </article>
              );
            })}
          </div>
        </div>
      </div>
    </div>
  );
}
