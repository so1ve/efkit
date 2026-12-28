import { buildAssetLookup, resolveFromLookup } from "./lookup";

const operatorUrls = buildAssetLookup(
  import.meta.glob<string>("../../assets/images/operators/*.png", {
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

export function getItemImageUrl(path: string | null | undefined): string {
  return resolveFromLookup(itemUrls, path) ?? "";
}
