import type { DriveStep } from "driver.js";
import { tick } from "svelte";
import type { ToolRouteId } from "#lib/routes";

export interface TourStepContext {
  isCompact: boolean;
  setMobileConfigOpen: (open: boolean) => void;
  moveNext: () => void;
  movePrev: () => void;
}

export function hasVisibleElement(selector: string): boolean {
  const nodes = document.querySelectorAll(selector);
  for (const el of nodes) {
    const htmlEl = el as HTMLElement;
    if (htmlEl.offsetParent !== null || htmlEl.getClientRects().length > 0) {
      return true;
    }
  }
  return false;
}

export function findVisibleElement(selector: string): Element {
  const nodes = document.querySelectorAll(selector);
  for (const el of nodes) {
    const htmlEl = el as HTMLElement;
    if (htmlEl.offsetParent !== null || htmlEl.getClientRects().length > 0) {
      return el;
    }
  }
  return document.body;
}

export function buildTourSteps(
  page: ToolRouteId,
  ctx: TourStepContext,
): DriveStep[] {
  const { isCompact, setMobileConfigOpen, moveNext, movePrev } = ctx;

  switch (page) {
    case "planner":
      return [
        {
          element: () => findVisibleElement('[data-tour="nav-architecture"]'),
          popover: {
            title: "工具与底表自动互通",
            description:
              "左侧「战斗排轴 / 养成规划 / 基质刷取 / 帝江号排班」是计算工具，右侧「干员 / 武器 / 材料仓库」是账号底表与资料。底表改一次，各工具自动生效。",
            side: "bottom",
            align: "start",
          },
        },
        {
          element: () => findVisibleElement('[data-tour="planner-step1"]'),
          popover: {
            title: "第一步：添加干员并选定目标",
            description:
              "点「添加干员」加入队列（会自动以干员名册里的当前等级为起点）。日常直接点卡片上的「主力 80 / 80 精四专三 / 90 满配 / 基建精四」即可；需要单独指定某项技能或更换武器时，再点「细调」展开。",
            side: "bottom",
            align: "start",
          },
        },
        {
          element: () => findVisibleElement('[data-tour="planner-step2"]'),
          popover: {
            title: "第二步：扣减已有库存",
            description:
              "在右侧直接填入背包已有数量，或点每行右侧「✓」一键标为已齐，所有缺口与毕业天数会实时重算，并自动同步到「材料仓库」。",
            side: isCompact ? "top" : "left",
            align: "start",
          },
        },
        {
          element: () => findVisibleElement('[data-tour="planner-views"]'),
          popover: {
            title: "第三步：查看刷本路线与达成归档",
            description:
              "切到「刷本路线」即可查看每个协议空间副本要刷几把、培养舱三类质料各需几天。游戏里练完某位干员后，点卡片上的「达成」，会自动更新干员名册并从仓库扣减材料。",
            side: "bottom",
            align: "start",
          },
        },
      ];

    case "essence":
      return [
        {
          element: () => findVisibleElement('[data-tour="essence-step1"]'),
          popover: {
            title: "第一步：选定待刷基质的武器",
            description:
              "可一键同步「养成规划」队列或导入名册中的 5★/6★ 武器，也可手动搜索添加。刷出毕业基质后点「毕业」即可将其排除，剩余武器自动重算最优副本。",
            side: "bottom",
            align: "start",
          },
        },
        {
          element: () => findVisibleElement('[data-tour="essence-step2"]'),
          popover: {
            title: "第二步：抄作业预刻写（3 基础 + 1 锁定）",
            description:
              "求解器穷举全部 14 个重度能量淤积点 × 160 种刻写方案，直接给出该去哪个淤积点、刻写哪 3 条基础属性与哪 1 条锁定词条，并标出同方案顺带产出的其他专武毕业基质，防止误拆。",
            side: isCompact ? "top" : "left",
            align: "start",
          },
        },
        {
          element: () => findVisibleElement('[data-tour="essence-mode"]'),
          popover: {
            title: "第三步：掉落无瑕基质防误拆速查",
            description:
              "刷本掉出陌生词条组合的无瑕基质时，切到「掉落基质防误拆速查」点选词条，立刻查清它是不是某把 6★/5★ 专武的毕业胚子。",
            side: "bottom",
            align: "start",
          },
        },
      ];

    case "operators": {
      const isOperatorDetail =
        typeof document !== "undefined" &&
        document.querySelector('[data-tour="atlas-skills"], [data-tour="atlas-directory"]') !==
          null;

      if (isOperatorDetail) {
        return [
          {
            element: () => findVisibleElement('[data-tour="atlas-directory"]'),
            popover: {
              title: "快速切换干员档案",
              description:
                "在顶部导航条可快速切换其他干员或返回名册列表，并切换查看「技能与图鉴」或「练度配置」。",
              side: "bottom",
              align: "start",
            },
          },
          {
            element: () => findVisibleElement('[data-tour="atlas-skills"]'),
            popover: {
              title: "触发条件与技能效果分栏展示",
              description:
                "连携技单独列出触发条件，可切换技能等级预览倍率；双形态干员（如诀）支持就地切换阵诀 智 / 阵诀 意。",
              side: "top",
              align: "start",
            },
          },
          {
            element: () => findVisibleElement('[data-tour="atlas-links"]'),
            popover: {
              title: "直达排轴、基质与养成",
              description:
                "从干员详情可一键载入推荐配队进排轴、跳转基质刷取、加入养成规划或维护该干员练度。",
              side: "bottom",
              align: "end",
            },
          },
        ];
      }

      return [
        {
          element: () => findVisibleElement('[data-tour="roster-toolbar"]'),
          popover: {
            title: "筛选干员与批量调级",
            description:
              "可按持有状态、星级、属性、基建舱室或关键词筛选并排序干员；每张卡片可直接勾选持有，点「快编」原位编辑练度，或点「批量调级」展开精阶与等级快调。",
            side: "bottom",
            align: "start",
          },
        },
        {
          element: () => findVisibleElement('[data-tour="roster-vision"]'),
          popover: {
            title: "截图识别导入名册",
            description:
              "点「截图识别」可粘贴或上传游戏干员列表截图，本地识别头像与等级并批量更新名册。",
            side: "bottom",
            align: "end",
          },
        },
        {
          element: () => findVisibleElement('[data-tour="roster-card"]'),
          popover: {
            title: "查看干员图鉴与练度",
            description:
              "点击任一干员卡片进入详情页，可查看完整技能倍率、天赋潜能、推荐配队并维护武器与帝江号基建节点。",
            side: isCompact ? "top" : "right",
            align: "start",
          },
        },
      ];
    }

    case "weapons":
      return [
        {
          element: () => findVisibleElement('[data-tour="weapons-toolbar"]'),
          popover: {
            title: "独立管理账号武器库",
            description:
              "武器作为独立账号资产维护，可按持有状态、星级、类型、获取来源与基质状态筛选排序；点「批量调级」可快速录入突破等级、潜能与持有把数。",
            side: "bottom",
            align: "start",
          },
        },
        {
          element: () => findVisibleElement('[data-tour="weapons-card"]'),
          popover: {
            title: "点击武器查看技能与双向装配",
            description:
              "点击任意武器卡片可编辑突破、潜能与基质，并直接给适配干员装备或卸下；修改会实时同步到干员、养成规划、基质刷取与战斗排轴。",
            side: isCompact ? "top" : "right",
            align: "start",
          },
        },
      ];

    case "combat":
      return [
        {
          element: () => findVisibleElement('[data-tour="combat-presets"]'),
          popover: {
            title: "第一步：选择配队、练度与配装范围",
            description:
              "顶部切换练度设定（我的名册 / 0+1基准 / 5+6满配 / 自定义）与自动配装范围（仅配装备 / 武器+装备全自动 / 全部手动），并支持常态循环、满能爆发与限时挑战。",
            side: "bottom",
            align: "start",
          },
        },
        {
          element: () => findVisibleElement('[data-tour="combat-squad"]'),
          popover: {
            title: "第二步：站位、主控、定位与装备锁定",
            description:
              "01-04 站位与主控独立设置，可点卡片左右箭头或重选队友互换站位；手动修改过的武器或金装部位会自动锁定，点卡片书本图标可查看该干员完整技能。",
            side: "bottom",
            align: "start",
          },
        },
        {
          element: () =>
            findVisibleElement('[data-tour="combat-horizontal-axis"]'),
          popover: {
            title: "第三步：三档排轴与多轨时间轴",
            description:
              "同时生成「省心循环 / 进阶标准 / 极限上限」三档方案，按阶段分行展示关键操作（主控普攻与重击会自动补齐），支持展开多轨时间轴核对增益覆盖与技能时序。",
            side: "bottom",
            align: "start",
          },
        },
        {
          element: () =>
            findVisibleElement('[data-tour="combat-sheets"]'),
          popover: {
            title: "第四步：手动编轴、导入导出与充能拉表",
            description:
              "支持手动调整或导入导出排轴文本，自动标出无法施放或增益中断的步骤；底部提供充能阈值、武器、套装与潜能对比表。",
            side: "bottom",
            align: "start",
          },
        },
      ];

    case "inventory":
      return [
        {
          element: () => findVisibleElement('[data-tour="inventory-vision"]'),
          popover: {
            title: "第一步：背包截图一键识别",
            description:
              "截取游戏背包养成材料界面后点此粘贴（Ctrl+V）或上传多张截图，本地自动匹配材料图标与角标数量，核对切片后即可批量入库。",
            side: "bottom",
            align: "end",
          },
        },
        {
          element: () => findVisibleElement('[data-tour="inventory-mode"]'),
          popover: {
            title: "第二步：聚焦「当前规划所需」",
            description:
              "有养成目标时，默认只列出当前队列用得到的材料，不必在 35 种材料里大海捞针；需要盘点整个背包时可切回「全部材料」。",
            side: "bottom",
            align: "start",
          },
        },
        {
          element: () => findVisibleElement('[data-tour="inventory-grid"]'),
          popover: {
            title: "第三步：手动微调库存",
            description:
              "直接输入数量或点「+10」步进。每项材料下方都会实时显示养成队列还需要多少，填完后切回「养成规划」即可看到最新毕业天数。",
            side: "top",
            align: "start",
          },
        },
      ];

    case "dijiang":
      return [
        {
          element: () => findVisibleElement('[data-tour="roster"]'),
          popover: {
            title: "第一步：确认可用干员与中枢等级",
            description:
              "排班器自动读取「干员名册」中已持有的干员与精阶；可点「快速抽屉」就地勾选，或去顶栏「干员」集中维护。",
            side: isCompact ? "bottom" : "right",
            align: "start",
          },
        },
        {
          element: () => findVisibleElement('[data-tour="facilities"]'),
          popover: {
            title: "第二步：设定舱室等级与生产配方",
            description:
              "选择会客室、制造舱和培养舱等级，切换干员/武器经验配方与 9 个培养位配比。若有养成队列，也可点「按养成缺口填配比」一键对齐。",
            side: isCompact ? "top" : "right",
            align: "start",
          },
        },
        {
          element: () => findVisibleElement('[data-tour="strategy"]'),
          popover: {
            title: "第三步：好友助力与优先级（进阶项已收纳）",
            description:
              "日常只需决定是否开启「好友助力」并调整四类产出的先后顺序；低频的自定义权重与线索产速容忍度收纳在「进阶策略微调」里，随用随开。",
            side: isCompact ? "top" : "right",
            align: isCompact ? "start" : "center",
            onNextClick: () => {
              if (isCompact) {
                setMobileConfigOpen(false);
                void tick().then(moveNext);
              } else {
                moveNext();
              }
            },
          },
        },
        {
          element: () => findVisibleElement('[data-tour="generate"]'),
          popover: {
            title: "第四步：自动重算与手动重新求解",
            description:
              "调整舱室、干员或锁定约束后会自动重算最优两班制排班；手动换人或调整换班时间段后，可点这里重新按策略求解。",
            side: "bottom",
            align: "end",
            onPrevClick: () => {
              if (isCompact) {
                setMobileConfigOpen(true);
                void tick().then(movePrev);
              } else {
                movePrev();
              }
            },
          },
        },
        {
          element: () => findVisibleElement('[data-tour="quick-tweak"]'),
          popover: {
            title: "临时缺某条线索：一键调班",
            description:
              "平时保持「日常均衡」。临时缺哪条线索直接点「缺1-缺7」，照着黄色「换入」角标换人，补齐后点「恢复日常」一键还原。",
            side: "bottom",
            align: "start",
          },
        },
        {
          element: () => findVisibleElement('[data-tour="board"]'),
          popover: {
            title: "照表进驻、手动换人与心情曲线",
            description:
              "每张舱室卡顶部的 24h 分段滑块可直接拖动调整 A/B 班换班时间段，视图栏右侧可调整全船起始时刻；绿标「稳态」代表永不红脸。点击任意干员头像可手动换人，顶部标签还可查看 24h 心情曲线与线索分布。",
            side: "top",
            align: "start",
          },
        },
      ];
  }
}
