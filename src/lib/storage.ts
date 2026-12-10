import { CATALOG_BY_NAME, createMaxedRoster } from "./game-data";
import type { Category, MfgKind, RosterEntry, WorkspaceConfig } from "./types";

const STORAGE_KEY = "dijiang:solver:workspace:v2";

export function defaultWorkspace(): WorkspaceConfig {
  return {
    version: 2,
    operators: createMaxedRoster(),
    levels: { center: 5, mfg1: 3, mfg2: 3, grow: 3, guest: 3 },
    mfg: ["op_exp", "wp_exp"],
    grow: { crystal: 9, fungus: 0, mineral: 0 },
    priority: ["clue", "op_exp", "wp_exp", "grow"],
    objective: "lexicographic",
    weights: { clue: 1.0, op_exp: 1.0, wp_exp: 1.0, grow: 0.5 },
    assist: false,
    cluePolicy: {
      mode: "balanced16",
      weights: [1, 1, 1, 1, 1, 1, 0],
      speed_tolerance: 0,
      snipe_clues: [],
      snipe_mode: "zero_loss",
    },
    locks: [],
  };
}

export function loadWorkspace(): WorkspaceConfig {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return defaultWorkspace();
    return parseImportedJson(raw, defaultWorkspace()).config;
  } catch {
    return defaultWorkspace();
  }
}

export function saveWorkspace(config: WorkspaceConfig): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(config));
  } catch {
    // Ignore storage quota errors
  }
}

function normalizeOperators(list: unknown): RosterEntry[] {
  if (!Array.isArray(list)) return [];
  const seen = new Set<string>();
  const out: RosterEntry[] = [];
  for (const item of list) {
    if (!item || typeof item !== "object") continue;
    const rec = item as Record<string, unknown>;
    const name = typeof rec.name === "string" ? rec.name.trim() : "";
    if (!name || seen.has(name) || !CATALOG_BY_NAME.has(name)) continue;
    seen.add(name);
    const eliteRaw = typeof rec.elite === "number" ? Math.round(rec.elite) : 4;
    const elite = Math.max(0, Math.min(4, eliteRaw));
    const nodes = Array.isArray(rec.latestSpaceshipSkillNodes)
      ? rec.latestSpaceshipSkillNodes.filter((x): x is string => typeof x === "string")
      : undefined;
    out.push(nodes ? { name, elite, latestSpaceshipSkillNodes: nodes } : { name, elite });
  }
  return out;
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
  if (Array.isArray(raw) && raw.length === 2) {
    const ok = raw.every((x) => x === "op_exp" || x === "wp_exp");
    if (ok) return [raw[0] as MfgKind, raw[1] as MfgKind];
  }
  return null;
}

/**
 * Supports importing:
 * 1) Our native WorkspaceConfig (version: 2)
 * 2) RIIC-Web's endfield-workspace.json (version: 1, options.mfg / options.grow / options.levels)
 * 3) RIIC-Web's endfield-roster.json ({ operators: [...] })
 * 4) Raw operator array [{ name, elite, ... }]
 */
