import {
  OPERATOR_META,
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import { clampInt } from "#lib/utils/math";
import {
  clampGrowAllocation,
  defaultDijiangConfig,
  hasDuplicateRoomLocks,
  sanitizeCluePolicy,
  sanitizeLocks,
  type Category,
  type DijiangConfig,
  type FacilityLevels,
  type GrowAllocation,
  type MfgKind,
  type ObjectiveWeights,
  type RosterSolverEntry,
} from "./types";

export interface RiicImportResult {
  operators?: RosterSolverEntry[];
  configPatch?: Partial<DijiangConfig>;
  summary: string;
}

const CAT_MAP: Record<string, Category> = {
  clue: "clue",
  "线索": "clue",
  op_exp: "op_exp",
  "干员经验": "op_exp",
  wp_exp: "wp_exp",
  "武器经验": "wp_exp",
  grow: "grow",
  "培养": "grow",
};

function isPlainObject(value: unknown): value is Record<string, unknown> {
  return Boolean(value) && typeof value === "object" && !Array.isArray(value);
}

function hasFiniteNumber(value: unknown): boolean {
  return typeof value === "number" && Number.isFinite(value);
}

function parseMfg(raw: unknown): [MfgKind, MfgKind] | null {
  if (raw === "1干员1武器") return ["op_exp", "wp_exp"];
  if (raw === "2干员") return ["op_exp", "op_exp"];
  if (raw === "2武器") return ["wp_exp", "wp_exp"];
  if (
    Array.isArray(raw) &&
    raw.length === 2 &&
    (raw[0] === "op_exp" || raw[0] === "wp_exp") &&
    (raw[1] === "op_exp" || raw[1] === "wp_exp")
  ) {
    return [raw[0], raw[1]];
  }
  return null;
}

function parsePriority(raw: unknown): Category[] | null {
  if (!Array.isArray(raw)) return null;
  const out: Category[] = [];
  const seen = new Set<Category>();
  for (const item of raw) {
    const mapped = CAT_MAP[String(item)];
    if (mapped && !seen.has(mapped)) {
      seen.add(mapped);
      out.push(mapped);
    }
  }
  return out.length === 4 ? out : null;
}

function parseLevels(raw: unknown): FacilityLevels | null {
  if (!isPlainObject(raw)) return null;
  const hasAny =
    hasFiniteNumber(raw.center) ||
    hasFiniteNumber(raw.mfg1) ||
    hasFiniteNumber(raw.mfg2) ||
    hasFiniteNumber(raw.grow) ||
    hasFiniteNumber(raw.guest);
  if (!hasAny) return null;
  const defaults = defaultDijiangConfig().levels;
  return {
    center: clampInt(raw.center, 1, 5, defaults.center),
    mfg1: clampInt(raw.mfg1, 1, 3, defaults.mfg1),
    mfg2: clampInt(raw.mfg2, 1, 3, defaults.mfg2),
    grow: clampInt(raw.grow, 0, 3, defaults.grow),
    guest: clampInt(raw.guest, 0, 3, defaults.guest),
  };
}

function parseGrow(raw: unknown, maxPlots: number): GrowAllocation | null {
  if (!isPlainObject(raw)) return null;
  const rawCrystal = raw["晶植"] ?? raw.crystal;
  const rawFungus = raw["菌类"] ?? raw.fungus;
  const rawMineral = raw["矿物"] ?? raw.mineral;
  if (
    !hasFiniteNumber(rawCrystal) &&
    !hasFiniteNumber(rawFungus) &&
    !hasFiniteNumber(rawMineral)
  ) {
    return null;
  }
  return clampGrowAllocation(
    {
      crystal: clampInt(rawCrystal, 0, 9, 0),
      fungus: clampInt(rawFungus, 0, 9, 0),
      mineral: clampInt(rawMineral, 0, 9, 0),
    },
    maxPlots,
  );
}

function parseWeights(raw: unknown): ObjectiveWeights | null {
  if (!isPlainObject(raw)) return null;
  const defaults = defaultDijiangConfig().weights;
  const validNonNeg = (v: unknown) => typeof v === "number" && Number.isFinite(v) && v >= 0;
  if (
    !validNonNeg(raw.clue) &&
    !validNonNeg(raw.op_exp) &&
    !validNonNeg(raw.wp_exp) &&
    !validNonNeg(raw.grow)
  ) {
    return null;
  }
  return {
    clue: validNonNeg(raw.clue) ? (raw.clue as number) : defaults.clue,
    op_exp: validNonNeg(raw.op_exp) ? (raw.op_exp as number) : defaults.op_exp,
    wp_exp: validNonNeg(raw.wp_exp) ? (raw.wp_exp as number) : defaults.wp_exp,
    grow: validNonNeg(raw.grow) ? (raw.grow as number) : defaults.grow,
  };
}

function normalizeOperators(list: unknown): RosterSolverEntry[] {
  if (!Array.isArray(list)) return [];
  const seen = new Set<OperatorId>();
  const out: RosterSolverEntry[] = [];
  for (const item of list) {
    if (!isPlainObject(item)) continue;
    const id =
      resolveOperatorId(typeof item.id === "string" ? item.id : undefined) ??
      resolveOperatorId(typeof item.charId === "string" ? item.charId : undefined) ??
      resolveOperatorId(typeof item.name === "string" ? item.name : undefined);
    if (!id || seen.has(id)) continue;
    seen.add(id);
    const elite = clampInt(item.elite, 0, 4, 4);
    const nodes = Array.isArray(item.latestSpaceshipSkillNodes)
      ? item.latestSpaceshipSkillNodes.filter(
          (x): x is string => typeof x === "string" && x.length > 0,
        )
      : undefined;
    const entry: RosterSolverEntry = {
      id,
      name: OPERATOR_META[id].name,
      elite,
      ...(nodes ? { latestSpaceshipSkillNodes: nodes } : {}),
    };
    out.push(entry);
  }
  return out;
}

function extractConfigPatch(
  source: Record<string, unknown>,
  allowExtendedFields: boolean,
): Partial<DijiangConfig> | null {
  const patch: Partial<DijiangConfig> = {};

  if (source.levels !== undefined) {
    const levels = parseLevels(source.levels);
    if (levels) patch.levels = levels;
  }

  if (source.mfg !== undefined) {
    const mfg = parseMfg(source.mfg);
    if (mfg) patch.mfg = mfg;
  }

  if (source.grow !== undefined) {
    const maxPlots = patch.levels ? patch.levels.grow * 3 : 9;
    const grow = parseGrow(source.grow, maxPlots);
    if (grow) patch.grow = grow;
  }

  if (source.priority !== undefined) {
    const priority = parsePriority(source.priority);
    if (priority) patch.priority = priority;
  }

  if (typeof source.assist === "boolean") {
    patch.assist = source.assist;
  }

  if (allowExtendedFields) {
    if (source.objective === "lexicographic" || source.objective === "weighted") {
      patch.objective = source.objective;
    }
    if (source.weights !== undefined) {
      const weights = parseWeights(source.weights);
      if (weights) patch.weights = weights;
    }
    if (isPlainObject(source.cluePolicy)) {
      patch.cluePolicy = sanitizeCluePolicy(
        source.cluePolicy,
        defaultDijiangConfig().cluePolicy,
      );
    }
    if (source.locks !== undefined) {
      if (!Array.isArray(source.locks) || hasDuplicateRoomLocks(source.locks)) {
        return null;
      }
      patch.locks = sanitizeLocks(
        source.locks,
        patch.levels ?? defaultDijiangConfig().levels,
      );
    }
  }

  return patch;
}

/**
 * Pure import adapter for:
 * 1) Bare operator arrays `[{ name/id, elite, ... }]`
 * 2) Native workspace JSON (`version: 2` or top-level dijiang config fields + `operators`)
 * 3) RIIC-Web `endfield-workspace.json` (`operators` + `options.{mfg, levels, grow, priority, assist}`)
 * 4) RIIC-Web `endfield-roster.json` (`{ operators: [...] }`)
 */
export function parseRiicWebImport(raw: unknown): RiicImportResult | null {
  if (Array.isArray(raw)) {
    const operators = normalizeOperators(raw);
    if (operators.length === 0) return null;
    return {
      operators,
      summary: `已导入干员名册（${operators.length} 名干员）`,
    };
  }

  if (!isPlainObject(raw)) return null;
  if (raw.kind === "efkit-archive") return null;
  if (!Array.isArray(raw.operators)) return null;

  const operators = normalizeOperators(raw.operators);
  if (raw.operators.length > 0 && operators.length === 0) {
    return null;
  }

  const hasTopLevelConfig =
    raw.levels !== undefined ||
    raw.mfg !== undefined ||
    raw.grow !== undefined ||
    raw.priority !== undefined ||
    raw.cluePolicy !== undefined ||
    raw.objective !== undefined ||
    raw.weights !== undefined ||
    raw.locks !== undefined ||
    typeof raw.assist === "boolean";

  if (hasTopLevelConfig) {
    const configPatch = extractConfigPatch(raw, true);
    if (configPatch === null) return null;
    const hasPatch = Object.keys(configPatch).length > 0;
    if (operators.length === 0 && !hasPatch) return null;
    return {
      ...(operators.length > 0 ? { operators } : {}),
      ...(hasPatch ? { configPatch } : {}),
      summary: hasPatch
        ? `已导入完整配置（${operators.length} 名干员）`
        : `已导入干员名册（${operators.length} 名干员）`,
    };
  }

  if (isPlainObject(raw.options)) {
    const configPatch = extractConfigPatch(raw.options, false);
    if (configPatch === null) return null;
    const hasPatch = Object.keys(configPatch).length > 0;
    if (operators.length === 0 && !hasPatch) return null;
    return {
      ...(operators.length > 0 ? { operators } : {}),
      ...(hasPatch ? { configPatch } : {}),
      summary: hasPatch
        ? `已兼容导入 RIIC-Web 存档（${operators.length} 名干员与设施配置）`
        : `已导入干员名册（${operators.length} 名干员）`,
    };
  }

  if (operators.length === 0) return null;
  return {
    operators,
    summary: `已导入干员名册（${operators.length} 名干员）`,
  };
}
