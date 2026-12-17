import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import {
  Activity,
  AlertTriangle,
  Check,
  CheckCircle2,
  GripVertical,
  Lock,
  Minus,
  Plus,
  Sparkles,
  Unlock,
} from "lucide-react";
import {
  clearEfkitDrag,
  startEfkitDrag,
  type DijiangOperatorDragPayload,
} from "../lib/dnd";
import { CATALOG_BY_NAME, operatorRoomTag, operatorTagSummary } from "../lib/game-data";
import type { Category, CenterResult, RoomLock, RoomResult, SolveOutput } from "../lib/types";
import { useDraggable, useDropZone } from "./dnd";
import { OperatorAvatar } from "./OperatorAvatar";
import { rarityColorVar, SearchInput, usePopoverDismiss } from "./OperatorControls";

interface ScheduleBoardProps {
  center: CenterResult;
  rooms: RoomResult[];
  baseline?: SolveOutput | null;
  locks: RoomLock[];
  ownedNames: string[];
  onToggleOperatorLock: (
    roomKey: RoomLock["room_key"],
    shift: "A" | "B",
    operatorName: string
  ) => void;
  onToggleHourLock: (roomKey: RoomLock["room_key"], hour: number) => void;
  onChangeHour: (roomKey: string, nextHour: number) => void;
  onSwapOperator: (roomKey: string, shift: "A" | "B", oldName: string, newName: string) => void;
  onInspectRoomCurve: (roomKey: string) => void;
}

interface OperatorPickerMenuProps {
  currentName: string;
  roomKey: string;
  roomCategory?: Category;
  ownedNames: string[];
  assignedLocation: Map<string, string>;
  onSelect: (newName: string) => void;
}

function roomAccentColor(category: Category | "center"): string {
  switch (category) {
    case "clue":
      return "var(--cat-clue)";
    case "op_exp":
      return "var(--cat-op)";
    case "wp_exp":
      return "var(--cat-wp)";
    case "grow":
      return "var(--cat-grow)";
    default:
      return "var(--ink-muted)";
  }
}

