import type { Picture } from "@sveltejs/enhanced-img";
import { buildAssetLookup, resolveFromLookup } from "./lookup";

const modules = import.meta.glob<Picture>(
  "../../assets/images/operators/*.png",
  {
    eager: true,
    query: { enhanced: true },
    import: "default",
  },
);

const lookup = buildAssetLookup(modules);

export function getOperatorPicture(
  logicalPath: string | null | undefined,
): Picture | undefined {
  return resolveFromLookup(lookup, logicalPath);
}