export function parseImportedJson(
  text: string,
  base: WorkspaceConfig
): { config: WorkspaceConfig; summary: string } {
  const parsed = JSON.parse(text) as unknown;

  // Case A: bare array of operators
  if (Array.isArray(parsed)) {
    const operators = normalizeOperators(parsed);
    if (!operators.length) throw new Error("JSON 数组中没有识别到有效的终末地干员");
    return {
      config: { ...base, operators },
      summary: `已导入干员名册（${operators.length} 名干员）`,
    };
  }

  if (!parsed || typeof parsed !== "object") {
    throw new Error("不支持的 JSON 格式");
  }
  const obj = parsed as Record<string, unknown>;

  // Case B: our native v2 workspace
  if (obj.version === 2 && Array.isArray(obj.operators)) {
    const operators = normalizeOperators(obj.operators);
    const levels = (obj.levels ?? base.levels) as WorkspaceConfig["levels"];
    const mfg = parseMfg(obj.mfg) ?? base.mfg;
    const grow = (obj.grow ?? base.grow) as WorkspaceConfig["grow"];
    const priority = Array.isArray(obj.priority)
      ? (obj.priority.map((c) => CAT_MAP[String(c)]).filter(Boolean) as Category[])
      : base.priority;
    const rawClue = (obj.cluePolicy ?? base.cluePolicy) as Record<string, unknown>;
    const rawMode = String(rawClue.mode ?? "balanced16");
    const normMode =
      rawMode === "balanced_1_6" || rawMode === "balanced16"
        ? "balanced16"
        : rawMode === "balanced_1_7" || rawMode === "balanced17"
          ? "balanced17"
          : "custom";
    const rawSnipeMode = String(rawClue.snipe_mode ?? "zero_loss");
    const normSnipeMode =
      rawSnipeMode === "light" || rawSnipeMode === "strong" ? rawSnipeMode : "zero_loss";
    const normSnipeClues = Array.isArray(rawClue.snipe_clues)
      ? rawClue.snipe_clues
          .map((x) => Math.round(Number(x)))
          .filter((x) => Number.isInteger(x) && x >= 1 && x <= 7)
      : [];
    const cluePolicy: WorkspaceConfig["cluePolicy"] = {
      mode: normMode,
      weights: Array.isArray(rawClue.weights) && rawClue.weights.length === 7
        ? (rawClue.weights.map((x) => Number(x) || 0) as WorkspaceConfig["cluePolicy"]["weights"])
        : base.cluePolicy.weights,
      speed_tolerance: Number(rawClue.speed_tolerance) || 0,
      snipe_clues: [...new Set(normSnipeClues)],
      snipe_mode: normSnipeMode,
    };
    const weights = (obj.weights ?? base.weights) as WorkspaceConfig["weights"];
    const locks = Array.isArray(obj.locks) ? (obj.locks as WorkspaceConfig["locks"]) : [];
    return {
      config: {
        version: 2,
        operators,
        levels: {
          center: clampInt(levels.center, 1, 5, 5),
          mfg1: clampInt(levels.mfg1, 1, 3, 3),
          mfg2: clampInt(levels.mfg2, 1, 3, 3),
          grow: clampInt(levels.grow, 0, 3, 3),
          guest: clampInt(levels.guest, 0, 3, 3),
        },
        mfg,
        grow: {
          crystal: clampInt(grow.crystal, 0, 9, 9),
          fungus: clampInt(grow.fungus, 0, 9, 0),
          mineral: clampInt(grow.mineral, 0, 9, 0),
        },
        priority: priority.length === 4 ? priority : base.priority,
        objective: obj.objective === "weighted" ? "weighted" : "lexicographic",
        weights,
        assist: Boolean(obj.assist),
        cluePolicy,
        locks,
      },
      summary: `已导入完整配置（${operators.length} 名干员）`,
    };
  }

  // Case C: RIIC-Web v1 workspace or roster export
  if (Array.isArray(obj.operators)) {
    const operators = normalizeOperators(obj.operators);
    if (!operators.length && obj.operators.length > 0) {
      throw new Error("未在文件中识别到有效的终末地干员名称");
    }
    const next: WorkspaceConfig = { ...base, operators };
    if (obj.options && typeof obj.options === "object") {
      const opt = obj.options as Record<string, unknown>;
      const mfg = parseMfg(opt.mfg);
      if (mfg) next.mfg = mfg;
      if (opt.levels && typeof opt.levels === "object") {
        const lv = opt.levels as Record<string, unknown>;
        next.levels = {
          center: clampInt(lv.center, 1, 5, next.levels.center),
          mfg1: clampInt(lv.mfg1, 1, 3, next.levels.mfg1),
          mfg2: clampInt(lv.mfg2, 1, 3, next.levels.mfg2),
          grow: clampInt(lv.grow, 0, 3, next.levels.grow),
          guest: clampInt(lv.guest, 0, 3, next.levels.guest),
        };
      }
      if (opt.grow && typeof opt.grow === "object") {
        const g = opt.grow as Record<string, unknown>;
        next.grow = {
          crystal: clampInt(g["晶植"] ?? g.crystal, 0, 9, next.grow.crystal),
          fungus: clampInt(g["菌类"] ?? g.fungus, 0, 9, next.grow.fungus),
          mineral: clampInt(g["矿物"] ?? g.mineral, 0, 9, next.grow.mineral),
        };
      }
      if (Array.isArray(opt.priority)) {
        const pr = opt.priority.map((c) => CAT_MAP[String(c)]).filter(Boolean) as Category[];
        if (pr.length === 4) next.priority = pr;
      }
      if (typeof opt.assist === "boolean") next.assist = opt.assist;
      return {
        config: next,
        summary: `已兼容导入 RIIC-Web 存档（${operators.length} 名干员与设施配置）`,
      };
    }
    return {
      config: next,
      summary: `已导入干员名册（${operators.length} 名干员）`,
    };
  }

  throw new Error("无法识别的 JSON 结构，请提供工作区或干员名册 JSON");
}

function clampInt(val: unknown, min: number, max: number, fallback: number): number {
  const n = typeof val === "number" ? Math.round(val) : Number(val);
  if (!Number.isFinite(n)) return fallback;
  return Math.max(min, Math.min(max, n));
}

export function downloadJson(filename: string, data: unknown): void {
  const blob = new Blob([JSON.stringify(data, null, 2)], { type: "application/json" });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
