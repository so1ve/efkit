import { driver, type DriveStep } from "driver.js";

const TOUR_SEEN_KEY = "dijiang:tour_seen";

export function hasSeenTour(): boolean {
  try {
    return localStorage.getItem(TOUR_SEEN_KEY) === "1";
  } catch {
    return true;
  }
}

export function markTourSeen(): void {
  try {
    localStorage.setItem(TOUR_SEEN_KEY, "1");
  } catch {
    // ignore storage errors
  }
}

function findVisibleElement(selector: string): Element {
  const nodes = document.querySelectorAll(selector);
  for (const el of nodes) {
    const htmlEl = el as HTMLElement;
    if (htmlEl.offsetParent !== null || htmlEl.getClientRects().length > 0) {
      return el;
    }
  }
  return document.body;
}

interface TourOptions {
  setMobileConfigOpen: (open: boolean) => void;
  onComplete?: () => void;
}

export function startOnboardingTour({ setMobileConfigOpen, onComplete }: TourOptions): void {
  const isCompact = window.innerWidth < 1024;

  const begin = () => {
    const steps: DriveStep[] = [
      {
        element: () => findVisibleElement('[data-tour="roster"]'),
        popover: {
          title: "第一步：配置你的干员名册",
          description:
            "点击「编辑干员与技能」勾选自己拥有的干员和精英化阶段；如果是全图鉴拉满，也可以直接点「全干员精四满级」或「导入 JSON」。",
          side: isCompact ? "bottom" : "right",
          align: "start",
        },
      },
      {
        element: () => findVisibleElement('[data-tour="facilities"]'),
        popover: {
          title: "第二步：设定舱室等级与产出",
          description:
            "直接点选总控中枢、会客室、制造舱和培养舱等级，切换制造舱的干员/武器经验类型，并分配培养位数量。",
          side: isCompact ? "top" : "right",
          align: "start",
        },
      },
      {
        element: () => findVisibleElement('[data-tour="strategy"]'),
        popover: {
          title: "第三步：好友助力与排班偏好",
          description:
            "习惯每天通过好友拜访补 2 次心情（≤70% 时 +30%）可开启「启用好友助力」，排班器会自动给出多日轮转方案；下方可调整线索/经验/培养的优先级或自定义权重。",
          side: isCompact ? "top" : "right",
          align: isCompact ? "start" : "center",
          onNextClick: () => {
            if (isCompact) {
              setMobileConfigOpen(false);
              requestAnimationFrame(() => tour.moveNext());
            } else {
              tour.moveNext();
            }
          },
        },
      },
      {
        element: () => findVisibleElement('[data-tour="generate"]'),
        popover: {
          title: "第四步：生成最优两班制排班",
          description:
            "改完配置或锁定了某些干员后，点这里重新计算最优排班方案。",
          side: "bottom",
          align: "end",
          onPrevClick: () => {
            if (isCompact) {
              setMobileConfigOpen(true);
              requestAnimationFrame(() => tour.movePrevious());
            } else {
              tour.movePrevious();
            }
          },
        },
      },
      {
        element: () => findVisibleElement('[data-tour="quick-tweak"]'),
        popover: {
          title: "临时缺线索：一键调班不迷路",
          description:
            "平时保持「日常均衡」。临时缺哪条线索直接点「缺1–缺7」，可选「零损 / 轻倾 / 强捞」或勾选「只动会客室」，照着黄色「换入」角标换人，补齐后点「恢复日常」一键还原。",
          side: "bottom",
          align: "start",
        },
      },
      {
        element: () => findVisibleElement('[data-tour="board"]'),
        popover: {
          title: "照表进驻、手动换人与锁定",
          description:
            "每个舱室右上角如 8h / 16h 表示 A 班与 B 班的轮换时长，绿标「稳态」代表长期轮换不红脸。点击任意干员头像可手动换人并实时重算；点击卡片右侧锁图标可固定该干员位置。",
          side: "top",
          align: "start",
        },
      },
      {
        element: () => findVisibleElement('[data-tour="tabs"]'),
        popover: {
          title: "查看 24h 心情曲线与线索分布",
          description:
            "这里可以随时切换查看各舱室任意时刻的逐小时心情变化、好友助力注入点，以及线索 1–7 的日均期望产出分布。",
          side: "bottom",
          align: "start",
        },
      },
    ];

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
      doneBtnText: "开始使用",
      progressText: "{{current}} / {{total}}",
      onDestroyed: () => {
        if (isCompact) {
          setMobileConfigOpen(false);
        }
        markTourSeen();
        onComplete?.();
      },
      steps,
    });

    tour.drive();
  };

  if (isCompact) {
    setMobileConfigOpen(true);
    requestAnimationFrame(() => requestAnimationFrame(begin));
  } else {
    begin();
  }
}
