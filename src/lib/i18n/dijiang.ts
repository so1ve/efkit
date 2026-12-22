import type {
  Category,
  DijiangError,
  DijiangGoalKey,
  DijiangNote,
  GrowGradeKey,
  MfgKind,
  MoodState,
  RoomKey,
} from "#lib/domains/dijiang/api.gen";
import { isOperatorId, OPERATOR_META } from "#lib/domains/operators/operators.gen";

export const DIJIANG_ROOM_LABELS: Record<RoomKey, string> = {
  control_center: "总控中枢",
  reception: "会客室",
  manufacture1: "制造舱 Ⅰ",
  manufacture2: "制造舱 Ⅱ",
  growth_chamber: "培养舱",
};

export const DIJIANG_GOAL_LABELS: Record<DijiangGoalKey, string> = {
  clue: "线索",
  op_exp: "干员经验",
  wp_exp: "武器经验",
  crystal: "晶植",
  fungus: "菌类",
  mineral: "矿物",
};

export const DIJIANG_CATEGORY_LABELS: Record<Category, string> = {
  clue: "线索",
  op_exp: "干员经验",
  wp_exp: "武器经验",
  grow: "培养",
};

export const DIJIANG_GROW_GRADE_LABELS: Record<GrowGradeKey, string> = {
  purple1: "紫1",
  purple2: "紫2",
  gold: "金色",
};

export const DIJIANG_MOOD_STATE_LABELS: Record<MoodState, string> = {
  working: "工作中",
  burnout: "心情耗尽",
  resting: "休息恢复",
  assist: "好友助力",
};

export const DIJIANG_CLUE_LABELS: readonly string[] = [
  "线索 1 联盟工团",
  "线索 2 环塔商会",
  "线索 3 宏山科学院",
  "线索 4 铁誓军",
  "线索 5 寂语修会",
  "线索 6 众生长地",
  "线索 7 塞什卡",
];

function formatOperatorName(operatorId: string | undefined): string {
  if (!operatorId) return "未知干员";
  return isOperatorId(operatorId) ? OPERATOR_META[operatorId].name : operatorId;
}

export function formatDijiangRoom(key: RoomKey): string {
  return DIJIANG_ROOM_LABELS[key];
}

export function formatDijiangGoal(key: DijiangGoalKey): string {
  return DIJIANG_GOAL_LABELS[key];
}

export function formatDijiangCategory(category: Category): string {
  return DIJIANG_CATEGORY_LABELS[category];
}

export function formatGrowOutputName(
  kind: DijiangGoalKey,
  grade: GrowGradeKey,
): string {
  return `${DIJIANG_GROW_GRADE_LABELS[grade]}${DIJIANG_GOAL_LABELS[kind]}`;
}

export function formatMoodState(state: MoodState): string {
  return DIJIANG_MOOD_STATE_LABELS[state];
}

export function formatMfgPairSummary(mfg: readonly [MfgKind, MfgKind]): string {
  if (mfg[0] === mfg[1]) {
    return `双${DIJIANG_GOAL_LABELS[mfg[0]]}`;
  }
  return `${DIJIANG_GOAL_LABELS.op_exp} + ${DIJIANG_GOAL_LABELS.wp_exp}`;
}

export function formatDijiangError(err: DijiangError): string {
  switch (err.code) {
    case "invalid_input":
      return err.detail ? `排班请求参数无效：${err.detail}` : "排班请求参数无效";
    case "empty_roster":
      return "干员名单为空，请先选择干员或一键全精四";
    case "too_many_operators":
      return err.limit != null
        ? `干员数量超过求解器上限 ${err.limit}`
        : "干员数量超过求解器上限";
    case "invalid_control_center_level":
      return "总控中枢等级需在 1-5 之间";
    case "invalid_facility_config":
      if (err.room === "growth_chamber") {
        return err.value != null && err.limit != null
          ? `培养位总数（${err.value}）超过培养舱等级上限（${err.limit}）`
          : "培养位总数超过培养舱等级上限";
      }
      return err.room ? `${formatDijiangRoom(err.room)}配置无效` : "舱室配置无效";
    case "invalid_lock_hour": {
      const room = err.room ? formatDijiangRoom(err.room) : "舱室";
      const val = err.value != null ? ` ${err.value}` : "";
      return `${room}锁定换班时刻${val}无效（需在 1-23 之间）`;
    }
    case "duplicate_locked_operator":
      return `干员「${formatOperatorName(err.operator_id)}」在锁定配置中重复出现`;
    case "lock_exceeds_slots": {
      const room = err.room ? formatDijiangRoom(err.room) : "舱室";
      const lim = err.limit != null ? ` ${err.limit}` : "";
      return `${room}锁定人数超过工位上限${lim}`;
    }
    case "no_feasible_center_schedule":
      return "找不到满足锁定约束的总控中枢排班方案";
    case "no_feasible_schedule":
      return "未能找到可行排班方案，请检查干员数量或锁定约束";
    case "missing_center_assignment":
      return "缺少总控中枢排班配置";
    case "invalid_center_hour": {
      const val = err.value != null ? ` ${err.value}` : "";
      return `总控中枢换班时刻${val}无效（需在 1-23 之间）`;
    }
    case "unknown_roster_operator":
      return `干员「${formatOperatorName(err.operator_id)}」不在当前名册中`;
    default: {
      const _exhaustive: never = err.code;
      return String(_exhaustive);
    }
  }
}

export function formatDijiangNote(note: DijiangNote): string {
  switch (note.code) {
    case "verified_clean":
      return "全舱无重复上岗，逐日心情模拟已精确收敛";
    case "duplicate_operator_in_center":
      return `总控中枢存在重复排班干员：${formatOperatorName(note.operator_id)}`;
    case "duplicate_operator_across_shifts":
      return `干员「${formatOperatorName(note.operator_id)}」在多个班次重复上岗`;
    case "room_exceeds_slots": {
      const room = note.room ? formatDijiangRoom(note.room) : "舱室";
      const lim = note.limit != null ? ` ${note.limit}` : "";
      return `${room}排班人数超过工位上限${lim}`;
    }
    case "room_not_converged": {
      const room = note.room ? formatDijiangRoom(note.room) : "舱室";
      return `${room}长期模拟未完全收敛`;
    }
    default: {
      const _exhaustive: never = note.code;
      return String(_exhaustive);
    }
  }
}
