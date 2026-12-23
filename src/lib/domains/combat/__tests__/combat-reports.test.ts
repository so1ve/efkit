import { describe, expect, it } from "vitest";
import { resolveSquadLoadout } from "#lib/domains/combat/loadout";
import {
  formatAuditIssue,
  formatChargeStatus,
  formatDamageDelta,
  formatSpDeltaNote,
} from "#lib/i18n/combat-reports";
import { makeSyntheticSolution, stateForPreset } from "./test-helpers";

describe("combat report labels", () => {
  it("uses the actual SP change, including refunds", () => {
    expect(formatSpDeltaNote(200, 100)).toBe("-1格");
    expect(formatSpDeltaNote(200, 150)).toBe("-0.5格");
    expect(formatSpDeltaNote(100, 200)).toBe("+1格");
    expect(formatSpDeltaNote(100, 100, true)).toBe("受阻");
  });

  it("distinguishes new damage from an unchanged or absent baseline", () => {
    expect(formatDamageDelta(null, 100)).toBe("新增");
    expect(formatDamageDelta(null, 0)).toBe("—");
    expect(formatDamageDelta(0, 100)).toBe("+0.0%");
  });

  it("shows percentage points only for attainable efficiency margins", () => {
    const squad = resolveSquadLoadout(stateForPreset("cryst_si_last_rite").squad);
    const charge = makeSyntheticSolution(squad).chargeBySlot[0];
    expect(formatChargeStatus({ ...charge, marginPctPoints: 8.5 })).toContain("余 +8.5 百分点");
    expect(formatChargeStatus({ ...charge, status: "deficit", marginPctPoints: -12.3 }))
      .toContain("缺 12.3 百分点");
    expect(formatChargeStatus({ ...charge, status: "unreachable", requiredEff: 0 }))
      .toBe("无法靠充能补足");
    const issue = formatAuditIssue({ code: "charge_unreachable", severity: "error", operatorId: charge.operatorId });
    expect(issue.detail).toContain("固定回能不足");
    expect(issue.suggestion).toBeUndefined();
  });

  it("does not invent a press number for a timed-out hold", () => {
    const issue = formatAuditIssue({
      code: "action_blocked", severity: "error", actionKey: "hold",
      blockReason: { kind: "hold_timeout", hold_kind: "max_stacks" },
    });
    expect(issue.title).not.toContain("#0");
    expect(issue.detail).toContain("等待超时");
  });
});
