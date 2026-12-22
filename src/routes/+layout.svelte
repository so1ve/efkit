<script lang="ts">
  import "../styles/tokens.css";
  import "../styles/base.css";
  import "../styles/primitives.css";
  import "../styles/overlays.css";

  import { afterNavigate } from "$app/navigation";
  import { page } from "$app/state";
  import {
    BookOpen,
    Building2,
    Compass,
    Crosshair,
    Download,
    Moon,
    MoreHorizontal,
    Package,
    Redo2,
    RotateCcw,
    Sun,
    Swords,
    TrendingUp,
    Undo2,
    Upload,
    Users,
    X,
  } from "@lucide/svelte";
  import type { Snippet } from "svelte";
  import { OPERATOR_META, resolveOperatorId } from "#lib/operators.gen";
  import type { TourPage } from "#lib/tour";
  import { account } from "#stores/account.svelte";
  import { combatWasm } from "#stores/combat-wasm.svelte";
  import { dijiangSolver } from "#stores/dijiang-solver.svelte";
  import { ResponsivePopover } from "#ui/index";

  let { children }: { children: Snippet } = $props();

  let fileInputEl: HTMLInputElement | undefined = $state();
  let mobileMoreOpen = $state(false);

  const activeTool = $derived.by((): TourPage => {
    const p = page.url.pathname;
    if (p.startsWith("/planner")) return "planner";
    if (p.startsWith("/essence")) return "essence";
    if (p.startsWith("/combat")) return "combat";
    if (p.startsWith("/operators")) return "operators";
    if (p.startsWith("/roster")) return "roster";
    if (p.startsWith("/inventory")) return "inventory";
    return "dijiang";
  });

  const activeTitle = $derived.by(() => {
    if (activeTool === "operators") {
      const slug = page.params.slug ?? "";
      const id = resolveOperatorId(slug);
      const name = id ? OPERATOR_META[id]?.name : "干员";
      return `${name} 图鉴 — efkit 终末地工具箱`;
    }
    const map: Record<TourPage, string> = {
      dijiang: "帝江号排班 — efkit 终末地工具箱",
      planner: "养成规划 — efkit 终末地工具箱",
      essence: "武器基质联刷 — efkit 终末地工具箱",
      combat: "连携排轴与伤害计算 — efkit 终末地工具箱",
      operators: "干员图鉴 — efkit 终末地工具箱",
      roster: "干员名册 — efkit 终末地工具箱",
      inventory: "材料仓库 — efkit 终末地工具箱",
    };
    return map[activeTool];
  });

  const shortTitles: Record<TourPage, string> = {
    dijiang: "帝江号排班",
    planner: "养成规划",
    essence: "基质联刷",
    combat: "连携排轴",
    operators: "干员图鉴",
    roster: "干员名册",
    inventory: "材料仓库",
  };

  const primaryNav = $derived([
    { id: "dijiang" as TourPage, href: "/", label: "帝江号排班", badge: null as number | null },
    {
      id: "planner" as TourPage,
      href: "/planner",
      label: "养成规划",
      badge: account.plannerSummary.activeGoalCount > 0 ? account.plannerSummary.activeGoalCount : null,
    },
    { id: "essence" as TourPage, href: "/essence", label: "基质联刷", badge: null as number | null },
    { id: "combat" as TourPage, href: "/combat", label: "连携排轴", badge: null as number | null },
  ]);

  const dataNav = $derived([
    { id: "operators" as TourPage, href: "/operators", label: "干员图鉴", badge: null as number | null },
    { id: "roster" as TourPage, href: "/roster", label: "干员名册", badge: account.totalOwnedRoster },
    { id: "inventory" as TourPage, href: "/inventory", label: "材料仓库", badge: null as number | null },
  ]);

  const mobileNav = $derived([
    { id: "dijiang" as TourPage, href: "/", label: "排班", icon: Building2, badge: null as number | null },
    {
      id: "planner" as TourPage,
      href: "/planner",
      label: "养成",
      icon: TrendingUp,
      badge: account.plannerSummary.activeGoalCount > 0 ? account.plannerSummary.activeGoalCount : null,
    },
    { id: "essence" as TourPage, href: "/essence", label: "基质", icon: Crosshair, badge: null as number | null },
    { id: "combat" as TourPage, href: "/combat", label: "排轴", icon: Swords, badge: null as number | null },
    { id: "operators" as TourPage, href: "/operators", label: "图鉴", icon: BookOpen, badge: null as number | null },
    { id: "roster" as TourPage, href: "/roster", label: "名册", icon: Users, badge: null as number | null },
    { id: "inventory" as TourPage, href: "/inventory", label: "仓库", icon: Package, badge: null as number | null },
  ]);

  const tourSeenForActive = $derived(account.hasSeenTourFor(activeTool));

  $effect(() => {
    document.documentElement.classList.toggle("dark", account.dark);
    try {
      localStorage.setItem("efkit:theme", account.dark ? "dark" : "light");
    } catch {
      // ignore
    }
  });

  $effect(() => {
    void account.history.present;
    account.persistNow();
  });

  $effect(() => {
    dijiangSolver.ensureInitialSolve(account.config);
  });

  $effect(() => {
    combatWasm.ensureReady();
  });

  $effect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
      const el = e.target as HTMLElement | null;
      if (
        el &&
        (el.tagName === "TEXTAREA" ||
          el.isContentEditable ||
          (el.tagName === "INPUT" && (el as HTMLInputElement).type === "text"))
      ) {
        return;
      }
      const key = e.key.toLowerCase();
      if (key === "z" && !e.shiftKey) {
        if (account.canUndo) {
          e.preventDefault();
          account.undo();
        }
      } else if ((key === "z" && e.shiftKey) || key === "y") {
        if (account.canRedo) {
          e.preventDefault();
          account.redo();
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  });

  afterNavigate(({ from, to }) => {
    if (from?.url.pathname !== to?.url.pathname) {
      window.scrollTo({ top: 0, behavior: "instant" as ScrollBehavior });
    }
  });

  function handleFileChange(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (!file) return;
    void account.importArchiveFile(file);
  }
