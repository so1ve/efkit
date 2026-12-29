<script lang="ts">
  import type { Picture } from "@sveltejs/enhanced-img";
  import type { Snippet } from "svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";

  export type SkillRingSlot = "attack" | "battle" | "combo" | "ultimate";

  let {
    slot = "attack",
    picture,
    size = "sm",
    accentColor,
    children,
  }: {
    slot?: SkillRingSlot;
    picture?: Picture;
    size?: "xs" | "sm";
    accentColor?: string;
    children?: Snippet;
  } = $props();
</script>

<span
  class={["sir-ring", `sir-ring--${size}`, accentColor ? "is-accent" : `slot-${slot}`]}
  style:--sir-accent={accentColor}
>
  {#if picture}
    <EnhancedImg {picture} alt="" class="sir-ic" />
  {:else if children}
    {@render children()}
  {/if}
</span>

<style>
  .sir-ring {
    display: inline-flex;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    border-radius: 999px;
    border: 2px solid var(--skill-attack-border);
    background: var(--skill-attack-bg);
  }
  .sir-ring--xs {
    width: 1.125rem;
    height: 1.125rem;
    border-width: 1px;
  }
  .sir-ring--sm {
    width: 1.5rem;
    height: 1.5rem;
    border-width: 2px;
  }
  .sir-ring.slot-battle {
    border-color: var(--skill-battle-border);
    background: var(--skill-battle-bg);
  }
  .sir-ring.slot-combo {
    border-color: var(--skill-combo-border);
    background: var(--skill-combo-bg);
  }
  .sir-ring.slot-ultimate {
    border-color: var(--skill-ult-border);
    background: var(--skill-ult-bg);
  }
  .sir-ring.is-accent {
    border-width: 1.5px;
    border-color: var(--sir-accent, var(--accent));
    background: var(--skill-attack-bg);
    color: var(--sir-accent, var(--accent));
    padding: 2px;
  }
  .sir-ring--xs :global(.sir-ic) {
    width: 0.625rem;
    height: 0.625rem;
    object-fit: contain;
    pointer-events: none;
  }
  .sir-ring--sm :global(.sir-ic) {
    width: 0.875rem;
    height: 0.875rem;
    object-fit: contain;
    pointer-events: none;
  }
  .sir-ring.is-accent :global(.sir-ic) {
    width: 100%;
    height: 100%;
  }
</style>
