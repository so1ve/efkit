import type { SelectOption } from "#lib/components/ui/SelectMenu.svelte";
import {
  getCombatCatalog,
  isCombatCatalogLoaded,
  type CombatEnemyTemplate,
} from "#lib/domains/combat/catalog";
import { getEnemyPictureById } from "#lib/utils/assets/enemies";

const FALLBACK_BOSS_KEYWORDS: ReadonlyArray<{ keyword: string; enemyId: string }> = [
  { keyword: "罗丹", enemyId: "eny_0051_rodin" },
  { keyword: "阿莱克琉斯", enemyId: "eny_0125_fdcentur" },
  { keyword: "千夫长", enemyId: "eny_0125_fdcentur" },
  { keyword: "三位一体", enemyId: "eny_0045_agtrinit" },
  { keyword: "白垩界卫", enemyId: "eny_0052_palesent" },
  { keyword: "阮一", enemyId: "eny_0081_ruanyi" },
  { keyword: "聂菲斯", enemyId: "eny_0079_nefarp2" },
];

export function buildEnemySelectOptions(
  enemies: readonly CombatEnemyTemplate[],
): SelectOption<string>[] {
  return enemies.map((e) => ({
    value: e.id,
    label: `${e.tier === "boss" ? "[首领] " : e.tier === "dummy" ? "[木桩] " : "[精英] "}${e.name}`,
    triggerLabel: e.name,
    picture: getEnemyPictureById(e.id),
  }));
}

export function matchBossIdsInText(text: string): string[] {
  if (!text) return [];
  const matched: string[] = [];
  const push = (id: string) => {
    if (!matched.includes(id)) matched.push(id);
  };
  for (const item of FALLBACK_BOSS_KEYWORDS) {
    if (text.includes(item.keyword)) push(item.enemyId);
  }
  if (text.includes("危境") && text.includes("祀")) {
    push("eny_0134_jsspsi");
  }
  if (isCombatCatalogLoaded()) {
    for (const enemy of getCombatCatalog().enemies) {
      if (enemy.tier !== "boss") continue;
      const coreName = enemy.name.replace(/[“”"「」]|（[^）]*）|\([^)]*\)/g, "").trim();
      if (coreName.length >= 2 && text.includes(coreName)) {
        push(enemy.id);
      }
    }
  }
  return matched;
}
