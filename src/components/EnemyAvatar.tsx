interface EnemyAvatarProps {
  enemyId: string;
  name?: string;
  size?: "xs" | "sm" | "md" | "lg";
  className?: string;
}

const SIZE_CLASSES: Record<NonNullable<EnemyAvatarProps["size"]>, string> = {
  xs: "h-4.5 w-4.5 rounded-xs",
  sm: "h-6 w-6 rounded",
  md: "h-8 w-8 rounded",
  lg: "h-11 w-11 rounded-md",
};

const KNOWN_ENEMY_ICON_IDS = new Set([
  "dummy_standard",
  "eny_0051_rodin",
  "eny_0125_fdcentur",
  "eny_0045_agtrinit",
  "eny_0052_palesent",
  "eny_0081_ruanyi",
  "eny_0079_nefarp2",
  "eny_0134_jsspsi",
  "eny_0124_kltdcap",
  "eny_0160_mushro",
  "eny_0104_hsrogue2",
]);

const BOSS_NAME_KEYWORDS: ReadonlyArray<{ keyword: string; enemyId: string }> = [
  { keyword: "罗丹", enemyId: "eny_0051_rodin" },
  { keyword: "阿莱克琉斯", enemyId: "eny_0125_fdcentur" },
  { keyword: "千夫长", enemyId: "eny_0125_fdcentur" },
  { keyword: "三位一体", enemyId: "eny_0045_agtrinit" },
  { keyword: "白垩界卫", enemyId: "eny_0052_palesent" },
  { keyword: "阮一", enemyId: "eny_0081_ruanyi" },
  { keyword: "聂菲斯", enemyId: "eny_0079_nefarp2" },
];

export function resolveEnemyAvatar(enemyId: string): string {
  if (KNOWN_ENEMY_ICON_IDS.has(enemyId)) {
    return `/images/enemies/${enemyId}.png`;
  }
  return "/images/enemies/dummy_standard.png";
}

export function resolveEnemyFullSprite(enemyId: string): string {
  if (KNOWN_ENEMY_ICON_IDS.has(enemyId)) {
    return `/images/enemies/full/${enemyId}.png`;
  }
  return "/images/enemies/full/dummy_standard.png";
}

export function matchBossIdsInText(text: string): string[] {
  if (!text) return [];
  const matched: string[] = [];
  for (const item of BOSS_NAME_KEYWORDS) {
    if (text.includes(item.keyword) && !matched.includes(item.enemyId)) {
      matched.push(item.enemyId);
    }
  }
  if (text.includes("危境") && text.includes("祀") && !matched.includes("eny_0134_jsspsi")) {
    matched.push("eny_0134_jsspsi");
  }
  return matched;
}

export function EnemyAvatar({
  enemyId,
  name = "",
  size = "sm",
  className = "",
}: EnemyAvatarProps) {
  const src = resolveEnemyAvatar(enemyId);
  const sz = SIZE_CLASSES[size];

  return (
    <img
      src={src}
      alt={name}
      className={`shrink-0 border border-[var(--border-subtle)] bg-[#1e2026] object-cover ${sz} ${className}`}
      decoding="sync"
    />
  );
}
