<script lang="ts">
  import { termName } from "#lib/domains/essence/catalog";

  let { terms }: { terms: readonly [string, string, string] } = $props();
</script>

<span class="term-pills">
  <span class="ef-badge">{termName(terms[0])}</span>
  <span class="ef-badge">{termName(terms[1])}</span>
  <span class="ef-badge ef-badge--accent">{termName(terms[2])}</span>
</span>

<style>
  .term-pills {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.25rem;
  }
</style>