function OperatorPickerMenu({
  currentName,
  roomKey,
  roomCategory,
  ownedNames,
  assignedLocation,
  onSelect,
}: OperatorPickerMenuProps) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [menuStyle, setMenuStyle] = useState<React.CSSProperties | null>(null);
  const containerRef = useRef<HTMLDivElement | null>(null);
  const menuRef = useRef<HTMLDivElement | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);

  const updateMenuPosition = () => {
    const el = containerRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const menuWidth = 264;
    const menuHeight = 316;
    const spaceBelow = window.innerHeight - rect.bottom;
    const openUp = spaceBelow < menuHeight && rect.top > spaceBelow;
    const left = Math.max(12, Math.min(rect.left, window.innerWidth - menuWidth - 12));
    if (openUp) {
      setMenuStyle({
        position: "fixed",
        left,
        bottom: window.innerHeight - rect.top + 8,
        width: menuWidth,
        zIndex: 60,
      });
    } else {
      setMenuStyle({
        position: "fixed",
        left,
        top: rect.bottom + 8,
        width: menuWidth,
        zIndex: 60,
      });
    }
  };

  useLayoutEffect(() => {
    if (!open) return;
    updateMenuPosition();
  }, [open]);

  usePopoverDismiss(open, () => setOpen(false), [containerRef, menuRef]);

  useEffect(() => {
    if (!open) return;
    inputRef.current?.focus();
    const onReposition = () => updateMenuPosition();
    window.addEventListener("scroll", onReposition, true);
    window.addEventListener("resize", onReposition);
    return () => {
      window.removeEventListener("scroll", onReposition, true);
      window.removeEventListener("resize", onReposition);
    };
  }, [open]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return ownedNames;
    return ownedNames.filter((name) => {
      const op = CATALOG_BY_NAME.get(name);
      const tags = op ? operatorTagSummary(op).join(" ") : "";
      const hay = `${name} ${op?.enName ?? ""} ${tags}`.toLowerCase();
      return hay.includes(q);
    });
  }, [ownedNames, query]);

  const currentOp = CATALOG_BY_NAME.get(currentName);
  const allTags = currentOp ? operatorTagSummary(currentOp) : [];
  const roomTag = currentOp ? operatorRoomTag(currentOp, roomKey, roomCategory) : "—";

  return (
    <div ref={containerRef} className="relative min-w-0 flex-1">
      <button
        type="button"
        onClick={() => {
          setQuery("");
          setOpen((v) => !v);
        }}
        aria-haspopup="listbox"
        aria-expanded={open}
        className="flex w-full items-center gap-2 text-left min-w-0"
      >
        <div className="relative shrink-0 overflow-hidden rounded">
          <OperatorAvatar name={currentName} size="md" className="rounded-none" />
          <span
            aria-hidden
            className="absolute inset-x-0 bottom-0 h-[2.5px]"
            style={{ backgroundColor: rarityColorVar(currentOp?.rarity ?? 4) }}
          />
        </div>
        <div className="min-w-0 flex-1">
          <div className="truncate text-[13px] font-semibold leading-tight text-[var(--ink)]">
            {currentName}
          </div>
          <div
            title={allTags.length > 0 ? allTags.join(" / ") : roomTag}
            className="mt-0.5 truncate text-[10.5px] leading-tight text-[var(--ink-muted)]"
          >
            {roomTag}
          </div>
        </div>
      </button>

      {open &&
        menuStyle &&
        createPortal(
          <div
            ref={menuRef}
            role="listbox"
            aria-label={`替换干员 ${currentName}`}
            style={menuStyle}
            className="rounded-md border border-[var(--border-strong)] bg-[var(--surface)] shadow-xl overflow-hidden"
          >
            <div className="border-b border-[var(--border-subtle)] p-2">
              <SearchInput
                inputRef={inputRef}
                value={query}
                onChange={setQuery}
                allowClear
                placeholder="搜索替换干员..."
              />
            </div>
            <div className="max-h-64 overflow-y-auto py-1">
              {filtered.length === 0 ? (
                <div className="px-3 py-2 text-xs text-[var(--ink-muted)]">无匹配干员</div>
              ) : (
                filtered.map((cand) => {
                  const op = CATALOG_BY_NAME.get(cand);
                  const loc = assignedLocation.get(cand);
                  const tags = op ? operatorTagSummary(op).slice(0, 2) : [];
                  const selected = cand === currentName;
                  return (
                    <button
                      key={cand}
                      type="button"
                      role="option"
                      aria-selected={selected}
                      draggable
                      onDragStart={(e) =>
                        startEfkitDrag(e, {
                          channel: "dijiang-operator",
                          operatorName: cand,
                        })
                      }
                      onDragEnd={clearEfkitDrag}
                      onClick={() => {
                        setOpen(false);
                        onSelect(cand);
                      }}
                      className={`flex w-full cursor-grab items-center gap-2.5 px-2.5 py-1.5 text-left text-xs transition-colors active:cursor-grabbing ${
                        selected
                          ? "bg-[var(--accent-bg)] text-[var(--ink)]"
                          : "hover:bg-[var(--surface-subtle)] text-[var(--ink)]"
                      }`}
                    >
                      <OperatorAvatar name={cand} size="sm" />
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center justify-between gap-1">
                          <span className="truncate font-medium">{cand}</span>
                          {loc && (
                            <span className="shrink-0 text-[10px] text-[var(--ink-muted)]">
                              {loc}
                            </span>
                          )}
                        </div>
                        {tags.length > 0 && (
                          <div className="truncate text-[10px] text-[var(--ink-muted)]">
                            {tags.join(" / ")}
                          </div>
                        )}
                      </div>
                      {selected && (
                        <Check className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />
                      )}
                    </button>
                  );
                })
              )}
            </div>
          </div>,
          document.body
        )}
    </div>
  );
}

