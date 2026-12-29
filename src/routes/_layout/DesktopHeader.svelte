<script lang="ts">
  import { mergeProps } from "bits-ui";
  import { mode, toggleMode } from "mode-watcher";
  import {
    Compass,
    Download,
    Moon,
    MoreHorizontal,
    Redo2,
    RefreshCw,
    Share2,
    Sun,
    Undo2,
  } from "@lucide/svelte";
  import {
    DATA_ROUTES,
    ROUTE_BY_ID,
    TOOL_ROUTES,
    type AppRouteId,
    type ToolRouteId,
  } from "#lib/routes";
  import ResponsivePopover from "#lib/components/ui/ResponsivePopover.svelte";
  import Tooltip from "#lib/components/ui/Tooltip.svelte";
  import {
    appHistory,
    getRouteLabel,
    performRedo,
    performUndo,
    type HistoryEntryInfo,
  } from "#lib/stores/history.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { syncHubStore } from "#lib/stores/sync-hub.svelte";
  import { uiPrefs } from "#lib/stores/ui-prefs.svelte";
  import { startOnboardingTour } from "#lib/tour";
  import BrandMark from "./BrandMark.svelte";

  const NAV_GROUPS = [
    { id: "tools", items: TOOL_ROUTES, accentBadge: true },
    { id: "data", items: DATA_ROUTES, accentBadge: false },
  ] as const;

  let { activeRoute }: { activeRoute: AppRouteId } = $props();

  let mobileMoreOpen = $state(false);
  let undoTipOpen = $state(false);
  let redoTipOpen = $state(false);

  const isDark = $derived(mode.current === "dark");
  const activeTool = $derived<ToolRouteId | null>(
    activeRoute === "home" ? null : activeRoute,
  );
  const tourSeenForActive = $derived(
    activeTool ? uiPrefs.hasSeenTour(activeTool) : true,
  );

  function formatHistoryTip(
    action: "撤销" | "重做",
    entry: HistoryEntryInfo | null,
    shortcut: string,
  ): string {
    if (!entry) return `${action}（${shortcut}）`;
    const crossRoute =
      entry.route && entry.route !== activeRoute
        ? (getRouteLabel(entry.route) ?? entry.route)
        : null;
    if (crossRoute) {
      return `${action}（${crossRoute}）：${entry.label}（${shortcut}）`;
    }
    return `${action}：${entry.label}（${shortcut}）`;
  }

  const undoTip = $derived(formatHistoryTip("撤销", appHistory.undoEntry, "Ctrl+Z"));
  const redoTip = $derived(formatHistoryTip("重做", appHistory.redoEntry, "Ctrl+Shift+Z"));

  $effect(() => {
    if (!appHistory.canUndo) undoTipOpen = false;
  });

  $effect(() => {
    if (!appHistory.canRedo) redoTipOpen = false;
  });

  function navBadge(id: ToolRouteId): number | null {
    if (id === "planner") {
      return plannerStore.activeGoalCount > 0 ? plannerStore.activeGoalCount : null;
    }
    if (id === "operators") {
      return rosterStore.ownedCount;
    }
    if (id === "weapons") {
      return rosterStore.ownedWeaponCount;
    }
    return null;
  }

  function launchTour() {
    if (!activeTool) return;
    void startOnboardingTour({
      page: activeTool,
      onComplete: () => uiPrefs.markTourSeen(activeTool),
    });
  }

</script>

