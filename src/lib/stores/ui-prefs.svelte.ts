import { ROUTE_BY_ID, type ToolRouteId } from "#lib/routes";
import { createPersistedSlice } from "#lib/utils/storage";

const SEEN_TOURS_KEY = "efkit:seen_tours";
const AUTO_OPEN_KEY = "efkit:auto_open_last_tool";
const LAST_TOOL_KEY = "efkit:last_tool";

function isToolRouteId(v: unknown): v is ToolRouteId {
  return typeof v === "string" && Object.hasOwn(ROUTE_BY_ID, v);
}

function sanitizeSeenTours(raw: unknown): ToolRouteId[] {
  if (!Array.isArray(raw)) return [];
  const seen = new Set<ToolRouteId>();
  const out: ToolRouteId[] = [];
  for (const item of raw) {
    if (isToolRouteId(item) && !seen.has(item)) {
      seen.add(item);
      out.push(item);
    }
  }
  return out;
}

class UiPrefsStore {
  private readonly seenToursSlice = createPersistedSlice<ToolRouteId[]>({
    key: SEEN_TOURS_KEY,
    label: "引导记录",
    fallback: () => [],
    sanitize: sanitizeSeenTours,
    warnOnUnavailable: false,
  });

  private readonly autoOpenLastToolSlice = createPersistedSlice<boolean>({
    key: AUTO_OPEN_KEY,
    label: "首页偏好",
    fallback: () => false,
    sanitize: (v) => v === true,
    warnOnUnavailable: false,
  });

  private readonly lastToolSlice = createPersistedSlice<ToolRouteId>({
    key: LAST_TOOL_KEY,
    label: "上次工具记录",
    fallback: () => "combat",
    sanitize: (v) => (isToolRouteId(v) ? v : "combat"),
    warnOnUnavailable: false,
  });

  private readonly seenToursSet = $derived(new Set(this.seenToursSlice.current));

  get autoOpenLastTool(): boolean {
    return this.autoOpenLastToolSlice.current;
  }

  set autoOpenLastTool(next: boolean) {
    this.autoOpenLastToolSlice.current = next;
  }

  get lastTool(): ToolRouteId {
    return this.lastToolSlice.current;
  }

  set lastTool(next: ToolRouteId) {
    this.lastToolSlice.current = next;
  }

  hasSeenTour(page: ToolRouteId): boolean {
    return this.seenToursSet.has(page);
  }

  markTourSeen(page: ToolRouteId): void {
    if (this.seenToursSet.has(page)) return;
    this.seenToursSlice.current = [...this.seenToursSlice.current, page];
  }
}

export const uiPrefs = new UiPrefsStore();
