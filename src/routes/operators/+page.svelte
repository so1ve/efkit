<script lang="ts">
  import { ALL_ATLAS_OPERATOR_IDS } from "#lib/operator-atlas";
  import OperatorAtlasPage from "#features/operators/OperatorAtlasPage.svelte";
</script>

<OperatorAtlasPage operatorId={ALL_ATLAS_OPERATOR_IDS[0] ?? "chr_9000_endmin"} />