function DijiangOperatorSlotChip({
  roomKey,
  shift,
  name,
  roomCategory,
  locked,
  changed,
  ownedNames,
  assignedLocation,
  onSwapOperator,
  onToggleOperatorLock,
}: {
  roomKey: RoomLock["room_key"];
  shift: "A" | "B";
  name: string;
  roomCategory?: Category;
  locked: boolean;
  changed: boolean;
  ownedNames: string[];
  assignedLocation: Map<string, string>;
  onSwapOperator: (
    roomKey: string,
    shift: "A" | "B",
    oldName: string,
    newName: string
  ) => void;
  onToggleOperatorLock: (
    roomKey: RoomLock["room_key"],
    shift: "A" | "B",
    operatorName: string
  ) => void;
}) {
  const { isDragging, dragProps } = useDraggable({
    payload: {
      channel: "dijiang-operator",
      operatorName: name,
      fromRoomKey: roomKey,
      fromShift: shift,
    },
  });

  const { isOver, canAccept, dropProps } =
    useDropZone<DijiangOperatorDragPayload>({
      accept: (p): p is DijiangOperatorDragPayload =>
        p.channel === "dijiang-operator" && p.operatorName !== name,
      onDrop: (p) => onSwapOperator(roomKey, shift, name, p.operatorName),
    });

  return (
    <div
      data-testid={`dijiang-slot-${roomKey}-${shift}-${name}`}
      {...dropProps}
      className={`group relative flex h-[54px] items-center gap-1 rounded-md border pl-1.5 pr-10 sm:pr-2 transition-all ${
        isDragging ? "opacity-50" : ""
      } ${
        isOver
          ? "border-[var(--accent)] bg-[var(--accent-bg)] ring-2 ring-[var(--accent-bright)]"
          : canAccept
            ? "border-dashed border-[var(--accent)] bg-[var(--surface-subtle)]"
            : changed
              ? "border-[var(--accent)] bg-[var(--accent-bg)]"
              : locked
                ? "border-[var(--accent)]/70 bg-[var(--accent-bg)]/50"
                : "border-transparent bg-[var(--surface-subtle)]/80 hover:border-[var(--border)] hover:bg-[var(--surface-subtle)]"
      }`}
    >
      {isOver ? (
        <span className="pointer-events-none absolute -top-2 right-1.5 rounded-xs bg-[var(--accent-bright)] px-1 py-0 text-[10px] font-bold leading-4 text-[var(--accent-ink)]">
          互换
        </span>
      ) : (
        changed && (
          <span className="pointer-events-none absolute -top-2 right-1.5 rounded-xs bg-[var(--accent-bright)] px-1 py-0 text-[10px] font-bold leading-4 text-[var(--accent-ink)]">
            换入
          </span>
        )
      )}
      <span
        {...dragProps}
        title="按住拖动可与其他舱室或班次的干员互换排班"
        className="inline-flex h-8 w-4 shrink-0 cursor-grab items-center justify-center rounded text-[var(--ink-muted)] opacity-60 hover:text-[var(--ink)] hover:opacity-100 active:cursor-grabbing"
      >
        <GripVertical className="h-3.5 w-3.5" />
      </span>
      <OperatorPickerMenu
        currentName={name}
        roomKey={roomKey}
        roomCategory={roomCategory}
        ownedNames={ownedNames}
        assignedLocation={assignedLocation}
        onSelect={(newName) => onSwapOperator(roomKey, shift, name, newName)}
      />
      <button
        type="button"
        onClick={() => onToggleOperatorLock(roomKey, shift, name)}
        title={locked ? "取消锁定该干员" : "锁定该干员到此班次"}
        aria-pressed={locked}
        className={`absolute right-2 top-1/2 -translate-y-1/2 flex h-7 w-7 items-center justify-center rounded transition-all sm:bottom-1 sm:right-1 sm:top-auto sm:h-5 sm:w-5 sm:translate-y-0 ${
          locked
            ? "bg-[var(--surface)]/95 text-[var(--accent)] opacity-100 shadow-2xs"
            : "bg-[var(--surface)]/90 text-[var(--ink-muted)] opacity-80 shadow-2xs sm:opacity-0 sm:group-hover:opacity-100 sm:focus-visible:opacity-100 hover:text-[var(--ink)]"
        }`}
      >
        {locked ? (
          <Lock className="h-3.5 w-3.5 sm:h-3 sm:w-3" />
        ) : (
          <Unlock className="h-3.5 w-3.5 sm:h-3 sm:w-3" />
        )}
      </button>
    </div>
  );
}

