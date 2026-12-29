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
  } from "#lib/utils/scroll-area";
  import { ModeWatcher } from "mode-watcher";
  import type { Snippet } from "svelte";
  import { Toaster } from "svelte-sonner";
  import { resolveRouteId } from "#lib/routes";
  import ProgressBar from "#lib/components/ui/ProgressBar.svelte";
  import { setActiveHistoryRoute } from "#lib/stores/history.svelte";
  import { syncHubStore } from "#lib/stores/sync-hub.svelte";
  import BrandMark from "./_layout/BrandMark.svelte";
  import DesktopHeader from "./_layout/DesktopHeader.svelte";
  import GlobalShortcuts from "./_layout/GlobalShortcuts.svelte";
  import MobileNavBar from "./_layout/MobileNavBar.svelte";

  let { children }: { children: Snippet } = $props();

  const activeRoute = $derived(resolveRouteId(page.route.id || page.url.pathname));
  $effect(() => {
    setActiveHistoryRoute(activeRoute);
    return () => setActiveHistoryRoute(null);
  });
  let revealing = $state(
    typeof document !== "undefined" && document.getElementById("ef-boot") !== null,
  );
  let syncHubLoaded = $state(false);
  $effect(() => {
    if (syncHubStore.open) syncHubLoaded = true;
  });

  onMount(() => {
    const boot = document.getElementById("ef-boot");
    const bootStyle = document.getElementById("ef-boot-style");
    let bootRaf: number | null = null;
    let bootCleanupTimer: ReturnType<typeof setTimeout> | null = null;
    let cleanupBoot: (() => void) | null = null;
    if (boot) {
      const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
      const onBootTransitionEnd = (e: TransitionEvent) => {
        if (e.target === boot && e.propertyName === "opacity") cleanup();
      };
      const cleanup = () => {
        if (bootRaf !== null) {
          cancelAnimationFrame(bootRaf);
          bootRaf = null;
        }
        if (bootCleanupTimer !== null) {
          clearTimeout(bootCleanupTimer);
          bootCleanupTimer = null;
        }
        boot.removeEventListener("transitionend", onBootTransitionEnd);
        boot.remove();
        bootStyle?.remove();
      };
      cleanupBoot = cleanup;
      if (reducedMotion) {
        revealing = false;
        cleanup();
      } else {
        bootRaf = requestAnimationFrame(() => {
          bootRaf = null;
          boot.classList.add("is-leaving");
          boot.addEventListener("transitionend", onBootTransitionEnd);
          bootCleanupTimer = setTimeout(cleanup, 420);
        });
      }
    } else {
      revealing = false;
      bootStyle?.remove();
    }
    ensureOverlayScrollbarsPlugins();
    const os = OverlayScrollbars(
      { target: document.body, cancel: { body: null } },
      EF_BODY_SCROLLBAR_OPTIONS,
    );
    return () => {
      cleanupBoot?.();
      os.destroy();
    };
  });

  afterNavigate(({ from, to }) => {
    if (from?.url.pathname !== to?.url.pathname) {
      window.scrollTo({ top: 0, behavior: "instant" as ScrollBehavior });
    }
  });
</script>

<ModeWatcher />
<Toaster
  richColors
  position="bottom-right"
  class="ef-toaster"
  offset={{ bottom: "1rem", right: "1rem" }}
  mobileOffset={{
    bottom: "calc(4.25rem + env(safe-area-inset-bottom))",
    right: "0.75rem",
    left: "0.75rem",
  }}
/>
<ProgressBar fixedTop active={Boolean(navigating.to)} label="页面加载中" />
<GlobalShortcuts {activeRoute} />

