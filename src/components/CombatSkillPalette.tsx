import { Clock, Layers, Package } from "lucide-react";
import {
  buildOperatorPaletteMoves,
  resolveCueSkillIcon,
  type HoldKind,
  type InstructionActionKind,
  type OperatorPaletteReport,
  type TimelineActionKind,
} from "../lib/combat";
import { clearEfkitDrag, startEfkitDrag } from "../lib/dnd";
import { OperatorAvatar } from "./OperatorAvatar";

export function paletteChipStyle(kind: TimelineActionKind): string {
  switch (kind) {
    case "ultimate_skill":
    case "ultimate_p2":
      return "border-[#d8b11e] bg-[#211f19] text-[#f7db5a]";
    case "combo_skill":
      return "border-[#26966b] bg-[#172821] text-[#6ee7b7]";
    case "plunging_attack":
    case "liino_toggle":
    case "stance_cancel":
    case "field_pickup":
      return "border-[#b55e28] bg-[#281c16] text-[#fdba74]";
    case "wait_sp":
      return "border-dashed border-[var(--border-strong)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)]";
    default:
      return "border-[#3b6998] bg-[#1a2430] text-[#93c5fd]";
  }
}

export function SkillPaletteRows({
  squadNames,
  paletteBySlot,
  mainControlOp,
  onInsertMove,
  onInsertHold,
}: {
  squadNames: readonly string[];
  paletteBySlot?: readonly OperatorPaletteReport[];
  mainControlOp: string;
  onInsertMove: (
    operatorName: string,
    action: InstructionActionKind,
    formId?: string
  ) => void;
  onInsertHold: (holdKind: HoldKind, holdMs?: number) => void;
}) {
  const hasDamagePool = (paletteBySlot ?? []).some((p) => p.hasDamagePool);

  return (
    <div className="flex flex-wrap items-center gap-x-3 gap-y-1.5">
      {squadNames.filter(Boolean).map((opName) => {
        const palReport = paletteBySlot?.find(
          (p) => p.operatorName === opName
        );
        const moves = buildOperatorPaletteMoves(
          opName,
          opName === mainControlOp,
          squadNames,
          palReport
        );
        return (
          <div
            key={`palette-${opName}`}
            className="inline-flex flex-wrap items-center gap-1"
          >
            <span className="inline-flex shrink-0 items-center gap-1 pr-0.5 text-xs font-bold text-[var(--ink)]">
              <OperatorAvatar name={opName} size="xs" />
              <span>{opName}</span>
            </span>
            {moves.map((m) => {
              const iconSrc = resolveCueSkillIcon(
                opName,
                m.action,
                m.formId,
                m.label
              );
              return (
                <button
                  key={`${opName}-${m.action}-${m.formId ?? "base"}`}
                  type="button"
                  draggable
                  onDragStart={(e) =>
                    startEfkitDrag(
                      e,
                      {
                        channel: "combat-step",
                        mode: "new",
                        operatorName: opName,
                        kind: m.visualKind,
                        action: m.action,
                        formId: m.formId,
                      },
                      { kind: "orb", actionKind: m.visualKind }
                    )
                  }
                  onDragEnd={clearEfkitDrag}
                  onClick={() => onInsertMove(opName, m.action, m.formId)}
                  title={`插入 ${opName} ${m.label}（主控平A连段由引擎后台自动持续编织）`}
                  className={`inline-flex h-7 shrink-0 cursor-grab select-none items-center gap-1 whitespace-nowrap rounded-full border px-2 text-[11px] font-bold transition-transform hover:brightness-110 active:scale-95 active:cursor-grabbing ${paletteChipStyle(
                    m.visualKind
                  )}`}
                >
                  {m.action === "pickup" ? (
                    <Package className="h-3.5 w-3.5" />
                  ) : (
                    <img
                      src={iconSrc}
                      alt=""
                      loading="lazy"
                      draggable={false}
                      className="h-4 w-4 select-none object-contain"
                    />
                  )}
                  <span>{m.label}</span>
                </button>
              );
            })}
          </div>
        );
      })}

      {/* Intentional Semantic Hold Nodes (only for deliberate waiting!) */}
      <div className="ml-auto flex flex-wrap items-center gap-1.5">
        <button
          type="button"
          onClick={() => onInsertHold("max_stacks")}
          title="刻意憋技能直到敌方叠满 4 层法术附着或破防"
          className="inline-flex h-7 items-center gap-1 rounded-full border border-dashed border-[var(--border-strong)] bg-[var(--surface)] px-2 text-[11px] font-semibold text-[var(--ink-secondary)] hover:border-[var(--ink)] hover:text-[var(--ink)]"
        >
          <Layers className="h-3 w-3" />
          <span>等满层</span>
        </button>

        {hasDamagePool && (
          <button
            type="button"
            onClick={() => onInsertHold("pool_settle")}
            title="等待当前真伤记录池自然到期结算"
            className="inline-flex h-7 items-center gap-1 rounded-full border border-dashed border-[var(--cat-op)]/75 bg-[var(--surface)] px-2 text-[11px] font-semibold text-[var(--ink)] hover:border-[var(--cat-op)]"
          >
            <Clock className="h-3 w-3 text-[var(--cat-op)]" />
            <span>等笔意结算</span>
          </button>
        )}

        <button
          type="button"
          onClick={() => onInsertHold("custom_duration", 1500)}
          title="插入自定义停手等待节点（可在检视栏修改秒数）"
          className="inline-flex h-7 items-center gap-1 rounded-full border border-dashed border-[var(--border-strong)] bg-[var(--surface)] px-2 text-[11px] font-semibold text-[var(--ink-secondary)] hover:border-[var(--ink)] hover:text-[var(--ink)]"
        >
          <Clock className="h-3 w-3" />
          <span>自定义停手</span>
        </button>
      </div>
    </div>
  );
}