export function ScheduleBoard({
  center,
  rooms,
  baseline,
  locks,
  ownedNames,
  onToggleOperatorLock,
  onToggleHourLock,
  onChangeHour,
  onSwapOperator,
  onInspectRoomCurve,
}: ScheduleBoardProps) {
  const getLock = (roomKey: string) => locks.find((l) => l.room_key === roomKey);

  const isOpLocked = (roomKey: string, shift: "A" | "B", name: string) => {
    const l = getLock(roomKey);
    if (!l) return false;
    return shift === "A" ? l.locked_a.includes(name) : l.locked_b.includes(name);
  };

  const isHourLocked = (roomKey: string) => {
    const l = getLock(roomKey);
    return l?.hour != null;
  };

  const baselineRoom = (roomKey: string): { hour: number; a: string[]; b: string[] } | null => {
    if (!baseline?.center) return null;
    if (roomKey === "center") {
      return { hour: baseline.center.hour, a: baseline.center.a, b: baseline.center.b };
    }
    const r = baseline.rooms.find((x) => x.room_key === roomKey);
    return r ? { hour: r.hour, a: r.a, b: r.b } : null;
  };

  const isOpChangedFromBaseline = (roomKey: string, shift: "A" | "B", name: string): boolean => {
    const br = baselineRoom(roomKey);
    if (!br) return false;
    const list = shift === "A" ? br.a : br.b;
    return !list.includes(name);
  };

  const isRoomChangedFromBaseline = (
    roomKey: string,
    hour: number,
    a: string[],
    b: string[]
  ): { changed: boolean; prevHour: number | null } => {
    const br = baselineRoom(roomKey);
    if (!br) return { changed: false, prevHour: null };
    const aDiff = a.some((n) => !br.a.includes(n)) || br.a.length !== a.length;
    const bDiff = b.some((n) => !br.b.includes(n)) || br.b.length !== b.length;
    const hDiff = br.hour !== hour;
    return { changed: aDiff || bDiff || hDiff, prevHour: hDiff ? br.hour : null };
  };

  const assignedLocation = useMemo(() => {
    const map = new Map<string, string>();
    center.a.forEach((n) => map.set(n, "中枢 A"));
    center.b.forEach((n) => map.set(n, "中枢 B"));
    rooms.forEach((r) => {
      r.a.forEach((n) => map.set(n, `${r.label} A`));
      r.b.forEach((n) => map.set(n, `${r.label} B`));
    });
    return map;
  }, [center, rooms]);

  const renderOperatorChip = (
    roomKey: RoomLock["room_key"],
    shift: "A" | "B",
    name: string,
    roomCategory?: Category
  ) => (
    <DijiangOperatorSlotChip
      key={`${roomKey}-${shift}-${name}`}
      roomKey={roomKey}
      shift={shift}
      name={name}
      roomCategory={roomCategory}
      locked={isOpLocked(roomKey, shift, name)}
      changed={isOpChangedFromBaseline(roomKey, shift, name)}
      ownedNames={ownedNames}
      assignedLocation={assignedLocation}
      onSwapOperator={onSwapOperator}
      onToggleOperatorLock={onToggleOperatorLock}
    />
  );

  const renderHourControl = (roomKey: RoomLock["room_key"], hour: number) => {
    const locked = isHourLocked(roomKey);
    return (
      <div className="flex items-center gap-1">
        <div className="inline-flex h-8 sm:h-7 items-center rounded border border-[var(--border)] bg-[var(--surface)]">
          <button
            type="button"
            disabled={hour <= 1}
            onClick={() => onChangeHour(roomKey, Math.max(1, hour - 1))}
            aria-label="提前一小时换班"
            className="flex h-full w-7 sm:w-6 items-center justify-center text-[var(--ink-muted)] hover:bg-[var(--surface-subtle)] hover:text-[var(--ink)] disabled:opacity-30"
          >
            <Minus className="h-3 w-3" />
          </button>
          <span className="px-2 text-xs font-semibold tabular-nums text-[var(--ink)]">
            {hour}h / {24 - hour}h
          </span>
          <button
            type="button"
            disabled={hour >= 23}
            onClick={() => onChangeHour(roomKey, Math.min(23, hour + 1))}
            aria-label="延后一小时换班"
            className="flex h-full w-7 sm:w-6 items-center justify-center text-[var(--ink-muted)] hover:bg-[var(--surface-subtle)] hover:text-[var(--ink)] disabled:opacity-30"
          >
            <Plus className="h-3 w-3" />
          </button>
        </div>
        <button
          type="button"
          onClick={() => onToggleHourLock(roomKey, hour)}
          title={locked ? "解除换班时刻锁定" : "锁定当前换班时刻"}
          aria-pressed={locked}
          className={`flex h-8 w-8 sm:h-7 sm:w-7 items-center justify-center rounded border transition-colors ${
            locked
              ? "border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--accent)]"
              : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-muted)] hover:text-[var(--ink)]"
          }`}
        >
          {locked ? <Lock className="h-3 w-3" /> : <Unlock className="h-3 w-3" />}
        </button>
      </div>
    );
  };

  const centerDiff = isRoomChangedFromBaseline("center", center.hour, center.a, center.b);

  return (
    <div className="space-y-4">
      {/* Control Center */}
      <section
        data-tour="board"
        className={`rounded-md border bg-[var(--surface)] transition-colors ${
          baseline && centerDiff.changed
            ? "border-[var(--accent)]"
            : "border-[var(--border)]"
        }`}
      >
        <header className="flex flex-wrap items-center justify-between gap-2 rounded-t-[5px] bg-[var(--surface-raised)] px-3.5 py-2.5 sm:px-5 sm:py-3 border-b border-[var(--border-subtle)]">
          <div className="flex flex-wrap items-center gap-2.5">
            <span
              aria-hidden
              className="h-3.5 w-1 rounded-xs"
              style={{ backgroundColor: roomAccentColor("center") }}
            />
            <h3 className="text-[15px] font-semibold text-[var(--ink)]">总控中枢</h3>
            <span className="text-xs tabular-nums text-[var(--ink-muted)]">
              恢复 A +{Math.round(center.recovery_a * 100)}% / B +{Math.round(center.recovery_b * 100)}%
            </span>
            {baseline &&
              (centerDiff.changed ? (
                <span className="rounded-xs bg-[var(--accent-bright)] px-1.5 py-0.5 text-[11px] font-semibold text-[var(--accent-ink)]">
                  需调整{centerDiff.prevHour !== null ? `（原 ${centerDiff.prevHour}h）` : ""}
                </span>
              ) : (
                <span className="text-xs text-[var(--ink-muted)]">未改动</span>
              ))}
          </div>
          <div className="flex items-center gap-2">
            {renderHourControl("center", center.hour)}
            <button
              type="button"
              onClick={() => onInspectRoomCurve("center")}
              className="inline-flex h-8 sm:h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface)] px-2.5 text-xs text-[var(--ink-muted)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
            >
              <Activity className="h-3 w-3" />
              曲线
            </button>
          </div>
        </header>

        <div className="grid grid-cols-1 divide-y divide-[var(--border-subtle)] md:grid-cols-2 md:divide-x md:divide-y-0">
          <div className="px-3.5 py-3 sm:px-5 sm:py-4">
            <div className="mb-3 flex items-center justify-between text-xs">
              <span className="inline-flex items-center gap-2 font-semibold text-[var(--ink)]">
                <span className="h-2 w-2 rounded-full bg-[var(--shift-a)]" />
                <span>A 班</span>
                <span className="font-normal tabular-nums text-[var(--ink-muted)]">
                  0:00 – {center.hour}:00
                </span>
              </span>
              <span className="tabular-nums text-[var(--ink-muted)]">
                全员回心情 +{(center.recovery_a * 100).toFixed(0)}%
              </span>
            </div>
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-3 items-stretch">
              {center.a.map((name) => renderOperatorChip("center", "A", name))}
            </div>
          </div>

          <div className="px-3.5 py-3 sm:px-5 sm:py-4">
            <div className="mb-3 flex items-center justify-between text-xs">
              <span className="inline-flex items-center gap-2 font-semibold text-[var(--ink)]">
                <span className="h-2 w-2 rounded-full bg-[var(--shift-b)]" />
                <span>B 班</span>
                <span className="font-normal tabular-nums text-[var(--ink-muted)]">
                  {center.hour}:00 – 24:00
                </span>
              </span>
              <span className="tabular-nums text-[var(--ink-muted)]">
                全员回心情 +{(center.recovery_b * 100).toFixed(0)}%
              </span>
            </div>
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-3 items-stretch">
              {center.b.map((name) => renderOperatorChip("center", "B", name))}
            </div>
          </div>
        </div>
      </section>

      {/* Production Rooms */}
      {rooms.map((room) => {
        const allStable = room.stable_a && room.stable_b;
        const roomDiff = isRoomChangedFromBaseline(room.room_key, room.hour, room.a, room.b);
        const categoryTag =
          room.category === "clue"
            ? "线索"
            : room.category === "op_exp"
              ? "干员经验"
              : room.category === "wp_exp"
                ? "武器经验"
                : "培养";

        return (
          <section
            key={room.room_key}
            className={`rounded-md border bg-[var(--surface)] transition-colors ${
              baseline && roomDiff.changed
                ? "border-[var(--accent)]"
                : "border-[var(--border)]"
            }`}
          >
            <header className="flex flex-wrap items-center justify-between gap-2 rounded-t-[5px] bg-[var(--surface-raised)] px-3.5 py-2.5 sm:px-5 sm:py-3 border-b border-[var(--border-subtle)]">
              <div className="flex flex-wrap items-center gap-2.5">
                <span
                  aria-hidden
                  className="h-3.5 w-1 rounded-xs"
                  style={{ backgroundColor: roomAccentColor(room.category) }}
                />
                <h3 className="text-[15px] font-semibold text-[var(--ink)]">{room.label}</h3>
                <span className="rounded bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[11px] font-medium text-[var(--ink-muted)]">
                  Lv.{room.level} {categoryTag}
                </span>
                <span className="text-xs text-[var(--ink-muted)] tabular-nums">
                  等效{" "}
                  <strong className="font-display-num text-base font-semibold text-[var(--ink)]">
                    {room.daily_eq_hours.toFixed(2)}
                  </strong>{" "}
                  h/日
                </span>
                {allStable ? (
                  <span className="inline-flex items-center gap-1 rounded bg-[var(--ok-bg)] px-1.5 py-0.5 text-[11px] font-medium text-[var(--ok)]">
                    <CheckCircle2 className="h-3 w-3" />
                    稳态
                  </span>
                ) : (
                  <span className="inline-flex items-center gap-1 rounded bg-[var(--warn-bg)] px-1.5 py-0.5 text-[11px] font-medium text-[var(--warn)]">
                    <AlertTriangle className="h-3 w-3" />
                    {room.converged ? `${room.cycle_len || room.sim_days}日循环` : "衰减态"}
                  </span>
                )}
                {baseline &&
                  (roomDiff.changed ? (
                    <span className="rounded-xs bg-[var(--accent-bright)] px-1.5 py-0.5 text-[11px] font-semibold text-[var(--accent-ink)]">
                      需调整{roomDiff.prevHour !== null ? `（原 ${roomDiff.prevHour}h）` : ""}
                    </span>
                  ) : (
                    <span className="text-xs text-[var(--ink-muted)]">未改动</span>
                  ))}
              </div>
              <div className="flex items-center gap-2">
                {renderHourControl(room.room_key, room.hour)}
                <button
                  type="button"
                  onClick={() => onInspectRoomCurve(room.room_key)}
                  className="inline-flex h-8 sm:h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface)] px-2.5 text-xs text-[var(--ink-muted)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                >
                  <Activity className="h-3 w-3" />
                  曲线
                </button>
              </div>
            </header>

            {room.assist && (
              <div className="flex flex-wrap items-center gap-2 border-b border-[var(--border-subtle)] bg-[var(--accent-bg)]/60 px-5 py-2 text-xs text-[var(--ink)]">
                <Sparkles className="h-3.5 w-3.5 text-[var(--cat-clue)] shrink-0" />
                <span className="font-medium">
                  好友助力（{room.assist.points} 点，{room.assist.shift} 班，
                  {room.assist.cycle.length} 日轮转）：
                </span>
                <div className="flex flex-wrap items-center gap-1.5">
                  {room.assist.cycle.map((day, idx) => (
                    <span
                      key={idx}
                      className="inline-flex items-center gap-1.5 rounded bg-[var(--surface)] px-2 py-0.5 border border-[var(--border)]"
                    >
                      <span className="text-[11px] font-semibold text-[var(--ink-muted)]">
                        D{idx + 1}
                      </span>
                      {day.map((opName) => (
                        <span key={opName} className="inline-flex items-center gap-1">
                          <OperatorAvatar name={opName} size="xs" />
                          <span>{opName}</span>
                        </span>
                      ))}
                    </span>
                  ))}
                </div>
              </div>
            )}

            <div className="grid grid-cols-1 divide-y divide-[var(--border-subtle)] md:grid-cols-2 md:divide-x md:divide-y-0">
              <div className="px-3.5 py-3 sm:px-5 sm:py-4">
                <div className="mb-3 flex items-center justify-between text-xs">
                  <span className="inline-flex items-center gap-2 font-semibold text-[var(--ink)]">
                    <span className="h-2 w-2 rounded-full bg-[var(--shift-a)]" />
                    <span>A 班</span>
                    <span className="font-normal tabular-nums text-[var(--ink-muted)]">
                      0:00 – {room.hour}:00
                    </span>
                  </span>
                  <span className="tabular-nums text-[var(--ink-muted)]">
                    +{Math.round(room.bonus_a * 100)}%
                    <span className="ml-2">耗 {(room.drain_a * 100).toFixed(2)}%/h</span>
                  </span>
                </div>
                <div className="grid grid-cols-1 gap-2 sm:grid-cols-3 items-stretch">
                  {room.a.map((name) =>
                    renderOperatorChip(room.room_key, "A", name, room.category)
                  )}
                </div>
              </div>

              <div className="px-3.5 py-3 sm:px-5 sm:py-4">
                <div className="mb-3 flex items-center justify-between text-xs">
                  <span className="inline-flex items-center gap-2 font-semibold text-[var(--ink)]">
                    <span className="h-2 w-2 rounded-full bg-[var(--shift-b)]" />
                    <span>B 班</span>
                    <span className="font-normal tabular-nums text-[var(--ink-muted)]">
                      {room.hour}:00 – 24:00
                    </span>
                  </span>
                  <span className="tabular-nums text-[var(--ink-muted)]">
                    +{Math.round(room.bonus_b * 100)}%
                    <span className="ml-2">耗 {(room.drain_b * 100).toFixed(2)}%/h</span>
                  </span>
                </div>
                <div className="grid grid-cols-1 gap-2 sm:grid-cols-3 items-stretch">
                  {room.b.map((name) =>
                    renderOperatorChip(room.room_key, "B", name, room.category)
                  )}
                </div>
              </div>
            </div>
          </section>
        );
      })}
    </div>
  );
}
