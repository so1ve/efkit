import type { ToolRouteId } from "#lib/routes";
import { buildTourSteps } from "./steps";

export interface TourOptions {
  page: ToolRouteId;
  setMobileConfigOpen?: (open: boolean) => void;
  onComplete?: () => void;
}

export async function startOnboardingTour({
  page,
  setMobileConfigOpen = () => {},
  onComplete,
}: TourOptions): Promise<void> {
  const [{ driver }] = await Promise.all([
    import("driver.js"),
    import("./tour.css"),
  ]);

  const isCompact = window.innerWidth < 1024;

  const begin = () => {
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
  };

  if (page === "dijiang" && isCompact) {
    setMobileConfigOpen(true);
    requestAnimationFrame(() => requestAnimationFrame(begin));
  } else {
    begin();
  }
}
