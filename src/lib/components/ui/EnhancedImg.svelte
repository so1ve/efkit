<script lang="ts">
  import type { Picture } from "@sveltejs/enhanced-img";

  let {
    picture,
    fallbackSrc = "",
    alt = "",
    class: className = "",
    loading = "lazy",
    decoding = "async",
    sizes,
  }: {
    picture?: Picture;
    fallbackSrc?: string;
    alt?: string;
    class?: string;
    loading?: "eager" | "lazy";
    decoding?: "sync" | "async" | "auto";
    sizes?: string;
  } = $props();
</script>

{#if picture}
  <enhanced:img src={picture} {alt} class={className} {loading} {decoding} {sizes} />
{:else if fallbackSrc}
  <img src={fallbackSrc} {alt} class={className} {loading} {decoding} />
{/if}
