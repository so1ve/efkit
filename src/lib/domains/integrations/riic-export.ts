/**
 * RIIC-Web (可露希尔基建终端) bidirectional export adapters.
 * Produces exact `endfield-workspace.json` and `endfield-roster.json` schemas
 * compatible with RIIC-Web and round-trip compatible with `parseRiicWebImport`.
 */

import type { CatalogOperator } from "#lib/domains/dijiang/catalog";
import type { Category, DijiangConfig, MfgKind } from "#lib/domains/dijiang/types";
import { profileRosterToSolverEntries, type ProfileRosterMap } from "#lib/domains/roster/profile";

export interface RiicExportOperator {
  id: string;
  name: string;
  elite: number;
  latestSpaceshipSkillNodes?: string[];
}

export interface RiicRosterExport {
  operators: RiicExportOperator[];
}

export interface RiicWorkspaceExport {
  operators: RiicExportOperator[];
  options: {
    levels: DijiangConfig["levels"];
    mfg: "1干员1武器" | "2干员" | "2武器";
    grow: {
      晶植: number;
      菌类: number;
      矿物: number;
    };
    priority: string[];
    assist: boolean;
  };
}

const PRIORITY_TO_RIIC: Record<Category, string> = {
  clue: "线索",
  op_exp: "干员经验",
  wp_exp: "武器经验",
  grow: "培养",
};

function formatRiicMfg(mfg: readonly [MfgKind, MfgKind]): "1干员1武器" | "2干员" | "2武器" {
  if (mfg[0] === "op_exp" && mfg[1] === "op_exp") return "2干员";
  if (mfg[0] === "wp_exp" && mfg[1] === "wp_exp") return "2武器";
  return "1干员1武器";
}

export function buildRiicRosterExport(
  roster: Readonly<ProfileRosterMap>,
  shipCatalog: readonly CatalogOperator[],
): RiicRosterExport {
  const entries = profileRosterToSolverEntries(roster, shipCatalog);
  return {
    operators: entries.map((e) => ({
      id: e.id,
      name: e.name,
      elite: e.elite,
      ...(e.latestSpaceshipSkillNodes
        ? { latestSpaceshipSkillNodes: [...e.latestSpaceshipSkillNodes] }
        : {}),
    })),
  };
}

export function buildRiicWorkspaceExport(
  roster: Readonly<ProfileRosterMap>,
  dijiangConfig: Readonly<DijiangConfig>,
  shipCatalog: readonly CatalogOperator[],
): RiicWorkspaceExport {
  const { operators } = buildRiicRosterExport(roster, shipCatalog);
  return {
    operators,
    options: {
      levels: { ...dijiangConfig.levels },
      mfg: formatRiicMfg(dijiangConfig.mfg),
      grow: {
        晶植: dijiangConfig.grow.crystal,
        菌类: dijiangConfig.grow.fungus,
        矿物: dijiangConfig.grow.mineral,
      },
      priority: dijiangConfig.priority.map((c) => PRIORITY_TO_RIIC[c]),
      assist: dijiangConfig.assist,
    },
  };
}
