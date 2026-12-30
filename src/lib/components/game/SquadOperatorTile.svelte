<script lang="ts">
  import { Check } from "@lucide/svelte";
  import { ELEMENT_COLORS } from "#lib/domains/combat/catalog";
  import type { SquadMemberPreview } from "#lib/domains/combat/presets";
  import { ELEM_LABELS } from "#lib/i18n/combat-core";
  import { getOperatorPicture } from "#lib/utils/assets/operators";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import { rarityColorVar } from "#lib/utils/format";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";

  let {
    member,
    size = "md",
    showWeapon = true,
    owned = false,
    dimUnowned = false,
    queued = false,
    href,
  }: {
    member: SquadMemberPreview;
    size?: "sm" | "md";
    showWeapon?: boolean;
    owned?: boolean;
    dimUnowned?: boolean;
    queued?: boolean;
    href?: string;
  } = $props();

  const isMissing = $derived(dimUnowned && !owned);

  const portraitPic = $derived(getOperatorPicture(member.portrait));
  const weaponPic = $derived(getWeaponPicture(member.weaponIcon));
  const titleText = $derived(
    `${member.name} (${member.rarity}★ ${ELEM_LABELS[member.element]})${
      member.isMainControl ? " [驻场主控]" : ""
    }${member.weaponName ? ` / 推荐武器: ${member.weaponName}` : ""}`,
  );
</script>

{#snippet inner()}
  <div class="tile-frame tile-frame--{size}">
    {#if portraitPic}
      <EnhancedImg picture={portraitPic} alt={member.name} class="tile-portrait" />
    {:else}
      <span class="tile-fallback">{member.name.slice(0, 1)}</span>
    {/if}
    <span class="tile-elem" aria-hidden="true" style:background-color={ELEMENT_COLORS[member.element]}></span>
    {#if member.isMainControl}
      <span class="tile-tag tile-tag--main">主控</span>
    {:else if member.isHighlightedNew}
      <span class="tile-tag tile-tag--new">换入</span>
    {:else if isMissing}
      <span class="tile-tag tile-tag--miss">未持有</span>
    {/if}
    {#if queued}
      <span class="tile-check" title="已在养成队列"><Check size={10} strokeWidth={2.8} /></span>
    {:else if owned}
      <span class="tile-owned" title="名册已持有"></span>
    {/if}
    {#if showWeapon && weaponPic}
      <span
        class={[`tile-wpn tile-wpn--${size}`, member.isLockedWeapon && "is-locked"]}
        title={member.isLockedWeapon ? `核心绑定武器: ${member.weaponName}` : `基准武器: ${member.weaponName}`}
      >
        <EnhancedImg picture={weaponPic} alt={member.weaponName} class="tile-wpn-img" />
      </span>
    {/if}
    <span class="tile-rarity" aria-hidden="true" style:background-color={rarityColorVar(member.rarity)}></span>
  </div>
  <span class="tile-name ef-trunc">{member.name}</span>
{/snippet}

{#if href}
  <a
    {href}
    class={["tile-root is-clickable", member.isHighlightedNew && "is-highlighted", isMissing && "is-missing"]}
    title={titleText}
    onclick={(e) => e.stopPropagation()}
  >
    {@render inner()}
  </a>
{:else}
  <div class={["tile-root", member.isHighlightedNew && "is-highlighted", isMissing && "is-missing"]} title={titleText}>
    {@render inner()}
  </div>
{/if}

<style>
  .tile-root {
    display: flex; flex-direction: column; align-items: center; gap: 0.2rem;
    min-width: 0; padding: 0.25rem; border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 65%, transparent);
    transition: border-color 0.14s ease, background-color 0.14s ease;
  }
  .tile-root.is-clickable:hover { border-color: var(--border-strong); background: var(--surface); }
  .tile-root.is-highlighted {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent-bg) 45%, transparent);
  }
  .tile-root.is-missing { opacity: 0.56; }
  .tile-root.is-missing :global(.tile-portrait) { filter: grayscale(0.45); }
  .tile-frame {
    position: relative; flex-shrink: 0; overflow: hidden; border-radius: var(--radius-xs);
    border: 1px solid var(--border); background: var(--surface);
  }
  .tile-frame--sm { width: 2.5rem; height: 2.5rem; }
  .tile-frame--md { width: 3rem; height: 3rem; }
  :global(.tile-portrait) { width: 100%; height: 100%; object-fit: cover; object-position: top; display: block; }
  .tile-fallback {
    display: flex; align-items: center; justify-content: center;
    width: 100%; height: 100%; font-size: 0.75rem; font-weight: 700; color: var(--ink-muted);
  }
  .tile-elem {
    position: absolute; top: 2px; right: 2px; width: 6px; height: 6px;
    border-radius: 999px; box-shadow: 0 0 0 1px var(--surface);
  }
  .tile-tag {
    position: absolute; top: 0; left: 0; padding: 0 4px;
    border-radius: 0 0 var(--radius-xs) 0; font-size: 9px; line-height: 13px; font-weight: 800;
  }
  .tile-tag--main { background: var(--accent-bright); color: var(--accent-ink); }
  .tile-tag--new { background: var(--ink); color: var(--surface); }
  .tile-tag--miss { background: var(--warn-bg); color: var(--warn); }
  .tile-check {
    position: absolute; bottom: 4px; left: 2px; display: inline-flex;
    align-items: center; justify-content: center; width: 14px; height: 14px;
    border-radius: var(--radius-xs); border: 1px solid var(--ok);
    background: var(--surface); color: var(--ok);
  }
  .tile-owned {
    position: absolute; bottom: 4px; left: 2px; width: 6px; height: 6px;
    border-radius: 999px; background: var(--ok); box-shadow: 0 0 0 1px var(--surface);
  }
  .tile-wpn {
    position: absolute; right: 0; bottom: 2px; display: inline-flex;
    align-items: center; justify-content: center; border-radius: var(--radius-xs) 0 0 0;
    border-top: 1px solid var(--border); border-left: 1px solid var(--border);
    background: color-mix(in srgb, var(--surface) 94%, transparent); overflow: hidden;
  }
  .tile-wpn--sm { width: 1rem; height: 1rem; }
  .tile-wpn--md { width: 1.25rem; height: 1.25rem; }
  .tile-wpn.is-locked { border-color: var(--accent); box-shadow: 0 0 0 1px var(--accent); }
  :global(.tile-wpn-img) { width: 100%; height: 100%; object-fit: contain; padding: 1px; }
  .tile-rarity { position: absolute; inset-inline: 0; bottom: 0; height: 2px; }
  .tile-name { max-width: 100%; font-size: 10.5px; font-weight: 600; line-height: 1.2; color: var(--ink); }
</style>
