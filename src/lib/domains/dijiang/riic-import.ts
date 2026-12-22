import {
  OPERATOR_META,
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import { clampInt } from "#lib/utils/math";
import {
  sanitizeDijiangConfig,
  type Category,
  type DijiangConfig,
  type MfgKind,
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

function normalizeOperators(list: unknown): RosterSolverEntry[] {
  if (!Array.isArray(list)) return [];
  const seen = new Set<OperatorId>();
  const out: RosterSolverEntry[] = [];
  for (const item of list) {
    if (!item || typeof item !== "object" || Array.isArray(item)) continue;
    const rec = item as Record<string, unknown>;
    const id =
      resolveOperatorId(typeof rec.id === "string" ? rec.id : undefined) ??
      resolveOperatorId(typeof rec.charId === "string" ? rec.charId : undefined) ??
      resolveOperatorId(typeof rec.name === "string" ? rec.name : undefined);
    if (!id || seen.has(id)) continue;
    seen.add(id);
    const elite = clampInt(rec.elite, 0, 4, 4);
    const nodes = Array.isArray(rec.latestSpaceshipSkillNodes)
      ? rec.latestSpaceshipSkillNodes.filter(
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

  if (!raw || typeof raw !== "object") return null;
  const obj = raw as Record<string, unknown>;

  if (obj.kind === "efkit-archive") return null;

  const hasTopLevelConfig =
    obj.levels !== undefined ||
    obj.mfg !== undefined ||
    obj.grow !== undefined ||
    obj.priority !== undefined ||
    obj.cluePolicy !== undefined ||
    obj.objective !== undefined ||
    obj.weights !== undefined ||
    obj.locks !== undefined;

  if (Array.isArray(obj.operators) && (obj.version === 2 || hasTopLevelConfig)) {
    const operators = normalizeOperators(obj.operators);
    const normalizedObj: Record<string, unknown> = { ...obj };
    const parsedMfg = parseMfg(obj.mfg);
    if (parsedMfg) normalizedObj.mfg = parsedMfg;
    const parsedPriority = parsePriority(obj.priority);
    if (parsedPriority) normalizedObj.priority = parsedPriority;
    const configPatch = sanitizeDijiangConfig(normalizedObj);
    return {
      operators,
      configPatch,
      summary: `已导入完整配置（${operators.length} 名干员）`,
    };
  }

  if (Array.isArray(obj.operators)) {
    const operators = normalizeOperators(obj.operators);
    if (operators.length === 0 && obj.operators.length > 0) {
      return null;
    }

    if (obj.options && typeof obj.options === "object" && !Array.isArray(obj.options)) {
      const opt = obj.options as Record<string, unknown>;
      const configPatch: Partial<DijiangConfig> = {};

      const mfg = parseMfg(opt.mfg);
      if (mfg) configPatch.mfg = mfg;

      if (opt.levels && typeof opt.levels === "object" && !Array.isArray(opt.levels)) {
        const lv = opt.levels as Record<string, unknown>;
        configPatch.levels = {
          center: clampInt(lv.center, 1, 5, 5),
          mfg1: clampInt(lv.mfg1, 1, 3, 3),
          mfg2: clampInt(lv.mfg2, 1, 3, 3),
          grow: clampInt(lv.grow, 0, 3, 3),
          guest: clampInt(lv.guest, 0, 3, 3),
        };
      }

      if (opt.grow && typeof opt.grow === "object" && !Array.isArray(opt.grow)) {
        const g = opt.grow as Record<string, unknown>;
        configPatch.grow = {
          crystal: clampInt(g["晶植"] ?? g.crystal, 0, 9, 9),
          fungus: clampInt(g["菌类"] ?? g.fungus, 0, 9, 0),
          mineral: clampInt(g["矿物"] ?? g.mineral, 0, 9, 0),
        };
      }

      const priority = parsePriority(opt.priority);
      if (priority) configPatch.priority = priority;

      if (typeof opt.assist === "boolean") {
        configPatch.assist = opt.assist;
      }

      return {
        operators,
        configPatch,
        summary: `已兼容导入 RIIC-Web 存档（${operators.length} 名干员与设施配置）`,
      };
    }

    if (operators.length === 0) return null;
    return {
      operators,
      summary: `已导入干员名册（${operators.length} 名干员）`,
    };
  }

  return null;
}
