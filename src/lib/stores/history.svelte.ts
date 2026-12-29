import { toast } from "svelte-sonner";
import { ROUTE_BY_ID, type AppRouteId } from "#lib/routes";
import {
  HistoryEngine,
  type HistoryEntryInfo,
  type RedoByIdResult,
  type TransactionMeta,
  type TxId,
  type UndoByIdResult,
  type WriteReason,
} from "#lib/utils/history.svelte";

export type {
  HistoryEntryInfo,
  RedoByIdResult,
  TransactionMeta,
  TxId,
  UndoByIdResult,
  WriteReason,
};

const ROUTE_LABELS: Readonly<Record<AppRouteId, string>> = {
  home: "首页",
  combat: ROUTE_BY_ID.combat.label,
  planner: ROUTE_BY_ID.planner.label,
  essence: ROUTE_BY_ID.essence.label,
  dijiang: ROUTE_BY_ID.dijiang.label,
  operators: "干员名册",
  weapons: "武器库",
  inventory: ROUTE_BY_ID.inventory.label,
};

let activeRoute = $state<AppRouteId | undefined>(undefined);

export function setActiveHistoryRoute(route: AppRouteId | null): void {
  activeRoute = route ?? undefined;
}

export function getActiveHistoryRoute(): AppRouteId | undefined {
  return activeRoute;
}

export const appHistory = new HistoryEngine({
  limit: 60,
  defaultRoute: getActiveHistoryRoute,
});

export function getRouteLabel(route?: string): string | null {
  if (!route) return null;
  return Object.hasOwn(ROUTE_LABELS, route)
    ? ROUTE_LABELS[route as AppRouteId]
    : null;
}

function showCrossRouteToast(
  kind: "undo" | "redo",
  entry: HistoryEntryInfo,
  currentRoute?: AppRouteId,
): void {
  if (!currentRoute || !entry.route || entry.route === currentRoute) {
    return;
  }
  const routeLabel = getRouteLabel(entry.route) ?? entry.route;
  if (kind === "undo") {
    toast.info(`已撤销「${routeLabel}」：${entry.label}`, {
      action: {
        label: "重做",
        onClick: () => {
          const res = appHistory.redoById(entry.id);
          if (res.status === "redone") {
            const liveRoute = getActiveHistoryRoute() ?? currentRoute;
            showCrossRouteToast("redo", res.entry, liveRoute);
          } else if (
            res.status === "stale" ||
            appHistory.undoEntry?.id !== entry.id
          ) {
            toast.info("已有后续修改，请使用顶部重做按序恢复");
          }
        },
      },
    });
    return;
  }
  toast.info(`已重做「${routeLabel}」：${entry.label}`, {
    action: {
      label: "撤销",
      onClick: () => {
        const res = appHistory.undoById(entry.id);
        if (res.status === "undone") {
          const liveRoute = getActiveHistoryRoute() ?? currentRoute;
          showCrossRouteToast("undo", res.entry, liveRoute);
        } else if (res.status === "stale") {
          toast.info("已有后续修改，请使用顶部撤销按序回退");
        }
      },
    },
  });
}

export function performUndo(
  currentRoute?: AppRouteId,
): HistoryEntryInfo | null {
  const entry = appHistory.undo();
  if (entry) {
    showCrossRouteToast("undo", entry, currentRoute ?? getActiveHistoryRoute());
  }
  return entry;
}

export function performRedo(
  currentRoute?: AppRouteId,
): HistoryEntryInfo | null {
  const entry = appHistory.redo();
  if (entry) {
    showCrossRouteToast("redo", entry, currentRoute ?? getActiveHistoryRoute());
  }
  return entry;
}

export function toastWithUndo(
  message: string,
  txId: TxId | null,
  variant: "success" | "info" | "warning" = "success",
): void {
  if (txId === null) {
    toast[variant](message);
    return;
  }
  toast[variant](message, {
    action: {
      label: "撤销",
      onClick: () => {
        const res = appHistory.undoById(txId);
        if (res.status === "stale") {
          toast.info("已有后续修改，请使用顶部撤销按序回退");
        }
      },
    },
  });
}