<Tooltip.Provider delayDuration={200} skipDelayDuration={300}>
  <div class={["app-shell", revealing && "is-revealing"]}>
    <DesktopHeader {activeRoute} />

    <main
      class="app-main"
      onanimationend={(e) => {
        if (e.target === e.currentTarget) revealing = false;
      }}
    >
      {@render children()}
    </main>

    <footer class="app-footer">
      <div class="footer-inner">
        <div class="footer-left">
          <div class="footer-brand">
            <BrandMark size={16} />
            <strong>EFKit</strong>
            <span>非官方《明日方舟：终末地》工具箱</span>
          </div>
          <p>
            与鹰角网络 / 峘形山 / Gryphline 无关，素材版权归原权利人，数据仅存本地。配队参考
            <a href="https://search.bilibili.com/all?keyword=YZ-%E6%9C%88%E5%92%92+%E7%BB%88%E6%9C%AB%E5%9C%B0" target="_blank" rel="noopener noreferrer">@YZ-月咒</a>
            及玩家社区。
          </p>
        </div>
        <div class="footer-links">
          <a href="https://github.com/so1ve/efkit" target="_blank" rel="noopener noreferrer">GitHub</a>
          <a href="https://github.com/so1ve/efkit/issues" target="_blank" rel="noopener noreferrer">反馈</a>
          <span>by <a href="https://github.com/so1ve" target="_blank" rel="noopener noreferrer">Ray</a></span>
        </div>
      </div>
    </footer>

    <MobileNavBar {activeRoute} />
  </div>
  {#if syncHubLoaded}
    {#await import("#lib/components/game/SyncHubModal.svelte") then { default: SyncHubModal }}
      <SyncHubModal />
    {/await}
  {/if}
</Tooltip.Provider>

<style>
  .app-shell {
    display: flex;
    flex-direction: column;
    min-height: 100vh;
    padding-bottom: calc(3.6rem + env(safe-area-inset-bottom));
  }
  .app-shell.is-revealing {
    animation: app-shell-reveal 0.28s cubic-bezier(0.22, 1, 0.36, 1) 0.08s backwards;
  }
  @media (max-width: 767px) {
    :global(.ef-toaster[data-sonner-toaster][data-y-position="bottom"]) {
      bottom: calc(4.25rem + env(safe-area-inset-bottom));
    }
  }
  @media (min-width: 768px) { .app-shell { padding-bottom: 0; } }
  .app-main {
    flex: 1;
    width: 100%;
    max-width: 1440px;
    margin: 0 auto;
    padding: 0.875rem 0.75rem;
  }
  .app-shell.is-revealing .app-main {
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
    .app-shell.is-revealing,
    .app-shell.is-revealing .app-main {
      animation: none;
    }
  }
  @media (min-width: 640px) { .app-main { padding: 1.25rem 1.5rem; } }
  .app-footer {
    margin-top: 1.75rem;
    border-top: 1px solid var(--border);
    background: color-mix(in srgb, var(--surface) 85%, transparent);
  }
  .footer-inner {
    display: flex; flex-direction: column; gap: 0.5rem;
    max-width: 1440px; margin: 0 auto; padding: 0.875rem 1rem;
    font-size: 0.75rem; color: var(--ink-muted);
  }
  @media (min-width: 768px) {
    .footer-inner {
      flex-direction: row; align-items: center; justify-content: space-between;
      padding: 0.875rem 1.5rem;
    }
  }
  .footer-left { display: flex; flex-direction: column; gap: 0.2rem; }
  .footer-left p { margin: 0; max-width: 48rem; font-size: 0.6875rem; line-height: 1.55; }
  .footer-left a, .footer-links a { font-weight: 500; color: var(--ink-secondary); }
  .footer-left a:hover, .footer-links a:hover {
    color: var(--ink); text-decoration: underline; text-underline-offset: 3px;
  }
  .footer-brand { display: flex; flex-wrap: wrap; align-items: center; gap: 0.5rem; color: var(--ink); }
  .footer-brand span { font-size: 0.75rem; font-weight: 500; color: var(--ink-secondary); }
  .footer-links { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem 1rem; flex-shrink: 0; }
</style>
