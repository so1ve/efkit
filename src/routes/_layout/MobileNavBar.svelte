<script lang="ts">
  import {
    Building2,
    Crosshair,
    Package,
    Swords,
    TrendingUp,
    Users,
  } from "@lucide/svelte";
  import type { Component } from "svelte";
  import type { AppRouteId } from "#lib/routes";
  import { plannerStore } from "#lib/stores/planner.svelte";

  let { activeRoute }: { activeRoute: AppRouteId } = $props();

  interface MobileTab {
    id: string;
    href: string;
    label: string;
    icon: Component<{ size?: number; strokeWidth?: number }>;
    match: readonly AppRouteId[];
  }

  const MOBILE_TABS: readonly MobileTab[] = [
    { id: "combat", href: "/combat", label: "排轴", icon: Swords, match: ["combat"] },
    { id: "planner", href: "/planner", label: "养成", icon: TrendingUp, match: ["planner"] },
    { id: "essence", href: "/essence", label: "基质", icon: Crosshair, match: ["essence"] },
    { id: "dijiang", href: "/dijiang", label: "排班", icon: Building2, match: ["dijiang"] },
    { id: "roster", href: "/operators", label: "名册", icon: Users, match: ["operators", "weapons"] },
    { id: "inventory", href: "/inventory", label: "仓库", icon: Package, match: ["inventory"] },
  ];
</script>

<nav data-tour="nav-architecture" data-testid="mobile-bottom-nav" aria-label="EFKit 底部功能导航" class="mobile-nav">
  {#each MOBILE_TABS as item (item.id)}
    {const isActive = $derived(item.match.includes(activeRoute))}
    {const Icon = $derived(item.icon)}
    {const badge = $derived(
      item.id === "planner" && plannerStore.activeGoalCount > 0
        ? plannerStore.activeGoalCount
        : null,
    )}
    <a
      href={item.href}
      aria-current={isActive ? "page" : undefined}
      class={["mobile-tab", isActive && "is-active"]}
    >
      {#if isActive}
        <span class="mobile-tab-bar" aria-hidden="true"></span>
      {/if}
      <span class="mobile-tab-icon">
        <Icon size={17} strokeWidth={isActive ? 2.3 : 1.9} />
        {#if badge != null}
          <span class="mobile-tab-badge font-display-num">{badge}</span>
        {/if}
      </span>
      <span class="mobile-tab-label">{item.label}</span>
    </a>
  {/each}
</nav>

<style>
  .mobile-nav {
    position: fixed;
    inset-inline: 0;
    bottom: 0;
    z-index: var(--z-nav);
    display: grid;
    grid-template-columns: repeat(6, minmax(0, 1fr));
    height: calc(52px + env(safe-area-inset-bottom));
    padding-bottom: env(safe-area-inset-bottom);
    border-top: 1px solid var(--border-strong);
    background: color-mix(in srgb, var(--surface) 96%, transparent);
    backdrop-filter: blur(12px);
  }
  @media (min-width: 768px) { .mobile-nav { display: none; } }
  .mobile-tab {
    position: relative; display: flex; flex-direction: column;
    align-items: center; justify-content: center; gap: 2px;
    color: var(--ink-muted); font-weight: 600;
    transition: color var(--motion-fast) ease;
  }
  .mobile-tab.is-active { color: var(--ink); }
  .mobile-tab-bar {
    position: absolute; inset-inline: 0.75rem; top: 0; height: 2.5px;
    border-radius: 0 0 999px 999px; background: var(--accent-bright);
  }
  .mobile-tab-icon { position: relative; display: inline-flex; align-items: center; justify-content: center; }
  .mobile-tab-badge {
    position: absolute; top: -5px; right: -12px; padding: 0 4px; border-radius: 999px;
    background: var(--accent-bright); color: var(--accent-ink);
    font-size: 9.5px; line-height: 13px; font-weight: 800;
  }
  .mobile-tab-label { font-size: 10.5px; line-height: 1; }
</style>
