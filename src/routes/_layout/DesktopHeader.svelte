<script lang="ts">
  import { mode, toggleMode } from "mode-watcher";
  import {
    Compass,
    Download,
    Moon,
    MoreHorizontal,
    Redo2,
    Sun,
    Undo2,
    Upload,
  } from "@lucide/svelte";
  import {
    DATA_ROUTES,
    ROUTE_BY_ID,
    TOOL_ROUTES,
    type AppRouteId,
    type ToolRouteId,
  } from "#lib/routes";
  import ResponsivePopover from "#lib/components/ui/ResponsivePopover.svelte";
  import {
    exportFullArchive,
    promptImportArchive,
  } from "#lib/stores/archive-actions";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { uiPrefs } from "#lib/stores/ui-prefs.svelte";
  import { getActiveUndoDomain } from "#lib/stores/undo";
  import { startOnboardingTour } from "#lib/tour";

  let { activeRoute }: { activeRoute: AppRouteId } = $props();

  let mobileMoreOpen = $state(false);

  const isDark = $derived(mode.current === "dark");
  const activeTool = $derived<ToolRouteId | null>(
    activeRoute === "home" ? null : activeRoute,
  );
  const activeHistory = $derived(getActiveUndoDomain(activeRoute));
  const activeLabel = $derived(
    activeTool ? ROUTE_BY_ID[activeTool].label : "工作台",
  );
  const tourSeenForActive = $derived(
    activeTool ? uiPrefs.hasSeenTour(activeTool) : true,
  );

  function navBadge(id: ToolRouteId): number | null {
    if (id === "planner") {
      return plannerStore.activeGoalCount > 0 ? plannerStore.activeGoalCount : null;
    }
    if (id === "operators") {
      return rosterStore.ownedCount;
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
    <a href="/?hub=1" class="brand-link" aria-label="efkit 首页工作台">
      <svg viewBox="0 0 24 24" fill="none" aria-hidden="true" class="brand-mark">
        <path d="M11.48 2.48Q12.00 2.18 12.52 2.48L19.62 6.58Q20.14 6.88 19.62 7.18L12.52 11.28Q12.00 11.58 11.48 11.28L4.38 7.18Q3.86 6.88 4.38 6.58Z" fill="var(--accent)" />
        <path d="M3.86 9.15Q3.86 8.55 4.38 8.85L10.76 12.53Q11.28 12.83 11.28 13.43L11.28 20.80Q11.28 21.40 10.76 21.10L4.38 17.42Q3.86 17.12 3.86 16.52Z" fill="currentColor" />
        <path d="M12.72 13.35Q12.72 12.83 13.17 12.57L19.69 8.81Q20.14 8.55 20.14 9.07L20.14 11.48Q20.14 12.00 19.69 12.26L13.17 16.02Q12.72 16.28 12.72 15.76Z" fill="currentColor" />
        <path d="M12.72 18.47Q12.72 17.95 13.17 17.69L19.69 13.92Q20.14 13.66 20.14 14.18L20.14 16.60Q20.14 17.12 19.69 17.38L13.17 21.14Q12.72 21.40 12.72 20.88Z" fill="currentColor" />
      </svg>
      <span class="brand-name">efkit</span>
      <span class="mobile-page-tag">{activeLabel}</span>
    </a>

    <nav data-tour="nav-architecture" aria-label="efkit 功能切换" class="desktop-nav">
      <div class="nav-group">
        {#each TOOL_ROUTES as item (item.id)}
          {const isActive = $derived(activeRoute === item.id)}
          {const badge = $derived(navBadge(item.id))}
          <a
            href={item.href}
            aria-current={isActive ? "page" : undefined}
            class={["nav-link", isActive && "is-active"]}
          >
            <span>{item.label}</span>
            {#if badge != null}
              <span class="nav-badge nav-badge--accent tabular-nums">{badge}</span>
            {/if}
          </a>
        {/each}
      </div>

      <div class="nav-group">
        {#each DATA_ROUTES as item (item.id)}
          {const isActive = $derived(activeRoute === item.id)}
          {const badge = $derived(navBadge(item.id))}
          <a
            href={item.href}
            aria-current={isActive ? "page" : undefined}
            class={["nav-link", isActive && "is-active"]}
          >
            <span>{item.label}</span>
            {#if badge != null}
              <span class="nav-badge tabular-nums">{badge}</span>
            {/if}
          </a>
        {/each}
      </div>
    </nav>

    <div class="top-actions">
      {#if activeHistory}
        <div role="group" aria-label="撤销与重做" class="undo-group">
          <button
            type="button"
            class="undo-btn"
            disabled={!activeHistory.canUndo}
            title="撤销当前页面修改 (Ctrl+Z)"
            aria-label="撤销"
            onclick={() => activeHistory.undo()}
          >
            <Undo2 size={14} />
            <span class="hide-xs">撤销</span>
          </button>
          <button
            type="button"
            class="undo-btn undo-btn--icon"
            disabled={!activeHistory.canRedo}
            title="重做当前页面修改 (Ctrl+Shift+Z)"
            aria-label="重做"
            onclick={() => activeHistory.redo()}
          >
            <Redo2 size={14} />
          </button>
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

      <button type="button" class="ef-btn hide-xs" onclick={() => void promptImportArchive()}>
        <Download size={14} />
        <span>导入</span>
      </button>
      <button type="button" class="ef-btn hide-xs" onclick={() => exportFullArchive()}>
        <Upload size={14} />
        <span>导出</span>
      </button>

      <a
        href="https://github.com/so1ve/efkit"
        target="_blank"
        rel="noopener noreferrer"
        aria-label="GitHub 开源仓库"
        title="GitHub 开源仓库 (so1ve/efkit)"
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
                void promptImportArchive();
              }}
            >
              <span class="more-row"><Download size={15} />导入本地档案 (JSON)</span>
            </button>
            <button
              type="button"
              class="ef-menu-item"
              onclick={() => {
                mobileMoreOpen = false;
                exportFullArchive();
              }}
            >
              <span class="more-row"><Upload size={15} />导出本地档案 (JSON)</span>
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
    min-width: 0; flex-shrink: 0; border-radius: 4px;
  }
  .brand-mark { width: 1.25rem; height: 1.25rem; color: var(--ink); flex-shrink: 0; }
  @media (min-width: 640px) { .brand-mark { width: 1.375rem; height: 1.375rem; } }
  .brand-name { font-size: 1rem; font-weight: 800; line-height: 1; letter-spacing: -0.03em; color: var(--ink); }
  .mobile-page-tag {
    overflow: hidden; text-overflow: ellipsis; white-space: nowrap;
    padding: 0.15rem 0.4rem; border-radius: 4px; background: var(--surface-subtle);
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
    border-radius: 6px; border: 1px solid var(--border); background: var(--surface-subtle);
  }
  .nav-link {
    display: inline-flex; align-items: center; gap: 0.25rem; height: 1.75rem;
    padding: 0 0.625rem; border-radius: 4px; font-size: 0.75rem; font-weight: 500;
    color: var(--ink-muted); white-space: nowrap;
    transition: color 0.12s ease, background-color 0.12s ease;
  }
  .nav-link:hover { color: var(--ink); }
  .nav-link.is-active {
    background: var(--surface); color: var(--ink); font-weight: 600;
    box-shadow: var(--shadow-xs);
    outline: 1px solid color-mix(in srgb, var(--border) 75%, transparent);
  }
  .nav-badge {
    padding: 0 0.25rem; border-radius: 3px; background: var(--surface-subtle);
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
    display: inline-flex; height: 2rem; overflow: hidden;
    border-radius: 6px; border: 1px solid var(--border); background: var(--surface);
  }
  .undo-btn {
    display: inline-flex; align-items: center; justify-content: center; gap: 0.25rem;
    height: 100%; padding: 0 0.5rem; border: 0; background: transparent;
    color: var(--ink-secondary); font-size: 0.75rem; font-weight: 500;
  }
  .undo-btn + .undo-btn { border-left: 1px solid var(--border); }
  .undo-btn--icon { width: 2rem; padding: 0; }
  .undo-btn:hover:not(:disabled) { background: var(--surface-subtle); color: var(--ink); }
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
