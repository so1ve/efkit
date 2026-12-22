<script lang="ts">
  import { page } from "$app/state";
  import EssenceRecommenderPage from "#features/essence/EssenceRecommenderPage.svelte";

  const focusWeaponId = $derived(page.url.searchParams.get("focus"));
</script>

<EssenceRecommenderPage {focusWeaponId} />
