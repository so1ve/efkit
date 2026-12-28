import { tick } from "svelte";
import type { ToolRouteId } from "#lib/routes";
import { viewport } from "#lib/stores/viewport.svelte";
import { buildTourSteps } from "./steps";

export interface TourPageHooks {
  setMobileConfigOpen?: (open: boolean) => void;
  setActiveTab?: (tab: string) => void;
}

export interface TourOptions {
  page: ToolRouteId;
  onComplete?: () => void;
}

const pageHooksRegistry = new Map<ToolRouteId, TourPageHooks>();

/**
 * Registers page-private UI hooks for onboarding tours (e.g. toggling a mobile
 * drawer or switching to a specific tab). Returns an unregister cleanup function
 * suitable for returning directly from a Svelte `$effect`.
 */
export function registerTourHooks(
  routeId: ToolRouteId,
  hooks: TourPageHooks,
): () => void {
  pageHooksRegistry.set(routeId, hooks);
  return () => {
    if (pageHooksRegistry.get(routeId) === hooks) {
      pageHooksRegistry.delete(routeId);
    }
  };
}

export async function startOnboardingTour({
  page,
  onComplete,
}: TourOptions): Promise<void> {
  const [{ driver }] = await Promise.all([
    import("driver.js"),
    import("./tour.css"),
  ]);

  const isCompact = viewport.isCompact;
  const hooks = pageHooksRegistry.get(page);
  const setMobileConfigOpen = hooks?.setMobileConfigOpen ?? (() => {});

  if (page === "dijiang") {
    hooks?.setActiveTab?.("schedule");
    if (isCompact) {
      setMobileConfigOpen(true);
    }
    await tick();
  } else if (page === "operators" && hooks?.setActiveTab) {
    hooks.setActiveTab("dossier");
    await tick();
  }

  const tour = driver({
    showProgress: true,
    allowClose: true,
    animate: true,
    smoothScroll: true,
    overlayColor: "#0f1012",
    overlayOpacity: 0.56,
    stagePadding: 6,
    stageRadius: 6,
    popoverOffset: 12,
    popoverClass: "ef-tour-popover",
    nextBtnText: "下一步",
    prevBtnText: "上一步",
    doneBtnText: "知道了",
    progressText: "{{current}} / {{total}}",
    onDestroyed: () => {
      if (page === "dijiang" && isCompact) {
        setMobileConfigOpen(false);
      }
      onComplete?.();
    },
    steps: buildTourSteps(page, {
      isCompact,
      setMobileConfigOpen,
      moveNext: () => tour.moveNext(),
      movePrev: () => tour.movePrevious(),
    }),
  });

  tour.drive();
}
