import { useCallback, useEffect, useRef, useState } from "react";
import { ArrowRight, Camera, Check, ImagePlus, Loader2, Trash2, X } from "lucide-react";
import {
  recognizeInventoryScreenshots,
  recognizeRosterScreenshots,
  type RecognizedInventoryHit,
  type RecognizedRosterHit,
} from "../lib/vision-import";
import { OperatorAvatar } from "./OperatorAvatar";
import {
  ELITE_LABELS,
  ItemIconBox,
  LevelInput,
  rarityColorVar,
  SegmentedControl,
} from "./OperatorControls";

interface VisionImportModalProps {
  open: boolean;
  kind: "inventory" | "roster";
  onClose: () => void;
  onApplyInventory?: (
    updates: Record<string, number>,
    mergeMode: "merge" | "replace"
  ) => void;
  onApplyRoster?: (
    updates: Array<{ name: string; elite: number; level: number }>,
    mergeMode: "merge" | "replace"
  ) => void;
}

export function VisionImportModal({
  open,
  kind,
  onClose,
  onApplyInventory,
  onApplyRoster,
}: VisionImportModalProps) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [invHits, setInvHits] = useState<RecognizedInventoryHit[]>([]);
  const [rosterHits, setRosterHits] = useState<RecognizedRosterHit[]>([]);
  const [mergeMode, setMergeMode] = useState<"merge" | "replace">("merge");
  const [shotCount, setShotCount] = useState(0);
  const fileRef = useRef<HTMLInputElement>(null);

  const processFiles = useCallback(
    async (files: File[]) => {
      const images = files.filter((f) => f.type.startsWith("image/"));
      if (images.length === 0) return;
      setBusy(true);
      setError(null);
      try {
        if (kind === "inventory") {
          const fresh = await recognizeInventoryScreenshots(images);
          setShotCount((c) => c + images.length);
          if (fresh.length === 0) {
            setError(
              "未在截图中匹配到养成材料图标。请截取游戏背包材料网格（或清晰局部截图）再试。"
            );
          } else {
            setInvHits((prev) => {
              const map = new Map(prev.map((h) => [h.itemId, h]));
              for (const h of fresh) map.set(h.itemId, h);
              return [...map.values()].sort((a, b) => b.rarity - a.rarity);
            });
          }
        } else {
          const fresh = await recognizeRosterScreenshots(images);
          setShotCount((c) => c + images.length);
          if (fresh.length === 0) {
            setError(
              "未在截图中匹配到干员头像。请截取游戏干员列表网格（或包含干员头像的截图）再试。"
            );
          } else {
            setRosterHits((prev) => {
              const map = new Map(prev.map((h) => [h.operatorName, h]));
              for (const h of fresh) map.set(h.operatorName, h);
              return [...map.values()].sort((a, b) => b.rarity - a.rarity);
            });
          }
        }
      } catch (err) {
        setError(err instanceof Error ? err.message : "截图识别失败");
      } finally {
        setBusy(false);
      }
    },
    [kind]
  );

  useEffect(() => {
    if (!open) return;
    const onPaste = (e: ClipboardEvent) => {
      const items = e.clipboardData?.items;
      if (!items) return;
      const files: File[] = [];
      for (const it of items) {
        if (it.type.startsWith("image/")) {
          const f = it.getAsFile();
          if (f) files.push(f);
        }
      }
      if (files.length > 0) {
        e.preventDefault();
        void processFiles(files);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("paste", onPaste);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("paste", onPaste);
      window.removeEventListener("keydown", onKey);
    };
  }, [open, onClose, processFiles]);

  if (!open) return null;

  const totalSelected =
    kind === "inventory"
      ? invHits.filter((h) => h.selected).length
      : rosterHits.filter((h) => h.selected).length;
  const hasResults =
    kind === "inventory" ? invHits.length > 0 : rosterHits.length > 0;

  const handleConfirm = () => {
    if (kind === "inventory" && onApplyInventory) {
      const map: Record<string, number> = {};
      for (const h of invHits) {
        if (h.selected && h.count >= 0) map[h.itemId] = h.count;
      }
      onApplyInventory(map, mergeMode);
    } else if (kind === "roster" && onApplyRoster) {
      const list = rosterHits
        .filter((h) => h.selected)
        .map((h) => ({
          name: h.operatorName,
          elite: h.elite,
          level: h.level,
        }));
      onApplyRoster(list, mergeMode);
    }
    onClose();
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={kind === "inventory" ? "截图识别材料库存" : "截图识别干员名册"}
      onClick={onClose}
      className="fixed inset-0 z-50 flex items-end justify-center bg-black/55 backdrop-blur-[2px] sm:items-center sm:p-3"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="flex max-h-[88dvh] w-full max-w-2xl flex-col overflow-hidden rounded-t-2xl border-t border-[var(--border-strong)] bg-[var(--surface)] shadow-2xl sm:rounded-lg sm:border"
      >
        <div className="flex justify-center pt-2 pb-0.5 sm:hidden">
          <span
            aria-hidden="true"
            className="h-1 w-10 rounded-full bg-[var(--border-strong)]"
          />
        </div>
        <input
          ref={fileRef}
          type="file"
          accept="image/*"
          multiple
          className="hidden"
          onChange={(e) => {
            const list = e.target.files ? Array.from(e.target.files) : [];
            e.target.value = "";
            void processFiles(list);
          }}
        />

        {/* Modal Header */}
        <header className="flex items-center justify-between border-b border-[var(--border)] px-4 py-3">
          <div className="flex items-center gap-2">
            <Camera className="h-4 w-4 text-[var(--accent)]" />
            <h2 className="text-sm font-semibold text-[var(--ink)]">
              {kind === "inventory"
                ? "背包截图识别录入（纯本地运行）"
                : "干员名册截图识别（纯本地运行）"}
            </h2>
            {shotCount > 0 && (
              <span className="rounded bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[11px] font-medium tabular-nums text-[var(--ink-muted)]">
                已读 {shotCount} 张图
              </span>
            )}
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="关闭弹窗"
            className="flex h-7 w-7 items-center justify-center rounded text-[var(--ink-muted)] hover:bg-[var(--surface-subtle)] hover:text-[var(--ink)]"
          >
            <X className="h-4 w-4" />
          </button>
        </header>

        {/* Dropzone + Paste Area */}
        <div className="flex-1 overflow-y-auto p-4 space-y-3">
          <div
            onDragOver={(e) => e.preventDefault()}
            onDrop={(e) => {
              e.preventDefault();
              const files = Array.from(e.dataTransfer.files);
              void processFiles(files);
            }}
            onClick={() => fileRef.current?.click()}
            className="flex cursor-pointer flex-col items-center justify-center gap-1.5 rounded-md border border-dashed border-[var(--border-strong)] bg-[var(--surface-subtle)]/60 px-4 py-5 text-center transition-colors hover:border-[var(--accent)] hover:bg-[var(--accent-bg)]/35"
          >
            {busy ? (
              <>
                <Loader2 className="h-5 w-5 animate-spin text-[var(--ink)]" />
                <span className="text-xs font-semibold text-[var(--ink)]">
                  正在本地比对图标与数字特征...
                </span>
              </>
            ) : (
              <>
                <ImagePlus className="h-5 w-5 text-[var(--ink-secondary)]" />
                <div className="text-xs font-semibold text-[var(--ink)]">
                  直接按 Ctrl+V 粘贴剪贴板截图，或点击 / 拖入多张截图
                </div>
                <div className="text-[11px] text-[var(--ink-muted)]">
                  所有图像仅在浏览器本地比对，不上传任何服务器；可连续粘贴多屏截图自动累加去重
                </div>
              </>
            )}
          </div>

          {error && (
            <div className="rounded border border-[var(--warn)]/40 bg-[var(--warn-bg)] px-3 py-2 text-xs text-[var(--warn)]">
              {error}
            </div>
          )}

          {/* Side-by-Side Crop vs Matched Icon Verification Table */}
          {hasResults && (
            <div className="space-y-2">
              <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
                <span className="font-semibold text-[var(--ink)]">
                  识别结果校对（已选 {totalSelected} 项，黄框数字建议顺手核对）
                </span>
                <button
                  type="button"
                  onClick={() => {
                    setInvHits([]);
                    setRosterHits([]);
                    setShotCount(0);
                  }}
                  className="inline-flex items-center gap-1 text-[11px] text-[var(--ink-muted)] hover:text-[var(--danger)]"
                >
                  <Trash2 className="h-3 w-3" />
                  清空重扫
                </button>
              </div>

              {kind === "inventory" ? (
                <div className="divide-y divide-[var(--border-subtle)] rounded border border-[var(--border)] bg-[var(--surface-raised)]">
                  {invHits.map((hit, idx) => (
                    <div
                      key={hit.itemId}
                      className={`flex items-center justify-between gap-2.5 px-3 py-2 text-xs ${
                        hit.selected ? "" : "opacity-50"
                      }`}
                    >
                      <div className="flex min-w-0 items-center gap-2">
                        <input
                          type="checkbox"
                          checked={hit.selected}
                          onChange={(e) =>
                            setInvHits((prev) =>
                              prev.map((x, i) =>
                                i === idx ? { ...x, selected: e.target.checked } : x
                              )
                            )
                          }
                          className="h-4 w-4 shrink-0 accent-[var(--ink)]"
                        />
                        <img
                          src={hit.cropDataUrl}
                          alt="截图切片"
                          className="h-9 w-9 shrink-0 rounded border border-[var(--border)] object-cover"
                        />
                        <ArrowRight className="h-3 w-3 shrink-0 text-[var(--ink-muted)]" />
                        <ItemIconBox
                          icon={hit.icon}
                          name={hit.name}
                          rarity={hit.rarity}
                        />
                        <div className="min-w-0">
                          <div className="truncate font-semibold text-[var(--ink)]">
                            {hit.name}
                          </div>
                          <div className="text-[11px] tabular-nums text-[var(--ink-muted)]">
                            匹配度 {Math.round(hit.matchScore * 100)}%
                          </div>
                        </div>
                      </div>

                      <div className="flex shrink-0 items-center gap-1.5">
                        <input
                          type="number"
                          min={0}
                          value={hit.count}
                          onChange={(e) => {
                            const v = Math.max(0, Number(e.target.value) || 0);
                            setInvHits((prev) =>
                              prev.map((x, i) =>
                                i === idx
                                  ? { ...x, count: v, countConfidence: "high" }
                                  : x
                              )
                            );
                          }}
                          className={`h-7 w-20 rounded border px-2 text-right text-xs font-semibold tabular-nums text-[var(--ink)] ${
                            hit.countConfidence === "low"
                              ? "border-[var(--warn)] bg-[var(--warn-bg)]"
                              : "border-[var(--border)] bg-[var(--surface)]"
                          }`}
                        />
                        <span className="w-5 text-[11px] text-[var(--ink-muted)]">
                          {hit.unit}
                        </span>
                      </div>
                    </div>
                  ))}
                </div>
              ) : (
                <div className="divide-y divide-[var(--border-subtle)] rounded border border-[var(--border)] bg-[var(--surface-raised)]">
                  {rosterHits.map((hit, idx) => (
                    <div
                      key={hit.operatorName}
                      className={`flex flex-wrap items-center justify-between gap-2.5 px-3 py-2 text-xs ${
                        hit.selected ? "" : "opacity-50"
                      }`}
                    >
                      <div className="flex min-w-0 items-center gap-2">
                        <input
                          type="checkbox"
                          checked={hit.selected}
                          onChange={(e) =>
                            setRosterHits((prev) =>
                              prev.map((x, i) =>
                                i === idx ? { ...x, selected: e.target.checked } : x
                              )
                            )
                          }
                          className="h-4 w-4 shrink-0 accent-[var(--ink)]"
                        />
                        <img
                          src={hit.cropDataUrl}
                          alt="截图切片"
                          className="h-9 w-9 shrink-0 rounded border border-[var(--border)] object-cover"
                        />
                        <ArrowRight className="h-3 w-3 shrink-0 text-[var(--ink-muted)]" />
                        <OperatorAvatar name={hit.operatorName} size="md" />
                        <div className="min-w-0">
                          <div className="flex items-center gap-1.5">
                            <span className="truncate font-semibold text-[var(--ink)]">
                              {hit.operatorName}
                            </span>
                            <span
                              className="font-bold tabular-nums"
                              style={{ color: rarityColorVar(hit.rarity) }}
                            >
                              {hit.rarity}★
                            </span>
                          </div>
                          <div className="text-[11px] tabular-nums text-[var(--ink-muted)]">
                            匹配度 {Math.round(hit.matchScore * 100)}%
                          </div>
                        </div>
                      </div>

                      <div className="flex shrink-0 items-center gap-1.5">
                        <div className="inline-flex h-7 items-center rounded border border-[var(--border)] bg-[var(--surface)] p-0.5">
                          {ELITE_LABELS.map((lb, e) => (
                            <button
                              key={lb}
                              type="button"
                              onClick={() =>
                                setRosterHits((prev) =>
                                  prev.map((x, i) =>
                                    i === idx ? { ...x, elite: e } : x
                                  )
                                )
                              }
                              className={`h-full rounded-xs px-1.5 text-[11px] font-semibold ${
                                hit.elite === e
                                  ? "bg-[var(--ink)] text-[var(--surface)]"
                                  : "text-[var(--ink-muted)]"
                              }`}
                            >
                              {lb}
                            </button>
                          ))}
                        </div>
                        <LevelInput
                          value={hit.level}
                          ariaLabel={`${hit.operatorName} 识别等级`}
                          onChange={(lv) =>
                            setRosterHits((prev) =>
                              prev.map((x, i) =>
                                i === idx
                                  ? {
                                      ...x,
                                      level: lv,
                                      elite:
                                        lv > 80
                                          ? 4
                                          : lv > 60
                                            ? Math.max(x.elite, 3)
                                            : lv > 40
                                              ? Math.max(x.elite, 2)
                                              : lv > 20
                                                ? Math.max(x.elite, 1)
                                                : x.elite,
                                    }
                                  : x
                              )
                            )
                          }
                        />
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}
        </div>

        {/* Modal Footer */}
        <footer className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border)] bg-[var(--surface-raised)] px-4 py-3">
          <SegmentedControl
            value={mergeMode}
            ariaLabel="写入模式"
            options={[
              {
                value: "merge",
                label:
                  kind === "inventory"
                    ? "合并更新（保留未拍到的材料）"
                    : "合并更新（保留未拍到的干员）",
              },
              {
                value: "replace",
                label:
                  kind === "inventory"
                    ? "仅保留本次识别材料"
                    : "仅将本次识别设为已持有",
              },
            ]}
            onChange={setMergeMode}
          />

          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={onClose}
              className="inline-flex h-8 items-center rounded border border-[var(--border)] bg-[var(--surface)] px-3 text-xs font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)]"
            >
              取消
            </button>
            <button
              type="button"
              disabled={totalSelected === 0 || busy}
              onClick={handleConfirm}
              className="inline-flex h-8 items-center gap-1.5 rounded bg-[var(--accent-bright)] px-3.5 text-xs font-bold text-[var(--accent-ink)] transition-all hover:brightness-95 disabled:opacity-40"
            >
              <Check className="h-3.5 w-3.5" />
              <span>确认写入 {totalSelected} 项</span>
            </button>
          </div>
        </footer>
      </div>
    </div>
  );
}
