import type { SelectOption } from "#lib/components/ui/SelectMenu.svelte";
import type {
  CueConditionKind,
  EnemyBadgeEntry,
  HoldKind,
  InstructionActionKind,
} from "#lib/domains/combat/api.gen";
import { ELEMENT_COLORS } from "#lib/domains/combat/catalog";
import { HOLD_KIND_LABELS } from "#lib/i18n/combat-core";

export const CUE_OPTION_DESCRIPTIONS: Record<CueConditionKind, string> = {
  on_ready: "自动等待技力、冷却或连携条件满足",
  after_final_strike: "等主控打出指定次数重击后再施放",
  at_inflict_stacks: "等主目标元素附着叠满指定层数",
  at_break_stacks: "等主目标破防叠满指定层数",
  inside_field: "等场上水阵或领域激活后再施放",
  immediate: "不做额外等待，未就绪时直接报受阻",
};

export const HOLD_OPTION_DESCRIPTIONS: Record<HoldKind, string> = {
  max_stacks: "持续等待直到目标元素附着或破防叠满 4 层",
  pool_settle: "等待场上笔意录伤池结算完毕",
  custom_duration: "暂缓按技，主控持续平A 指定秒数",
};

export const HOLD_OPTIONS: readonly SelectOption<HoldKind>[] = (
  ["max_stacks", "pool_settle", "custom_duration"] as const
).map((value) => ({
  value,
  label: HOLD_KIND_LABELS[value],
  description: HOLD_OPTION_DESCRIPTIONS[value],
}));

export function actionAccentColor(action: InstructionActionKind): string {
  switch (action) {
    case "battle":
      return "var(--auto)";
    case "combo":
      return "var(--ok)";
    case "ultimate":
      return "var(--accent)";
    case "plunge":
      return "var(--warn)";
    case "pickup":
      return "var(--skill-spec-border)";
    case "switch_controller":
      return "var(--accent)";
    case "hold":
      return "var(--border-strong)";
  }
}

export function enemyBadgeToneColor(entry: EnemyBadgeEntry): string {
  switch (entry.kind) {
    case "inflict":
      return ELEMENT_COLORS[entry.elem];
    case "burning":
      return ELEMENT_COLORS.Fire;
    case "conduct":
      return ELEMENT_COLORS.Pulse;
    case "frozen":
      return ELEMENT_COLORS.Cryst;
    case "corrupt":
      return ELEMENT_COLORS.Natural;
    case "armor_break":
    case "stagger":
    case "fracture":
      return "var(--warn)";
    case "attachment":
    case "field":
    case "damage_pool":
      return "var(--auto)";
  }
}

export function formatSlackDuration(ms: number): string {
  return ms >= 1000 ? `${(ms / 1000).toFixed(1)}s` : `${ms}ms`;
}

export function spSegmentFillPct(sp: number, segIndex: number): number {
  return Math.max(0, Math.min(100, sp - segIndex * 100));
}
