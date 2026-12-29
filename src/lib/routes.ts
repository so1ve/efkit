import {
  OPERATOR_META,
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";

export type AppRouteId =
  | "home"
  | "combat"
  | "planner"
  | "essence"
  | "dijiang"
  | "operators"
  | "weapons"
  | "inventory";

export type ToolRouteId = Exclude<AppRouteId, "home">;

export interface RouteMeta {
  readonly id: ToolRouteId;
  readonly href: string;
  readonly label: string;
  readonly shortLabel: string;
  readonly group: "tools" | "data";
  readonly title: string;
  readonly description: string;
  readonly hasTour: boolean;
}

export const ROUTES: readonly RouteMeta[] = [
  {
    id: "combat",
    href: "/combat",
    label: "战斗排轴",
    shortLabel: "排轴",
    group: "tools",
    title: "战斗排轴与伤害计算 | EFKit",
    description: "三档自动排轴、装备与充能优化、充能拉表与多轨时间轴",
    hasTour: true,
  },
  {
    id: "planner",
    href: "/planner",
    label: "养成规划",
    shortLabel: "养成",
    group: "tools",
    title: "养成规划 | EFKit",
    description: "干员与武器升级材料计算、仓库扣减与副本刷取路线",
    hasTour: true,
  },
  {
    id: "essence",
    href: "/essence",
    label: "基质联刷",
    shortLabel: "基质",
    group: "tools",
    title: "武器基质联刷 | EFKit",
    description: "重度能量淤积点预刻写求解与掉落无瑕基质防误拆速查",
    hasTour: true,
  },
  {
    id: "dijiang",
    href: "/dijiang",
    label: "帝江号排班",
    shortLabel: "排班",
    group: "tools",
    title: "帝江号排班 | EFKit",
    description: "全舱室两班制稳态排班、24h 心情曲线与线索精准调班",
    hasTour: true,
  },
  {
    id: "operators",
    href: "/operators",
    label: "干员",
    shortLabel: "干员",
    group: "data",
    title: "干员名册与图鉴 | EFKit",
    description: "维护全员持有状态、精阶与技能，查看 36 名干员技能倍率、潜能与推荐配队",
    hasTour: true,
  },
  {
    id: "weapons",
    href: "/weapons",
    label: "武器",
    shortLabel: "武器",
    group: "data",
    title: "武器库与图鉴 | EFKit",
    description: "独立管理全武器持有、突破等级、潜能与基质毕业状态，双向查看装备干员",
    hasTour: true,
  },
  {
    id: "inventory",
    href: "/inventory",
    label: "材料仓库",
    shortLabel: "仓库",
    group: "data",
    title: "材料仓库 | EFKit",
    description: "记录背包养成材料与货币库存，实时联动养成缺口",
    hasTour: true,
  },
] as const;

export const ROUTE_BY_ID: Record<ToolRouteId, RouteMeta> = Object.fromEntries(
  ROUTES.map((r) => [r.id, r]),
) as Record<ToolRouteId, RouteMeta>;

export const TOOL_ROUTES = ROUTES.filter((r) => r.group === "tools");
export const DATA_ROUTES = ROUTES.filter((r) => r.group === "data");

export function resolveRouteId(svelteRouteId: string | null | undefined): AppRouteId {
  if (!svelteRouteId || svelteRouteId === "/") return "home";
  if (svelteRouteId.startsWith("/combat")) return "combat";
  if (svelteRouteId.startsWith("/planner")) return "planner";
  if (svelteRouteId.startsWith("/essence")) return "essence";
  if (svelteRouteId.startsWith("/dijiang")) return "dijiang";
  if (svelteRouteId.startsWith("/operators")) return "operators";
  if (svelteRouteId.startsWith("/weapons")) return "weapons";
  if (svelteRouteId.startsWith("/inventory")) return "inventory";
  return "home";
}

export function operatorAtlasHref(idOrName: string): string {
  const id = resolveOperatorId(idOrName);
  return id ? `/operators/${OPERATOR_META[id].slug}` : "/operators";
}

export function operatorBuildHref(idOrName: string): string {
  const id = resolveOperatorId(idOrName);
  return id ? `/operators/${OPERATOR_META[id].slug}?tab=build` : "/operators";
}

export function operatorsHref(opts?: { q?: string; vision?: boolean }): string {
  const params = new URLSearchParams();
  if (opts?.q?.trim()) params.set("q", opts.q.trim());
  if (opts?.vision) params.set("vision", "1");
  const qs = params.toString();
  return qs ? `/operators?${qs}` : "/operators";
}

export function weaponHref(weaponId: string): string {
  return weaponId ? `/weapons?weapon=${encodeURIComponent(weaponId)}` : "/weapons";
}

export function weaponsHref(opts?: { q?: string; weapon?: string }): string {
  const params = new URLSearchParams();
  if (opts?.q?.trim()) params.set("q", opts.q.trim());
  if (opts?.weapon?.trim()) params.set("weapon", opts.weapon.trim());
  const qs = params.toString();
  return qs ? `/weapons?${qs}` : "/weapons";
}

export function combatPresetHref(presetId: string): string {
  return `/combat?preset=${encodeURIComponent(presetId)}`;
}

export function combatOperatorHref(operatorId: OperatorId): string {
  return `/combat?op=${encodeURIComponent(OPERATOR_META[operatorId].slug)}`;
}

export function essenceFocusHref(weaponId: string): string {
  return `/essence?focus=${encodeURIComponent(weaponId)}`;
}

export function plannerHref(): string {
  return "/planner";
}
