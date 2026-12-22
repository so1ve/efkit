import { buildAssetLookup, resolveFromLookup } from "./lookup";

const operatorUrls = buildAssetLookup(
  import.meta.glob<string>("../../assets/images/operators/*.png", {
    eager: true,
    query: "?url",
    import: "default",
  }),
);

const enemyUrls = buildAssetLookup(
  import.meta.glob<string>("../../assets/images/enemies/*.png", {
    eager: true,
    query: "?url",
    import: "default",
  }),
);

const skillUrls = buildAssetLookup(
  import.meta.glob<string>("../../assets/images/skills/*.png", {
    eager: true,
    query: "?url",
    import: "default",
  }),
);

const statusUrls = buildAssetLookup(
  import.meta.glob<string>("../../assets/images/status/*.png", {
    eager: true,
    query: "?url",
    import: "default",
  }),
);

const itemUrls = buildAssetLookup(
  import.meta.glob<string>("../../assets/images/items/*.png", {
    eager: true,
    query: "?url",
    import: "default",
  }),
);

export function getOperatorImageUrl(path: string | null | undefined): string {
  return resolveFromLookup(operatorUrls, path) ?? "";
}

export function getEnemyImageUrl(path: string | null | undefined): string {
  return resolveFromLookup(enemyUrls, path) ?? "";
}

export function getSkillImageUrl(path: string | null | undefined): string {
  return resolveFromLookup(skillUrls, path) ?? "";
}

export function getStatusImageUrl(path: string | null | undefined): string {
  return resolveFromLookup(statusUrls, path) ?? "";
}

export function getItemImageUrl(path: string | null | undefined): string {
  return resolveFromLookup(itemUrls, path) ?? "";
}

export function getStageImageUrl(path: string | null | undefined): string {
  if (!path) return "";
  if (path.includes("/operators/")) return getOperatorImageUrl(path);
  if (path.includes("/enemies/")) return getEnemyImageUrl(path);
  if (path.includes("/skills/")) return getSkillImageUrl(path);
  if (path.includes("/status/")) return getStatusImageUrl(path);
  if (path.includes("/items/")) return getItemImageUrl(path);
  return (
    getSkillImageUrl(path) ||
    getStatusImageUrl(path) ||
    getOperatorImageUrl(path) ||
    getEnemyImageUrl(path) ||
    getItemImageUrl(path)
  );
}