<header class="top-bar">
  <div class="top-bar-inner">
    <a
      href="/"
      aria-current={activeRoute === "home" ? "page" : undefined}
      class="brand-link"
      aria-label="EFKit 首页"
    >
      <BrandMark class="brand-mark" />
      <span class="brand-name">EFKit</span>
      {#if activeTool}
        <span class="mobile-page-tag">{ROUTE_BY_ID[activeTool].label}</span>
      {/if}
    </a>

    <nav data-tour="nav-architecture" aria-label="EFKit 功能切换" class="desktop-nav">
      {#each NAV_GROUPS as group (group.id)}
        <div class="nav-group">
          {#each group.items as item (item.id)}
            {const isActive = $derived(activeRoute === item.id)}
            {const badge = $derived(navBadge(item.id))}
            <a
              href={item.href}
              aria-current={isActive ? "page" : undefined}
              class={["nav-link", isActive && "is-active"]}
            >
              <span>{item.label}</span>
              {#if badge != null}
                <span class={["nav-badge tabular-nums", group.accentBadge && "nav-badge--accent"]}>{badge}</span>
              {/if}
            </a>
          {/each}
        </div>
      {/each}
    </nav>

    <div class="top-actions">
      {#if activeTool}
        <div role="group" aria-label="撤销与重做" class="undo-group">
          <Tooltip
            bind:open={undoTipOpen}
            text={undoTip}
            side="bottom"
            disabled={!appHistory.canUndo}
          >
            {#snippet child({ props })}
              <button
                {...mergeProps(props, {
                  onclick: () => performUndo(activeRoute),
                })}
                type="button"
                class="undo-btn"
                disabled={!appHistory.canUndo}
                aria-label={appHistory.canUndo ? undoTip : "撤销"}
              >
                <Undo2 size={14} />
                <span class="hide-xs">撤销</span>
              </button>
            {/snippet}
          </Tooltip>
          <Tooltip
            bind:open={redoTipOpen}
            text={redoTip}
            side="bottom"
            disabled={!appHistory.canRedo}
          >
            {#snippet child({ props })}
              <button
                {...mergeProps(props, {
                  onclick: () => performRedo(activeRoute),
                })}
                type="button"
                class="undo-btn undo-btn--icon"
                disabled={!appHistory.canRedo}
                aria-label={appHistory.canRedo ? redoTip : "重做"}
              >
                <Redo2 size={14} />
              </button>
            {/snippet}
          </Tooltip>
        </div>
      {/if}

      {#if activeTool}
        <button type="button" class="ef-btn top-guide" aria-label="功能导引" onclick={launchTour}>
          <span class="tour-icon"><Compass size={14} /></span>
          <span class="hide-xs">导引</span>
          {#if !tourSeenForActive}
            <span class="tour-dot" aria-hidden="true"></span>
          {/if}
        </button>
      {/if}

      <button
        type="button"
        class="ef-btn hide-xs"
        onclick={() => syncHubStore.openHub("skland")}
      >
        <RefreshCw size={14} />
        <span>同步 / 互通</span>
      </button>

      <a
        href="https://github.com/so1ve/efkit"
        target="_blank"
        rel="noopener noreferrer"
        aria-label="GitHub 开源仓库"
        title="GitHub 开源仓库"
        class="ef-btn ef-btn--icon hide-xs"
      >
        <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" width="16" height="16">
          <path d="M12 .5a12 12 0 0 0-3.79 23.39c.6.11.82-.26.82-.58v-2.04c-3.34.73-4.04-1.61-4.04-1.61-.55-1.39-1.34-1.76-1.34-1.76-1.09-.75.08-.73.08-.73 1.21.08 1.85 1.24 1.85 1.24 1.07 1.84 2.81 1.31 3.5 1 .11-.78.42-1.31.76-1.61-2.67-.3-5.47-1.33-5.47-5.93 0-1.31.47-2.38 1.24-3.22-.13-.3-.54-1.52.12-3.18 0 0 1.01-.32 3.3 1.23a11.5 11.5 0 0 1 6.02 0c2.29-1.55 3.3-1.23 3.3-1.23.66 1.66.25 2.88.12 3.18.77.84 1.24 1.91 1.24 3.22 0 4.61-2.81 5.63-5.48 5.92.43.37.81 1.1.81 2.22v3.29c0 .32.22.7.83.58A12 12 0 0 0 12 .5Z" />
        </svg>
      </a>

      <button
        type="button"
        class="ef-btn ef-btn--icon"
        aria-label="切换深浅色主题"
        title={isDark ? "切换为浅色主题" : "切换为深色主题"}
        onclick={toggleMode}
      >
        {#if isDark}
          <Sun size={16} />
        {:else}
          <Moon size={16} />
        {/if}
      </button>

      <div class="only-xs">
        <ResponsivePopover
          bind:open={mobileMoreOpen}
          title="档案管理与更多"
          align="end"
          panelClass="mobile-more-panel"
        >
          {#snippet trigger({ props })}
            <button {...props} type="button" class="ef-btn ef-btn--icon" aria-label="档案导入导出与更多">
              <MoreHorizontal size={16} />
            </button>
          {/snippet}
          <div class="more-menu">
            <button
              type="button"
              class="ef-menu-item"
              onclick={() => {
                mobileMoreOpen = false;
                syncHubStore.openHub("skland");
              }}
            >
              <span class="more-row"><RefreshCw size={15} />森空岛同步</span>
            </button>
            <button
              type="button"
              class="ef-menu-item"
              onclick={() => {
                mobileMoreOpen = false;
                syncHubStore.openHub("import");
              }}
            >
              <span class="more-row"><Download size={15} />导入外部工具 / 档案</span>
            </button>
            <button
              type="button"
              class="ef-menu-item"
              onclick={() => {
                mobileMoreOpen = false;
                syncHubStore.openHub("export");
              }}
            >
              <span class="more-row"><Share2 size={15} />导出与分享</span>
            </button>
            {#if activeTool}
              <button
                type="button"
                class="ef-menu-item"
                onclick={() => {
                  mobileMoreOpen = false;
                  launchTour();
                }}
              >
                <span class="more-row"><Compass size={15} />当前页面交互导引</span>
              </button>
            {/if}
            <a
              href="https://github.com/so1ve/efkit"
              target="_blank"
              rel="noopener noreferrer"
              class="ef-menu-item"
              onclick={() => (mobileMoreOpen = false)}
            >
              <span class="more-row">GitHub 开源仓库</span>
            </a>
          </div>
        </ResponsivePopover>
      </div>
    </div>
  </div>
</header>

<style>
  .top-bar {
    position: sticky;
    top: 0;
    z-index: var(--z-header);
    border-bottom: 1px solid var(--border);
    background: color-mix(in srgb, var(--surface) 92%, transparent);
    backdrop-filter: blur(12px);
  }
  .top-bar-inner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    max-width: 1440px;
    margin: 0 auto;
    height: 2.75rem;
    padding: 0 0.75rem;
  }
  @media (min-width: 640px) {
    .top-bar-inner { height: auto; padding: 0.625rem 1.5rem; }
  }
  .brand-link {
    display: flex; align-items: center; gap: 0.5rem;
    min-width: 0; flex-shrink: 0; border-radius: var(--radius-sm);
  }
  :global(.brand-mark) { width: 1.25rem; height: 1.25rem; color: var(--ink); flex-shrink: 0; }
  @media (min-width: 640px) { :global(.brand-mark) { width: 1.375rem; height: 1.375rem; } }
  .brand-name { font-size: 1rem; font-weight: 800; line-height: 1; letter-spacing: -0.03em; color: var(--ink); }
  .mobile-page-tag {
    overflow: hidden; text-overflow: ellipsis; white-space: nowrap;
    padding: 0.15rem 0.4rem; border-radius: var(--radius-sm); background: var(--surface-subtle);
    font-size: 0.6875rem; font-weight: 700; color: var(--ink-secondary);
  }
  @media (min-width: 768px) { .mobile-page-tag { display: none; } }
  .desktop-nav {
    display: none; align-items: center; gap: 0.5rem;
    margin-left: 0.25rem; margin-right: auto;
  }
  @media (min-width: 768px) { .desktop-nav { display: flex; } }
  .nav-group {
    display: inline-flex; align-items: center; padding: 2px;
    border-radius: var(--radius-md); border: 1px solid var(--border); background: var(--seg-track);
  }
  .nav-link {
    display: inline-flex; align-items: center; gap: 0.25rem; height: 1.75rem;
    padding: 0 0.625rem; border-radius: var(--radius-sm); font-size: 0.75rem; font-weight: 600;
    color: var(--ink-muted); white-space: nowrap;
    transition: color var(--motion-fast) ease, background-color var(--motion-fast) ease;
  }
  .nav-link:hover { color: var(--ink); }
  .nav-link.is-active {
    background: var(--seg-active); color: var(--ink);
    box-shadow: var(--shadow-xs), inset 0 0 0 1px var(--seg-active-border);
  }
  .nav-badge {
    padding: 0 0.25rem; border-radius: var(--radius-xs); background: var(--surface-subtle);
    color: var(--ink-muted); font-size: 0.625rem; font-weight: 600;
  }
  .nav-badge--accent { background: var(--accent-bg); color: var(--ink); font-weight: 700; }
  .top-actions { display: flex; align-items: center; gap: 0.25rem; flex-shrink: 0; }
  @media (min-width: 640px) { .top-actions { gap: 0.375rem; } }
  @media (max-width: 359px) {
    .top-bar-inner { gap: 0.25rem; padding-inline: 0.5rem; }
    .brand-link { gap: 0.25rem; flex-shrink: 1; }
    .top-actions { gap: 0.125rem; }
    .top-guide { padding-inline: 0.375rem; }
  }
  .undo-group {
    display: inline-flex; height: 2rem;
    border-radius: var(--radius-md); border: 1px solid var(--border); background: var(--surface);
  }
  .undo-btn {
    position: relative;
    display: inline-flex; align-items: center; justify-content: center; gap: 0.25rem;
    height: 100%; padding: 0 0.5rem; border: 0; background: transparent;
    color: var(--ink-secondary); font-size: 0.75rem; font-weight: 500;
    transition: background-color var(--motion-fast) ease, color var(--motion-fast) ease;
  }
  .undo-btn:first-child { border-radius: calc(var(--radius-md) - 1px) 0 0 calc(var(--radius-md) - 1px); }
  .undo-btn:last-child { border-radius: 0 calc(var(--radius-md) - 1px) calc(var(--radius-md) - 1px) 0; }
  .undo-btn + .undo-btn { border-left: 1px solid var(--border); }
  .undo-btn--icon { width: 2rem; padding: 0; }
  .undo-btn:hover:not(:disabled) { background: var(--surface-subtle); color: var(--ink); }
  .undo-btn:focus-visible { z-index: 1; }
  .undo-btn:disabled { opacity: 0.35; cursor: not-allowed; }
  .tour-icon { display: inline-flex; color: var(--cat-clue); }
  .tour-dot { width: 6px; height: 6px; border-radius: 999px; background: var(--accent-bright); }
  .hide-xs { display: none; }
  .only-xs { display: block; }
  @media (min-width: 640px) and (max-width: 767px), (min-width: 1024px) {
    .hide-xs { display: inline-flex; }
    .only-xs { display: none; }
  }
  :global(.mobile-more-panel) { width: 12rem; padding: 0.25rem; }
  .more-menu { display: flex; flex-direction: column; gap: 2px; }
  .more-row { display: inline-flex; align-items: center; gap: 0.5rem; font-weight: 600; }
</style>
