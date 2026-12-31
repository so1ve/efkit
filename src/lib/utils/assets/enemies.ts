import type { Picture } from "@sveltejs/enhanced-img";
import { buildAssetLookup, resolveFromLookup } from "./lookup";

const modules = import.meta.glob<Picture>(
  "../../assets/images/enemies/*.png",
  {
    eager: true,
    query: { enhanced: true },
    import: "default",
  },
);

const lookup = buildAssetLookup(modules);

const FALLBACK_ENEMY_PATH = "/images/enemies/dummy_standard.png";

export function getEnemyPicture(
  logicalPath: string | null | undefined,
): Picture | undefined {
  return resolveFromLookup(lookup, logicalPath);
}

export function getEnemyPictureById(
  enemyId: string | null | undefined,
): Picture | undefined {
  if (enemyId) {
    const exact = resolveFromLookup(lookup, `/images/enemies/${enemyId}.png`);
    if (exact) return exact;
  }
  return resolveFromLookup(lookup, FALLBACK_ENEMY_PATH);
}
