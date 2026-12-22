<script lang="ts">
  import { page } from "$app/state";
  import RosterPage from "#features/roster/RosterPage.svelte";

  const initialQuery = $derived(page.url.searchParams.get("q"));
</script>

<RosterPage {initialQuery} />
