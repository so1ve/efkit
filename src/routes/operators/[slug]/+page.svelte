<script lang="ts">
  import { page } from "$app/state";
  import { ALL_ATLAS_OPERATOR_IDS } from "#lib/operator-atlas";
  import { resolveOperatorId } from "#lib/operators.gen";
  import OperatorAtlasPage from "#features/operators/OperatorAtlasPage.svelte";

  const operatorId = $derived(
    resolveOperatorId(page.params.slug ?? "") ??
      ALL_ATLAS_OPERATOR_IDS[0] ??
      "chr_9000_endmin"
  );
</script>

<OperatorAtlasPage {operatorId} />
