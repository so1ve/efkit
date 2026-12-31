import type { SegmentedOption } from "#lib/components/ui/SegmentedControl.svelte";
import type { ClueBalanceMode } from "#lib/domains/dijiang/types";

export const CLUE_MODE_OPTIONS: readonly SegmentedOption<ClueBalanceMode>[] = [
  { value: "balanced16", label: "1-6 均衡", title: "优先均衡 1-6 号线索，避开 7 号加成" },
  { value: "balanced17", label: "1-7 均衡", title: "全 1-7 号线索均衡分配" },
  { value: "custom", label: "自定义", title: "手动设置各线索权重" },
];

export const CLUE_TOLERANCE_OPTIONS: readonly SegmentedOption<number>[] = [
  { value: 0, label: "满速 0%" },
  { value: 0.02, label: "≤ 2%" },
  { value: 0.05, label: "≤ 5%" },
];
