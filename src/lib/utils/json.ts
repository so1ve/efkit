/**
 * Loads a dynamically imported JSON module and returns its payload typed as `T`,
 * avoiding repetitive double casts in catalog loaders.
 */
export async function loadJsonModule<T>(
  loader: () => Promise<unknown>,
): Promise<T> {
  const mod = await loader();
  if (mod && typeof mod === "object" && "default" in mod) {
    return (mod as { default: T }).default;
  }
  return mod as T;
}
