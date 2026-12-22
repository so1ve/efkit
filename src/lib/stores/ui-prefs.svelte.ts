import { PersistedState } from "runed";
import { SvelteSet } from "svelte/reactivity";
import { ROUTE_BY_ID, type ToolRouteId } from "#lib/routes";
import { createMemoizedJsonSerializer } from "#lib/utils/storage";

const SEEN_TOURS_KEY = "efkit:seen_tours";
const AUTO_OPEN_KEY = "efkit:auto_open_last_tool";
const LAST_TOOL_KEY = "efkit:last_tool";

function isToolRouteId(v: unknown): v is ToolRouteId {
  return typeof v === "string" && Object.prototype.hasOwnProperty.call(ROUTE_BY_ID, v);
}

function readInitialSeenTours(): ToolRouteId[] {
  if (typeof window === "undefined") return [];
  try {
    const raw = localStorage.getItem(SEEN_TOURS_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw) as unknown;
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(isToolRouteId);
  } catch {
    return [];
  }
}

class UiPrefsStore {
  readonly seenTours = new SvelteSet<ToolRouteId>(readInitialSeenTours());

  readonly autoOpenLastToolState = new PersistedState<boolean>(AUTO_OPEN_KEY, false, {
    serializer: createMemoizedJsonSerializer<boolean>({
      label: "首页偏好",
      fallback: () => false,
      sanitize: (v) => v === true,
    }),
  });

  readonly lastToolState = new PersistedState<ToolRouteId>(LAST_TOOL_KEY, "combat", {
    serializer: createMemoizedJsonSerializer<ToolRouteId>({
      label: "上次工具记录",
      fallback: () => "combat",
      sanitize: (v) => (isToolRouteId(v) ? v : "combat"),
    }),
  });

  get autoOpenLastTool(): boolean {
    return this.autoOpenLastToolState.current;
  }

  set autoOpenLastTool(next: boolean) {
    this.autoOpenLastToolState.current = next;
  }

  get lastTool(): ToolRouteId {
    return this.lastToolState.current;
  }

  set lastTool(next: ToolRouteId) {
    this.lastToolState.current = next;
  }

  hasSeenTour(page: ToolRouteId): boolean {
    return this.seenTours.has(page);
  }

  markTourSeen(page: ToolRouteId): void {
    if (this.seenTours.has(page)) return;
    this.seenTours.add(page);
    if (typeof window !== "undefined") {
      try {
        localStorage.setItem(SEEN_TOURS_KEY, JSON.stringify([...this.seenTours]));
      } catch (err) {
        console.error("Failed to persist seen tours", err);
      }
    }
  }
}

export const uiPrefs = new UiPrefsStore();
