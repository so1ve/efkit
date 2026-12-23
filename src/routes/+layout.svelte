<script lang="ts">
  import "overlayscrollbars/overlayscrollbars.css";
  import "#lib/styles/tokens.css";
  import "#lib/styles/base.css";
  import "#lib/styles/primitives.css";
  import "#lib/styles/overlays.css";

  import { afterNavigate } from "$app/navigation";
  import { navigating, page } from "$app/state";
  import { Tooltip } from "bits-ui";
  import { onMount } from "svelte";
  import { OverlayScrollbars } from "overlayscrollbars";
  import {
    EF_BODY_SCROLLBAR_OPTIONS,
    ensureOverlayScrollbarsPlugins,
  } from "#lib/components/ui/ScrollArea.svelte";
  import { ModeWatcher } from "mode-watcher";
  import type { Snippet } from "svelte";
  import { Toaster } from "svelte-sonner";
  import { resolveRouteId } from "#lib/routes";
  import { uiPrefs } from "#lib/stores/ui-prefs.svelte";
  import DesktopHeader from "./_layout/DesktopHeader.svelte";
  import GlobalShortcuts from "./_layout/GlobalShortcuts.svelte";
  import MobileNavBar from "./_layout/MobileNavBar.svelte";

  let { children }: { children: Snippet } = $props();

  const activeRoute = $derived(resolveRouteId(page.route.id));

  onMount(() => {
    const boot = document.getElementById("ef-boot");
    const bootStyle = document.getElementById("ef-boot-style");
    let bootCleanupTimer: ReturnType<typeof setTimeout> | null = null;
    if (boot) {
      const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
      const onBootTransitionEnd = (e: TransitionEvent) => {
        if (e.target === boot && e.propertyName === "opacity") cleanup();
      };
      const cleanup = () => {
        if (bootCleanupTimer !== null) {
          clearTimeout(bootCleanupTimer);
          bootCleanupTimer = null;
        }
        boot.removeEventListener("transitionend", onBootTransitionEnd);
        boot.remove();
        bootStyle?.remove();
      };
      if (reducedMotion) {
        cleanup();
      } else {
        requestAnimationFrame(() => {
          boot.classList.add("is-leaving");
          boot.addEventListener("transitionend", onBootTransitionEnd);
          bootCleanupTimer = setTimeout(cleanup, 420);
        });
      }
    } else {
      bootStyle?.remove();
    }
    ensureOverlayScrollbarsPlugins();
    const os = OverlayScrollbars(
      { target: document.body, cancel: { body: null } },
      EF_BODY_SCROLLBAR_OPTIONS,
    );
    return () => {
      if (bootCleanupTimer !== null) clearTimeout(bootCleanupTimer);
      os.destroy();
    };
  });

  afterNavigate(({ from, to }) => {
    if (from?.url.pathname !== to?.url.pathname) {
      window.scrollTo({ top: 0, behavior: "instant" as ScrollBehavior });
    }
    const nextRoute = resolveRouteId(to?.route.id);
    if (nextRoute !== "home") {
      uiPrefs.lastTool = nextRoute;
    }
  });
</script>

<ModeWatcher />
<Toaster richColors position="top-right" />
{#if navigating.to}
  <div class="nav-progress" role="progressbar" aria-label="页面加载中">
    <span class="nav-progress-bar"></span>
  </div>
{/if}
<GlobalShortcuts {activeRoute} />

<Tooltip.Provider>
  <div class="app-shell">
    <DesktopHeader {activeRoute} />

    <main class="app-main">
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

    <MobileNavBar {activeRoute} />
  </div>
</Tooltip.Provider>

<style>
  .app-shell {
    display: flex;
    flex-direction: column;
    min-height: 100vh;
    padding-bottom: calc(3.6rem + env(safe-area-inset-bottom));
    animation: app-shell-reveal 0.28s cubic-bezier(0.22, 1, 0.36, 1) 0.08s backwards;
  }
  @media (min-width: 768px) { .app-shell { padding-bottom: 0; } }
  .app-main {
    flex: 1;
    width: 100%;
    max-width: 1440px;
    margin: 0 auto;
    padding: 0.875rem 0.75rem;
    animation: app-main-reveal 0.32s cubic-bezier(0.22, 1, 0.36, 1) 0.08s backwards;
  }
  @keyframes app-shell-reveal {
    from { opacity: 0; }
    to { opacity: 1; }
  }
  @keyframes app-main-reveal {
    from { transform: translateY(8px); }
    to { transform: translateY(0); }
  }
  @media (prefers-reduced-motion: reduce) {
    .app-shell,
    .app-main {
      animation: none;
    }
  }
  @media (min-width: 640px) { .app-main { padding: 1.25rem 1.5rem; } }
  .app-footer {
    margin-top: 2.5rem;
    border-top: 1px solid var(--border);
    background: color-mix(in srgb, var(--surface) 85%, transparent);
  }
  .footer-inner {
    display: flex; flex-direction: column; gap: 0.75rem;
    max-width: 1440px; margin: 0 auto; padding: 1.25rem 1rem;
    font-size: 0.75rem; color: var(--ink-muted);
  }
  @media (min-width: 768px) {
    .footer-inner {
      flex-direction: row; align-items: center; justify-content: space-between;
      padding: 1.25rem 1.5rem;
    }
  }
  .footer-left { display: flex; flex-direction: column; gap: 0.35rem; }
  .footer-left p { margin: 0; max-width: 48rem; font-size: 0.6875rem; line-height: 1.55; }
  .footer-left a, .footer-links a { font-weight: 500; color: var(--ink-secondary); }
  .footer-left a:hover, .footer-links a:hover {
    color: var(--ink); text-decoration: underline; text-underline-offset: 3px;
  }
  .footer-brand { display: flex; flex-wrap: wrap; align-items: center; gap: 0.5rem; color: var(--ink); }
  .footer-brand span { font-size: 0.75rem; font-weight: 500; color: var(--ink-secondary); }
  .footer-links { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem 1rem; flex-shrink: 0; }
  .nav-progress {
    position: fixed;
    inset: 0 0 auto 0;
    z-index: 120;
    height: 2px;
    pointer-events: none;
    overflow: hidden;
    background: color-mix(in srgb, var(--accent) 18%, transparent);
    opacity: 0;
    animation: nav-progress-in 0.12s ease 0.1s forwards;
  }
  .nav-progress-bar {
    display: block;
    width: 38%;
    height: 100%;
    background: var(--accent);
    animation: nav-progress-slide 1s cubic-bezier(0.4, 0, 0.2, 1) infinite;
  }
  @keyframes nav-progress-in {
    to { opacity: 1; }
  }
  @keyframes nav-progress-slide {
    0% { transform: translateX(-110%); }
    100% { transform: translateX(280%); }
  }
  @media (prefers-reduced-motion: reduce) {
    .nav-progress { opacity: 1; animation: none; }
    .nav-progress-bar { width: 60%; animation: none; }
  }
</style>
