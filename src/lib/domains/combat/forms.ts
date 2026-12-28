import { OPERATOR_ID, type OperatorId } from "#lib/domains/operators/operators.gen";
import type { InstructionActionKind, SkillSlotKey } from "./api.gen";

export type FormIconSlot =
  | "battle"
  | "battle_sub1"
  | "battle_sub2"
  | "combo"
  | "ult_sub"
  | "pickup";

export interface OperatorFormSpec {
  readonly operatorId: OperatorId;
  readonly action: InstructionActionKind;
  readonly skillSlot: SkillSlotKey;
  readonly variantKey: string;
  readonly formId?: string;
  readonly iconSlot: FormIconSlot;
  readonly shortToken: string;
  readonly isSpecialAccent?: boolean;
  readonly isMicroToggle?: boolean;
}

/**
 * Single source of truth for operator derived forms, variant keys, icon slots,
 * compact blueprint tokens, palette accent styling, and playbook micro-toggles.
 */
export const OPERATOR_FORM_SPECS: readonly OperatorFormSpec[] = [
  {
    operatorId: OPERATOR_ID.arcane,
    action: "battle",
    skillSlot: "battle",
    variantKey: "arcane_detonate",
    formId: "arcane_detonate",
    iconSlot: "battle_sub1",
    shortToken: "引爆",
    isSpecialAccent: true,
  },
  {
    operatorId: OPERATOR_ID.arcane,
    action: "ultimate",
    skillSlot: "ultimate",
    variantKey: "arcane_ult_p2",
    formId: "ult_p2",
    iconSlot: "ult_sub",
    shortToken: "二段",
  },
  {
    operatorId: OPERATOR_ID.ardelia,
    action: "pickup",
    skillSlot: "battle",
    variantKey: "ardelia_pickup",
    iconSlot: "pickup",
    shortToken: "拾取",
  },
  {
    operatorId: OPERATOR_ID.argent_flow,
    action: "battle",
    skillSlot: "battle",
    variantKey: "argent_flow_benting",
    formId: "argent_flow_benting",
    iconSlot: "battle_sub1",
    shortToken: "奔霆",
    isSpecialAccent: true,
  },
  {
    operatorId: OPERATOR_ID.camille,
    action: "battle",
    skillSlot: "battle",
    variantKey: "camille_hunt",
    formId: "camille_hunt",
    iconSlot: "combo",
    shortToken: "追猎",
  },
  {
    operatorId: OPERATOR_ID.kay,
    action: "pickup",
    skillSlot: "battle",
    variantKey: "kay_pickup",
    iconSlot: "pickup",
    shortToken: "拾取",
  },
  {
    operatorId: OPERATOR_ID.liino,
    action: "battle",
    skillSlot: "battle",
    variantKey: "liino_cancel",
    formId: "liino_cancel",
    iconSlot: "battle_sub1",
    shortToken: "中止",
    isSpecialAccent: true,
    isMicroToggle: true,
  },
  {
    operatorId: OPERATOR_ID.mifu,
    action: "battle",
    skillSlot: "battle",
    variantKey: "mifu_s2",
    formId: "mifu_s2",
    iconSlot: "battle_sub1",
    shortToken: "追形",
  },
  {
    operatorId: OPERATOR_ID.mifu,
    action: "battle",
    skillSlot: "battle",
    variantKey: "mifu_s3",
    formId: "mifu_s3",
    iconSlot: "battle_sub2",
    shortToken: "开天",
  },
  {
    operatorId: OPERATOR_ID.mimino,
    action: "battle",
    skillSlot: "battle",
    variantKey: "mimino_cancel",
    formId: "mimino_cancel",
    iconSlot: "battle_sub1",
    shortToken: "肃清",
    isSpecialAccent: true,
  },
  {
    operatorId: OPERATOR_ID.purrchena,
    action: "battle",
    skillSlot: "battle",
    variantKey: "purrchena_headbutt",
    formId: "purrchena_headbutt",
    iconSlot: "battle_sub1",
    shortToken: "头槌",
    isSpecialAccent: true,
  },
  {
    operatorId: OPERATOR_ID.rossi,
    action: "combo",
    skillSlot: "combo",
    variantKey: "rossi_combo_p2",
    formId: "rossi_combo_p2",
    iconSlot: "combo",
    shortToken: "二段连携",
  },
  {
    operatorId: OPERATOR_ID.si,
    action: "battle",
    skillSlot: "battle",
    variantKey: "si_ink_open",
    formId: "si_ink_open",
    iconSlot: "battle_sub1",
    shortToken: "起墨",
    isMicroToggle: true,
  },
  {
    operatorId: OPERATOR_ID.si,
    action: "battle",
    skillSlot: "battle",
    variantKey: "si_ink_close",
    formId: "si_ink_close",
    iconSlot: "battle_sub1",
    shortToken: "收笔",
    isSpecialAccent: true,
    isMicroToggle: true,
  },
];

const FORM_SPEC_BY_ID = new Map<string, OperatorFormSpec>(
  OPERATOR_FORM_SPECS.filter((s): s is OperatorFormSpec & { formId: string } =>
    Boolean(s.formId),
  ).map((s) => [s.formId, s]),
);

export const PICKUP_OPERATOR_IDS: ReadonlySet<OperatorId> = new Set(
  OPERATOR_FORM_SPECS.filter((s) => s.action === "pickup").map((s) => s.operatorId),
);

export function getOperatorFormSpec(
  formId: string | null | undefined,
): OperatorFormSpec | undefined {
  if (!formId) return undefined;
  return FORM_SPEC_BY_ID.get(formId.trim());
}

export function isSpecialAccentForm(formId: string | null | undefined): boolean {
  return Boolean(getOperatorFormSpec(formId)?.isSpecialAccent);
}

export function isMicroToggleForm(formId: string | null | undefined): boolean {
  return Boolean(getOperatorFormSpec(formId)?.isMicroToggle);
}