</script>

<svelte:head>
  <title>{activeTitle}</title>
</svelte:head>

<div class="app-shell ef-canvas">
  <input
    bind:this={fileInputEl}
    type="file"
    accept=".json,application/json"
    class="sr-only"
    onchange={handleFileChange}
  />

  <header class="top-bar">
    <div class="top-bar-inner">
      <a
        href={activeTool === "dijiang" ? "/" : `/${activeTool}`}
        class="brand-link"
        onclick={() => window.scrollTo({ top: 0, behavior: "smooth" })}
      >
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true" class="brand-mark">
          <path d="M11.48 2.48Q12.00 2.18 12.52 2.48L19.62 6.58Q20.14 6.88 19.62 7.18L12.52 11.28Q12.00 11.58 11.48 11.28L4.38 7.18Q3.86 6.88 4.38 6.58Z" fill="var(--accent)" />
          <path d="M3.86 9.15Q3.86 8.55 4.38 8.85L10.76 12.53Q11.28 12.83 11.28 13.43L11.28 20.80Q11.28 21.40 10.76 21.10L4.38 17.42Q3.86 17.12 3.86 16.52Z" fill="currentColor" />
          <path d="M12.72 13.35Q12.72 12.83 13.17 12.57L19.69 8.81Q20.14 8.55 20.14 9.07L20.14 11.48Q20.14 12.00 19.69 12.26L13.17 16.02Q12.72 16.28 12.72 15.76Z" fill="currentColor" />
          <path d="M12.72 18.47Q12.72 17.95 13.17 17.69L19.69 13.92Q20.14 13.66 20.14 14.18L20.14 16.60Q20.14 17.12 19.69 17.38L13.17 21.14Q12.72 21.40 12.72 20.88Z" fill="currentColor" />
        </svg>
        <span class="brand-name">efkit</span>
        <span class="mobile-page-tag">{shortTitles[activeTool]}</span>
      </a>

      <nav data-tour="nav-architecture" aria-label="efkit 功能切换" class="desktop-nav">
        <div class="nav-group">
          {#each primaryNav as item (item.id)}
            {const isActive = $derived(activeTool === item.id)}
            <a href={item.href} aria-current={isActive ? "page" : undefined} class={["nav-link", isActive && "is-active"]}>
              <span>{item.label}</span>
              {#if item.badge != null}
                <span class="nav-badge nav-badge--accent tabular-nums">{item.badge}</span>
              {/if}
            </a>
          {/each}
        </div>

        <div class="nav-group">
          {#each dataNav as item (item.id)}
            {const isActive = $derived(activeTool === item.id)}
            <a href={item.href} aria-current={isActive ? "page" : undefined} class={["nav-link", isActive && "is-active"]}>
              <span>{item.label}</span>
              {#if item.badge != null}
                <span class="nav-badge tabular-nums">{item.badge}</span>
              {/if}
            </a>
          {/each}
        </div>
      </nav>

      <div class="top-actions">
        <div role="group" aria-label="撤销与重做" class="undo-group">
          <button
            type="button"
            class="undo-btn"
            disabled={!account.canUndo}
            title={account.lastUndoLabel ? `撤销：${account.lastUndoLabel} (Ctrl+Z)` : "暂无可撤销操作 (Ctrl+Z)"}
            aria-label={account.lastUndoLabel ? `撤销：${account.lastUndoLabel}` : "撤销"}
            onclick={() => account.undo()}
          >
            <Undo2 size={14} />
            <span class="hide-xs">撤销</span>
          </button>
          <button
            type="button"
            class="undo-btn undo-btn--icon"
            disabled={!account.canRedo}
            title={account.nextRedoLabel ? `重做：${account.nextRedoLabel} (Ctrl+Shift+Z)` : "暂无可重做操作 (Ctrl+Shift+Z)"}
            aria-label={account.nextRedoLabel ? `重做：${account.nextRedoLabel}` : "重做"}
            onclick={() => account.redo()}
          >
            <Redo2 size={14} />
          </button>
        </div>

        <button type="button" class="ef-btn" aria-label="功能导引" onclick={() => account.startTour(activeTool)}>
          <span class="tour-icon"><Compass size={14} /></span>
          <span class="hide-xs">导引</span>
          {#if !tourSeenForActive}
            <span class="tour-dot" aria-hidden="true"></span>
          {/if}
        </button>

        <button type="button" class="ef-btn hide-xs" onclick={() => fileInputEl?.click()}>
          <Download size={14} />
          <span>导入</span>
        </button>
        <button type="button" class="ef-btn hide-xs" onclick={() => account.exportArchive()}>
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
          title={account.dark ? "切换为浅色主题" : "切换为深色主题"}
          onclick={() => account.toggleDark()}
        >
          {#if account.dark}
            <Sun size={16} />
          {:else}
            <Moon size={16} />
          {/if}
        </button>

        <div class="only-xs">
          <ResponsivePopover bind:open={mobileMoreOpen} title="档案管理与更多" align="end" panelClass="mobile-more-panel">
            {#snippet trigger({ props })}
              <button {...props} type="button" class="ef-btn ef-btn--icon" aria-label="档案导入导出与更多">
                <MoreHorizontal size={16} />
              </button>
            {/snippet}
            <div class="more-menu">
              <button type="button" class="ef-menu-item" onclick={() => { mobileMoreOpen = false; fileInputEl?.click(); }}>
                <span class="more-row"><Download size={15} />导入本地档案 (JSON)</span>
              </button>
              <button type="button" class="ef-menu-item" onclick={() => { mobileMoreOpen = false; account.exportArchive(); }}>
                <span class="more-row"><Upload size={15} />导出本地档案 (JSON)</span>
              </button>
              <button type="button" class="ef-menu-item" onclick={() => { mobileMoreOpen = false; account.startTour(activeTool); }}>
                <span class="more-row"><Compass size={15} />当前页面交互导引</span>
              </button>
              <a href="https://github.com/so1ve/efkit" target="_blank" rel="noopener noreferrer" class="ef-menu-item" onclick={() => (mobileMoreOpen = false)}>
                <span class="more-row">GitHub 开源仓库</span>
              </a>
            </div>
          </ResponsivePopover>
        </div>
      </div>
    </div>
  </header>

  <main class="app-main">
    {#if account.errorMsg}
      <div class="banner banner--error" role="alert">
        <span>{account.errorMsg}</span>
        <button type="button" class="banner-close" aria-label="关闭错误提示" onclick={() => (account.errorMsg = null)}>
          <X size={14} />
        </button>
      </div>
    {/if}
    {#if account.notice}
      <div class="banner banner--ok" role="status">
        <span>{account.notice}</span>
        <div class="banner-actions">
          {#if account.canUndo}
            <button type="button" class="ef-btn ef-btn--xs" onclick={() => account.undo()}>
              <RotateCcw size={12} />
              撤销
            </button>
          {/if}
          <button type="button" class="banner-close" aria-label="关闭通知" onclick={() => (account.notice = null)}>
            <X size={14} />
          </button>
        </div>
      </div>
    {/if}

    {@render children()}
  </main>

  <footer class="app-footer">
    <div class="footer-inner">
      <div class="footer-left">
        <div class="footer-brand">
          <svg viewBox="0 0 24 24" fill="none" aria-hidden="true" width="18" height="18">
            <path d="M11.48 2.48Q12.00 2.18 12.52 2.48L19.62 6.58Q20.14 6.88 19.62 7.18L12.52 11.28Q12.00 11.58 11.48 11.28L4.38 7.18Q3.86 6.88 4.38 6.58Z" fill="var(--accent)" />
            <path d="M3.86 9.15Q3.86 8.55 4.38 8.85L10.76 12.53Q11.28 12.83 11.28 13.43L11.28 20.80Q11.28 21.40 10.76 21.10L4.38 17.42Q3.86 17.12 3.86 16.52Z" fill="currentColor" />
            <path d="M12.72 13.35Q12.72 12.83 13.17 12.57L19.69 8.81Q20.14 8.55 20.14 9.07L20.14 11.48Q20.14 12.00 19.69 12.26L13.17 16.02Q12.72 16.28 12.72 15.76Z" fill="currentColor" />
            <path d="M12.72 18.47Q12.72 17.95 13.17 17.69L19.69 13.92Q20.14 13.66 20.14 14.18L20.14 16.60Q20.14 17.12 19.69 17.38L13.17 21.14Q12.72 21.40 12.72 20.88Z" fill="currentColor" />
          </svg>
          <strong>efkit</strong>
          <span>明日方舟：终末地非官方工具箱</span>
        </div>
        <p>非官方玩家同人工具，与鹰角网络（Hypergryph）、峘形山（Mountain Contour）及 Gryphline 无任何关联。游戏内干员图像、图标与数值文本等素材版权归原权利人所有；所有配置与档案仅保存在当前浏览器本地。</p>
        <p>
          Credits / 致谢：部分实战配队构筑与循环排轴思路参考自 Bilibili 攻略创作者
          <a href="https://search.bilibili.com/all?keyword=YZ-%E6%9C%88%E5%92%92+%E7%BB%88%E6%9C%AB%E5%9C%B0" target="_blank" rel="noopener noreferrer">@YZ-月咒</a>
          及终末地玩家社区测试整理。
        </p>
      </div>
      <div class="footer-links">
        <a href="https://github.com/so1ve/efkit" target="_blank" rel="noopener noreferrer">GitHub 仓库</a>
        <a href="https://github.com/so1ve/efkit/issues" target="_blank" rel="noopener noreferrer">问题反馈</a>
        <span>by <a href="https://github.com/so1ve" target="_blank" rel="noopener noreferrer">Ray</a></span>
      </div>
    </div>
  </footer>

  <nav data-tour="nav-architecture" data-testid="mobile-bottom-nav" aria-label="efkit 底部功能导航" class="mobile-nav">
    {#each mobileNav as item (item.id)}
      {const isActive = $derived(activeTool === item.id)}
      {const Icon = $derived(item.icon)}
      <a href={item.href} aria-current={isActive ? "page" : undefined} class={["mobile-tab", isActive && "is-active"]}>
        {#if isActive}
          <span class="mobile-tab-bar" aria-hidden="true"></span>
        {/if}
        <span class="mobile-tab-icon">
          <Icon size={17} strokeWidth={isActive ? 2.3 : 1.9} />
          {#if item.badge != null}
            <span class="mobile-tab-badge font-display-num">{item.badge}</span>
          {/if}
        </span>
        <span class="mobile-tab-label">{item.label}</span>
      </a>
    {/each}
  </nav>
</div>

<style>
  .app-shell {
    display: flex;
    flex-direction: column;
    min-height: 100vh;
    padding-bottom: calc(3.6rem + env(safe-area-inset-bottom));
  }
  @media (min-width: 768px) {
    .app-shell { padding-bottom: 0; }
  }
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
    .top-bar-inner {
      height: auto;
      padding: 0.625rem 1.5rem;
    }
  }
  .brand-link {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-width: 0;
    flex-shrink: 0;
    border-radius: 4px;
  }
  .brand-mark {
    width: 1.25rem;
    height: 1.25rem;
    color: var(--ink);
    flex-shrink: 0;
  }
  @media (min-width: 640px) {
    .brand-mark { width: 1.375rem; height: 1.375rem; }
  }
  .brand-name {
    font-size: 1rem;
    font-weight: 800;
    line-height: 1;
    letter-spacing: -0.03em;
    color: var(--ink);
  }
  .mobile-page-tag {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    padding: 0.15rem 0.4rem;
    border-radius: 4px;
    background: var(--surface-subtle);
    font-size: 0.6875rem;
    font-weight: 700;
    color: var(--ink-secondary);
  }
  @media (min-width: 768px) {
    .mobile-page-tag { display: none; }
  }
  .desktop-nav {
    display: none;
    align-items: center;
    gap: 0.5rem;
    margin-left: 0.25rem;
    margin-right: auto;
  }
  @media (min-width: 768px) {
    .desktop-nav { display: flex; }
  }
  .nav-group {
    display: inline-flex;
    align-items: center;
    padding: 2px;
    border-radius: 6px;
    border: 1px solid var(--border);
    background: var(--surface-subtle);
  }
  .nav-link {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    height: 1.75rem;
    padding: 0 0.625rem;
    border-radius: 4px;
    font-size: 0.75rem;
    font-weight: 500;
    color: var(--ink-muted);
    white-space: nowrap;
    transition: color 0.12s ease, background-color 0.12s ease;
  }
  .nav-link:hover {
    color: var(--ink);
  }
  .nav-link.is-active {
    background: var(--surface);
    color: var(--ink);
    font-weight: 600;
    box-shadow: var(--shadow-xs);
    outline: 1px solid color-mix(in srgb, var(--border) 75%, transparent);
  }
  .nav-badge {
    padding: 0 0.25rem;
    border-radius: 3px;
    background: var(--surface-subtle);
    color: var(--ink-muted);
    font-size: 0.625rem;
    font-weight: 600;
  }
  .nav-badge--accent {
    background: var(--accent-bg);
    color: var(--ink);
    font-weight: 700;
  }
  .top-actions {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    flex-shrink: 0;
  }
  @media (min-width: 640px) {
    .top-actions { gap: 0.375rem; }
  }
  .undo-group {
    display: inline-flex;
    height: 2rem;
    overflow: hidden;
    border-radius: 6px;
    border: 1px solid var(--border);
    background: var(--surface);
  }
  .undo-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.25rem;
    height: 100%;
    padding: 0 0.5rem;
    border: 0;
    background: transparent;
    color: var(--ink-secondary);
    font-size: 0.75rem;
    font-weight: 500;
  }
  .undo-btn + .undo-btn {
    border-left: 1px solid var(--border);
  }
  .undo-btn--icon {
    width: 2rem;
    padding: 0;
  }
  .undo-btn:hover:not(:disabled) {
    background: var(--surface-subtle);
    color: var(--ink);
  }
  .undo-btn:disabled {
    opacity: 0.35;
    cursor: not-allowed;
  }
  .tour-icon {
    display: inline-flex;
    color: var(--cat-clue);
  }
  .tour-dot {
    width: 6px;
    height: 6px;
    border-radius: 999px;
    background: var(--accent-bright);
  }
  .hide-xs {
    display: none;
  }
  .only-xs {
    display: block;
  }
  @media (min-width: 640px) {
    .hide-xs { display: inline-flex; }
    .only-xs { display: none; }
  }
  :global(.mobile-more-panel) {
    width: 12rem;
    padding: 0.25rem;
  }
  .more-menu {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .more-row {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
    font-weight: 600;
  }
  .app-main {
    flex: 1;
    width: 100%;
    max-width: 1440px;
    margin: 0 auto;
    padding: 0.875rem 0.75rem;
  }
  @media (min-width: 640px) {
    .app-main { padding: 1.25rem 1.5rem; }
  }
  .banner {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    margin-bottom: 1rem;
    padding: 0.5rem 0.875rem;
    border-radius: 6px;
    font-size: 0.75rem;
    font-weight: 500;
  }
  .banner--error {
    border: 1px solid color-mix(in srgb, var(--danger) 35%, transparent);
    background: var(--danger-bg);
    color: var(--danger);
  }
  .banner--ok {
    border: 1px solid color-mix(in srgb, var(--ok) 35%, transparent);
    background: var(--ok-bg);
    color: var(--ok);
  }
  .banner-actions {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .banner-close {
    display: inline-flex;
    padding: 2px;
    border: 0;
    background: transparent;
    color: inherit;
  }
  .app-footer {
    margin-top: 2.5rem;
    border-top: 1px solid var(--border);
    background: color-mix(in srgb, var(--surface) 85%, transparent);
  }
  .footer-inner {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    max-width: 1440px;
    margin: 0 auto;
    padding: 1.25rem 1rem;
    font-size: 0.75rem;
    color: var(--ink-muted);
  }
  @media (min-width: 768px) {
    .footer-inner {
      flex-direction: row;
      align-items: center;
      justify-content: space-between;
      padding: 1.25rem 1.5rem;
    }
  }
  .footer-left {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }
  .footer-left p {
    margin: 0;
    max-width: 48rem;
    font-size: 0.6875rem;
    line-height: 1.55;
  }
  .footer-left a,
  .footer-links a {
    font-weight: 500;
    color: var(--ink-secondary);
  }
  .footer-left a:hover,
  .footer-links a:hover {
    color: var(--ink);
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  .footer-brand {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
    color: var(--ink);
  }
  .footer-brand span {
    font-size: 0.75rem;
    font-weight: 500;
    color: var(--ink-secondary);
  }
  .footer-links {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.35rem 1rem;
    flex-shrink: 0;
  }
  .mobile-nav {
    position: fixed;
    inset-inline: 0;
    bottom: 0;
    z-index: var(--z-nav);
    display: grid;
    grid-template-columns: repeat(7, minmax(0, 1fr));
    height: calc(52px + env(safe-area-inset-bottom));
    padding-bottom: env(safe-area-inset-bottom);
    border-top: 1px solid var(--border-strong);
    background: color-mix(in srgb, var(--surface) 96%, transparent);
    backdrop-filter: blur(12px);
  }
  @media (min-width: 768px) {
    .mobile-nav { display: none; }
  }
  .mobile-tab {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
    color: var(--ink-muted);
    font-weight: 500;
  }
  .mobile-tab.is-active {
    color: var(--ink);
    font-weight: 700;
  }
  .mobile-tab-bar {
    position: absolute;
    inset-inline: 0.75rem;
    top: 0;
    height: 2.5px;
    border-radius: 0 0 999px 999px;
    background: var(--accent-bright);
  }
  .mobile-tab-icon {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }
  .mobile-tab-badge {
    position: absolute;
    top: -5px;
    right: -12px;
    padding: 0 4px;
    border-radius: 999px;
    background: var(--accent-bright);
    color: var(--accent-ink);
    font-size: 9.5px;
    line-height: 13px;
    font-weight: 800;
  }
  .mobile-tab-label {
    font-size: 10.5px;
    line-height: 1;
  }
</style>
