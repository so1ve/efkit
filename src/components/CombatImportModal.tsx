import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Check, ClipboardPaste, Copy, FileWarning, X } from "lucide-react";
import {
  buildSampleFlawedRotationText,
  buildSquadMemberPreviewsFromNames,
  formatInstructionToken,
  formatProgramBlueprint,
  parseRotationText,
  type ProgramInstruction,
  type ScenarioMode,
  type SlotLoadoutState,
} from "../lib/combat";
import { SwitchToggle, useIsMobileViewport } from "./OperatorControls";
import { SquadLineupStrip } from "./SquadPresetBrowser";

export function CombatImportModal({
  open,
  squad,
  mainControlOp,
  scenario,
  currentProgram,
  onClose,
  onImportProgram,
}: {
  open: boolean;
  squad: readonly SlotLoadoutState[];
  mainControlOp: string;
  scenario: ScenarioMode;
  currentProgram: readonly ProgramInstruction[];
  onClose: () => void;
  onImportProgram: (opts: {
    program: ProgramInstruction[];
    syncSquadOperators: boolean;
    mentionedOperators: string[];
    detectedMainControl?: string;
    detectedScenario?: ScenarioMode;
  }) => void;
}) {
  const [text, setText] = useState("");
  const [syncSquad, setSyncSquad] = useState(true);
  const [copiedCurrent, setCopiedCurrent] = useState(false);
  const copyTimerRef = useRef<number | null>(null);

  useEffect(() => {
    if (!open) {
      setText("");
      setSyncSquad(true);
      setCopiedCurrent(false);
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
        copyTimerRef.current = null;
      }
      return;
    }

    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => {
      window.removeEventListener("keydown", handleKeyDown);
    };
  }, [open, onClose]);

  useEffect(
    () => () => {
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
    },
    []
  );

  const sampleFlawed = useMemo(
    () => buildSampleFlawedRotationText(squad, mainControlOp),
    [squad, mainControlOp]
  );

  const currentBlueprint = useMemo(
    () => formatProgramBlueprint(currentProgram, squad, mainControlOp, scenario),
    [currentProgram, squad, mainControlOp, scenario]
  );

  const parsed = useMemo(
    () => parseRotationText(text, squad, mainControlOp),
    [text, squad, mainControlOp]
  );

  const previewMembers = useMemo(
    () =>
      parsed.mentionedOperators.length > 0
        ? buildSquadMemberPreviewsFromNames(
            parsed.mentionedOperators.slice(0, 4),
            parsed.detectedMainControl ?? mainControlOp,
            new Set(parsed.missingFromSquad)
          )
        : [],
    [
      parsed.mentionedOperators,
      parsed.detectedMainControl,
      parsed.missingFromSquad,
      mainControlOp,
    ]
  );

  const isMobileSheet = useIsMobileViewport();

  if (!open) return null;

  const canSyncSquad =
    parsed.missingFromSquad.length > 0 &&
    parsed.mentionedOperators.length >= 1 &&
    parsed.mentionedOperators.length <= 4;

  const handleCopyCurrent = async () => {
    try {
      await navigator.clipboard.writeText(currentBlueprint);
      setCopiedCurrent(true);
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
      copyTimerRef.current = window.setTimeout(() => {
        setCopiedCurrent(false);
        copyTimerRef.current = null;
      }, 1800);
    } catch {
      setText(currentBlueprint);
    }
  };

  const panelContent = (
    <div
      role="region"
      aria-label="排轴口令导入与导出"
      className={
        isMobileSheet
          ? "space-y-3"
          : "rounded-md border border-[var(--border-strong)] bg-[var(--surface)] p-3.5 shadow-md"
      }
    >
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2.5">
        <div className="flex items-center gap-2">
          <ClipboardPaste className="h-4 w-4 text-[var(--accent)]" />
          <h3 className="text-sm font-bold text-[var(--ink)]">
            排轴口令导入与导出
          </h3>
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            onClick={() => setText(sampleFlawed.text)}
            className="inline-flex h-8 items-center gap-1 rounded border border-[var(--warn)]/45 bg-[var(--warn-bg)] px-2.5 text-xs font-semibold text-[var(--warn)] hover:brightness-95 sm:h-7 sm:px-2"
          >
            <FileWarning className="h-3.5 w-3.5" />
            <span>填入错轴示例</span>
          </button>
          <button
            type="button"
            onClick={handleCopyCurrent}
            className="inline-flex h-8 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2.5 text-xs font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)] sm:h-7 sm:px-2"
          >
            {copiedCurrent ? (
              <>
                <Check className="h-3.5 w-3.5 text-[var(--ok)]" />
                <span className="text-[var(--ok)]">已复制</span>
              </>
            ) : (
              <>
                <Copy className="h-3.5 w-3.5" />
                <span>复制当前口令</span>
              </>
            )}
          </button>
          {!isMobileSheet && (
            <button
              type="button"
              onClick={onClose}
              aria-label="关闭"
              className="inline-flex h-7 w-7 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-muted)] hover:text-[var(--ink)]"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          )}
        </div>
      </div>

      <div className="mt-2.5 space-y-2.5">
        <textarea
          rows={4}
          value={text}
          onChange={(e) => setText(e.target.value)}
          placeholder="粘贴排轴口令（如：祀战技 > 汤汤战技 > 别礼连携 > 祀终结 > 诀终结 > 别礼终结），主控普攻重击由引擎自动编织并对齐最早合法拍点..."
          className="w-full rounded border border-[var(--border)] bg-[var(--surface-subtle)]/55 p-2.5 text-base leading-relaxed text-[var(--ink)] focus:border-[var(--border-strong)] focus:outline-none sm:text-xs"
        />

        {parsed.program.length > 0 && (
          <div className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/65 p-2 text-xs">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="font-semibold text-[var(--ink)]">
                已识别 {parsed.program.length} 个按键拍点
              </span>
              {parsed.unparsedTokens.length > 0 && (
                <span className="text-[11px] text-[var(--warn)]">
                  忽略未识别词条：{parsed.unparsedTokens.join(", ")}
                </span>
              )}
            </div>
            <div className="mt-1.5 flex flex-wrap gap-1">
              {parsed.program.slice(0, 28).map((inst, idx) => (
                <span
                  key={inst.id}
                  className="rounded border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 text-[11px] font-medium text-[var(--ink)]"
                >
                  #{idx + 1} {formatInstructionToken(inst)}
                </span>
              ))}
              {parsed.program.length > 28 && (
                <span className="text-[11px] text-[var(--ink-muted)]">
                  ...共 {parsed.program.length} 步
                </span>
              )}
            </div>
            {previewMembers.length > 0 && (
              <div className="mt-2 border-t border-[var(--border-subtle)] pt-2">
                <SquadLineupStrip
                  members={previewMembers}
                  size="sm"
                  showWeapons={false}
                />
              </div>
            )}
          </div>
        )}

        {canSyncSquad && (
          <label className="flex items-center justify-between rounded border border-[var(--accent)]/55 bg-[var(--accent-bg)]/35 px-2.5 py-1.5 text-xs">
            <span className="text-[var(--ink)]">
              同步切换编队干员（含不在当前队伍中的{" "}
              <strong>{parsed.missingFromSquad.join("、")}</strong>）
            </span>
            <SwitchToggle
              checked={syncSquad}
              ariaLabel="同步切换编队干员"
              onChange={setSyncSquad}
            />
          </label>
        )}

        <div className="flex items-center justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            className="inline-flex h-9 items-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-3.5 text-xs font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)] sm:h-8 sm:px-3"
          >
            取消
          </button>
          <button
            type="button"
            disabled={parsed.program.length === 0}
            onClick={() => {
              onImportProgram({
                program: parsed.program,
                syncSquadOperators: canSyncSquad && syncSquad,
                mentionedOperators: parsed.mentionedOperators,
                detectedMainControl: parsed.detectedMainControl,
                detectedScenario: parsed.detectedScenario,
              });
              onClose();
            }}
            className="inline-flex h-9 items-center rounded bg-[var(--accent-bright)] px-3.5 text-xs font-bold text-[var(--accent-ink)] hover:brightness-95 disabled:opacity-45 sm:h-8 sm:px-3"
          >
            导入并对齐拍点
          </button>
        </div>
      </div>
    </div>
  );

  if (isMobileSheet && typeof document !== "undefined") {
    return createPortal(
      <div
        role="dialog"
        aria-modal="true"
        aria-label="排轴口令导入与导出"
        onClick={onClose}
        className="fixed inset-0 z-50 flex flex-col justify-end bg-black/50 backdrop-blur-[1.5px]"
      >
        <div
          data-ef-sheet-content="true"
          onClick={(e) => e.stopPropagation()}
          className="flex max-h-[86dvh] flex-col rounded-t-2xl border-t border-[var(--border-strong)] bg-[var(--surface)] shadow-2xl"
        >
          <div className="flex justify-center pt-2 pb-0.5">
            <span
              aria-hidden="true"
              className="h-1 w-10 rounded-full bg-[var(--border-strong)]"
            />
          </div>
          <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-4 py-2">
            <span className="text-xs font-semibold text-[var(--ink-secondary)]">
              口令导入与导出
            </span>
            <button
              type="button"
              onClick={onClose}
              aria-label="关闭"
              className="inline-flex h-7 w-7 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)]"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
          <div className="overflow-y-auto px-4 pt-3 pb-[max(1rem,env(safe-area-inset-bottom))]">
            {panelContent}
          </div>
        </div>
      </div>,
      document.body
    );
  }

  return panelContent;
}
