/**
 * Returns a plain, non-reactive deep clone of a Svelte 5 reactive state value,
 * preserving its TypeScript type for immutable updates and Worker transfers.
 */
export function snapshotClone<T>(value: T): T {
  const plain: unknown = $state.snapshot(value);
  return plain as T;
}
