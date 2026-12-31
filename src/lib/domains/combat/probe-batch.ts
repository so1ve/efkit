import type {
  CombatSolveRequest,
  GearScope,
  TierKey,
  TierSolutionReport,
} from "./api.gen";
import { solveCombatAsync } from "./combat-worker-client";
import { resolveSquadLoadout } from "./loadout";
import type { ProgressionProfile } from "./progression";
import { analyzeSquadSynergy } from "./synergy/analyze";
import type { SquadSynergyReport } from "./synergy/types";
import type { SlotUserInput } from "./types";

export interface CombatProbeJob<TMeta> {
  readonly meta: TMeta;
  readonly label?: string;
  readonly squad: readonly [SlotUserInput, SlotUserInput, SlotUserInput, SlotUserInput];
  readonly request: CombatSolveRequest;
  readonly gearScope: GearScope;
}

export interface CombatProbeOutcome<TMeta> {
  readonly meta: TMeta;
  readonly solution: TierSolutionReport;
  readonly synergy: SquadSynergyReport | null;
  readonly feasible: boolean;
  readonly elapsedDps: number;
}

export function pickTierSolution(
  tiers: readonly TierSolutionReport[],
  preferredTier: TierKey = "standard",
): TierSolutionReport | null {
  return (
    tiers.find((t) => t.tier === preferredTier) ??
    tiers.find((t) => t.tier === "standard") ??
    tiers[0] ??
    null
  );
}

/**
 * Shared cancellation-safe sequential probe runner used by Box Auto-Team Builder
 * and Slot Substitute Finder. Streams evaluated outcomes as each candidate finishes.
 */
export async function runCombatProbeBatch<TMeta>(opts: {
  readonly jobs: readonly CombatProbeJob<TMeta>[];
  readonly progression: ProgressionProfile;
  readonly preferredTier?: TierKey;
  readonly isStale: () => boolean;
  readonly onBeforeJob?: (job: CombatProbeJob<TMeta>, index: number) => void;
  readonly onAfterJob?: (completed: number, total: number) => void;
  readonly onResult: (outcome: CombatProbeOutcome<TMeta>) => void;
}): Promise<void> {
  const { jobs, progression, preferredTier = "standard", isStale } = opts;
  let completed = 0;

  for (let i = 0; i < jobs.length; i += 1) {
    if (isStale()) return;
    const job = jobs[i];
    opts.onBeforeJob?.(job, i);

    const resp = await solveCombatAsync(job.request, {
      priority: "probe",
      isStale,
    });
    if (isStale()) return;

    completed += 1;
    opts.onAfterJob?.(completed, jobs.length);
    if (!resp) continue;

    const sol = pickTierSolution(resp.tiers, preferredTier);
    if (!sol) continue;

    const resolved = resolveSquadLoadout(
      job.squad,
      sol.squadLoadout,
      progression,
      job.gearScope,
    );
    const synergy = analyzeSquadSynergy(resolved, sol);
    opts.onResult({
      meta: job.meta,
      solution: sol,
      synergy,
      feasible: !sol.infeasibleReason && sol.elapsedDps > 0,
      elapsedDps: sol.elapsedDps,
    });
  }
}
