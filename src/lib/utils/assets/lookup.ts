export function buildAssetLookup<T>(
  modules: Record<string, T>,
): ReadonlyMap<string, T> {
  const map = new Map<string, T>();
  for (const [key, value] of Object.entries(modules)) {
    const idx = key.indexOf("/images/");
    if (idx >= 0) {
      const logical = key.slice(idx);
      map.set(logical, value);
      map.set(logical.slice(1), value);
    }
    const fileName = key.split("/").pop();
    if (fileName && !map.has(fileName)) {
      map.set(fileName, value);
    }
  }
  return map;
}

export function resolveFromLookup<T>(
  map: ReadonlyMap<string, T>,
  logicalPath: string | null | undefined,
): T | undefined {
  if (!logicalPath) return undefined;
  const normalized = logicalPath.startsWith("/") ? logicalPath : `/${logicalPath}`;
  return (
    map.get(normalized) ??
    map.get(logicalPath) ??
    map.get(logicalPath.split("/").pop() ?? "")
  );
}
