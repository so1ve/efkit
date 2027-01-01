import type { InstructionActionKind } from "#lib/domains/combat/api.gen";
import { isSpecialAccentForm } from "#lib/domains/combat/forms.gen";

export interface OrbGhostColors {
  bg: string;
  border: string;
  dashed?: boolean;
}

export function resolveOrbGhostColors(
  action: InstructionActionKind,
  formId?: string,
): OrbGhostColors {
  if (action === "ultimate") {
    return { bg: "var(--skill-ult-bg)", border: "var(--skill-ult-border)" };
  }
  if (action === "combo") {
    return { bg: "var(--skill-combo-bg)", border: "var(--skill-combo-border)" };
  }
  if (action === "switch_controller") {
    return { bg: "var(--skill-switch-bg)", border: "var(--accent)" };
  }
  if (action === "plunge" || action === "pickup") {
    return { bg: "var(--skill-spec-bg)", border: "var(--skill-spec-border)" };
  }
  if (action === "hold") {
    return { bg: "var(--surface-subtle)", border: "var(--border-strong)", dashed: true };
  }
  if (isSpecialAccentForm(formId)) {
    return { bg: "var(--skill-spec-bg)", border: "var(--skill-spec-border)" };
  }
  return { bg: "var(--skill-battle-bg)", border: "var(--skill-battle-border)" };
}
