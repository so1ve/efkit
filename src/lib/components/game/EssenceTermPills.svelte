<script lang="ts">
  import { termName } from "#lib/domains/essence/catalog";

  let { terms }: { terms: readonly [string, string, string] } = $props();
</script>

<span class="term-pills">
  <span class="term-pill">{termName(terms[0])}</span>
  <span class="term-pill">{termName(terms[1])}</span>
  <span class="term-pill term-pill--spec">{termName(terms[2])}</span>
</span>

<style>
  .term-pills {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.25rem;
    font-size: 0.65rem;
  }
  .term-pill {
    padding: 0.125rem 0.375rem;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface);
    color: var(--ink-secondary);
    font-weight: 500;
  }
  .term-pill--spec {
    border-color: color-mix(in srgb, var(--accent) 50%, transparent);
    background: var(--accent-bg);
    color: var(--ink);
    font-weight: 600;
  }
</style>
