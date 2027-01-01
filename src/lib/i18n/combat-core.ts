import {
  OPERATOR_META,
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import type {
  AttrKey,
  CombatError,
  CombatErrorCode,
  CueConditionKind,
  DerivedMovePolicyMode,
  DerivedPolicyMeta,
  DummyTriggerKind,
  Elem,
  GearScope,
  HoldKind,
  InstructionActionKind,
  MasteryTier,
  ResistanceGrade,
  ScenarioMode,
  SearchStageKind,
  SectionKind,
  SkillSlotKey,
  StanceId,
  TargetStateReq,
  TierKey,
} from "#lib/domains/combat/api.gen";
import type {
  ProgressionSource,
  RosterStage,
  WeaponPoolMode,
} from "#lib/domains/combat/types";

export function formatUnknownKeyFallback(key: string): string {
  const trimmed = key.trim();
  if (!trimmed) return "";
  return trimmed.replace(/_/g, " ");
}

export function opName(id: OperatorId): string {
  return OPERATOR_META[id].name;
}

export function resolveOperatorName(rawId?: string | null): string {
  if (!rawId) return "";
  const id = resolveOperatorId(rawId);
  return id ? OPERATOR_META[id].name : rawId;
}

export const ELEM_LABELS: Record<Elem, string> = {
  Physical: "物理",
  Fire: "灼热",
  Pulse: "电磁",
  Cryst: "寒冷",
  Natural: "自然",
};

export const ATTR_KEY_LABELS: Record<AttrKey, string> = {
  str: "力量",
  agi: "敏捷",
  wisd: "智识",
  will: "意志",
};

export const PROFESSION_LABELS: Record<number, string> = {
  0: "近卫",
  2: "重装",
  4: "辅助",
  5: "术师",
  7: "先锋",
  8: "突击",
};

export const PROGRESSION_SOURCE_LABELS: Record<ProgressionSource, string> = {
  roster: "我的名册",
  benchmark_01: "0+1 基准",
  benchmark_56: "5+6 满配",
  protocol_lv85: "破碎协议 85级",
  custom: "自定义",
};

export const ROSTER_STAGE_LABELS: Record<RosterStage, string> = {
  actual: "当前实际",
  planned: "养成目标",
  maxed: "满练预览",
};

export const ROSTER_STAGE_SHORT_LABELS: Record<RosterStage, string> = {
  actual: "实际",
  planned: "目标",
  maxed: "满练",
};

export const GEAR_SCOPE_LABELS: Record<GearScope, string> = {
  keep_weapons: "仅配金装",
  weapons_and_equips: "自动选武器+金装",
  locked_only: "全部手动",
};

export const WEAPON_POOL_LABELS: Record<WeaponPoolMode, string> = {
  owned: "仅我的武器库",
  all: "全图鉴武器",
};

export const SKILL_SLOT_LABELS: Record<SkillSlotKey, string> = {
  attack: "普攻",
  battle: "战技",
  combo: "连携",
  ultimate: "终结",
};

export const SKILL_SLOT_FULL_LABELS: Record<SkillSlotKey, string> = {
  attack: "普通攻击",
  battle: "战技",
  combo: "连携技",
  ultimate: "终结技",
};

export const SKILL_SLOT_INDEX: Record<SkillSlotKey, 0 | 1 | 2 | 3> = {
  attack: 0,
  battle: 1,
  combo: 2,
  ultimate: 3,
};

export const ACTION_KIND_SHORT_LABELS: Record<InstructionActionKind, string> = {
  battle: "战技",
  combo: "连携",
  ultimate: "终结",
  plunge: "下落",
  pickup: "拾取",
  switch_controller: "切主控",
  hold: "暂缓按技",
};

export const ACTION_KIND_FULL_LABELS: Record<InstructionActionKind, string> = {
  battle: "战技",
  combo: "连携技",
  ultimate: "终结技",
  plunge: "下落攻击",
  pickup: "场地拾取",
  switch_controller: "切换主控",
  hold: "暂缓按技",
};

export const HOLD_KIND_LABELS: Record<HoldKind, string> = {
  max_stacks: "等满层附着/破防",
  pool_settle: "等笔意真伤结算",
  custom_duration: "自定义等待（持续平A）",
};

export const HOLD_KIND_SHORT_LABELS: Record<HoldKind, string> = {
  max_stacks: "等满层",
  pool_settle: "等真伤",
  custom_duration: "暂缓按技",
};

export const TIER_LABELS: Record<TierKey, string> = {
  easy: "省心循环",
  standard: "进阶标准",
  limit: "极限上限",
};

export const PROGRAM_SECTION_LABELS: Record<SectionKind, string> = {
  opener: "起手",
  charge_loop: "充能",
  charge_tail: "充能",
  burst_payoff: "爆发",
};

export const SECTION_KIND_LABELS: Record<SectionKind, string> = {
  opener: "起手铺垫",
  charge_loop: "充能循环",
  charge_tail: "末轮微调",
  burst_payoff: "爆发收尾",
};

export const CUE_CONDITION_LABELS: Record<CueConditionKind, string> = {
  on_ready: "就绪即按",
  after_final_strike: "打完重击后按",
  at_inflict_stacks: "等附着叠满后按",
  at_break_stacks: "等破防叠满后按",
  inside_field: "等水阵/领域生效",
  immediate: "不等待直接按",
};

export const RESISTANCE_GRADES: readonly {
  grade: string;
  label: string;
  value: number;
  multiplierLabel: string;
}[] = [
  { grade: "弱点", label: "弱点 (-20)", value: -20, multiplierLabel: "120%" },
  { grade: "D", label: "D级 (0)", value: 0, multiplierLabel: "100%" },
  { grade: "C", label: "C级 (20)", value: 20, multiplierLabel: "80%" },
  { grade: "B", label: "B级 (35)", value: 35, multiplierLabel: "65%" },
  { grade: "A", label: "A级 (50)", value: 50, multiplierLabel: "50%" },
  { grade: "S", label: "S级 (70)", value: 70, multiplierLabel: "30%" },
];

export function resistanceToGrade(res: number): string {
  if (res < 0) return "弱点";
  if (res <= 5) return "D";
  if (res <= 25) return "C";
  if (res <= 42) return "B";
  if (res <= 58) return "A";
  return "S";
}

/**
 * Formats internal 0..300 SP points into Endfield HUD SP bars (`1 格 = 100 技力`, max `3 格`).
 */
export function formatSpBars(spPoints: number, withUnit = true): string {
  const bars = Math.max(0, spPoints) / 100;
  let numStr: string;
  if (Math.abs(bars - Math.round(bars)) < 0.04) {
    numStr = String(Math.round(bars));
  } else if (Math.abs(bars * 4 - Math.round(bars * 4)) < 0.04 && bars < 1) {
    numStr = bars.toFixed(2).replace(/0$/, "");
  } else {
    numStr = bars.toFixed(1).replace(/\.0$/, "");
  }
  return withUnit ? `${numStr}格` : numStr;
}

export const COMBAT_TRACK_LABELS = {
  timedOutput: "限时输出",
  phases: "阶段",
  chargePhase: PROGRAM_SECTION_LABELS.charge_loop,
  rotation: "操作顺序",
  waitType: "等待类型",
  waitSeconds: "等待秒数",
  customWait: "自定义等待",
  insertWait: "插入自定义等待（持续平A）",
  miniChargeLoop: "充能小循环",
  chargeRound: (roundNo: number) => `充能第 ${roundNo} 轮`,
  expandRounds: (count: number) => `展开 ${count} 轮`,
  collapseTemplate: (count: number) => `折叠模板 ×${count}`,
  perRoundTiming: (roundSec: string, totalSec: string) =>
    `单轮 ~${roundSec}s（共 ${totalSec}s）`,
  perRoundSteps: (steps: number, totalSteps?: number) =>
    totalSteps != null && totalSteps > steps
      ? `每轮${steps}步 / 共${totalSteps}步`
      : `每轮${steps}步`,
  collapsedPressRange: (firstPress: number, lastPress: number) =>
    `#${firstPress}-#${lastPress}`,
  causalComboLead: "顺手E",
  causalDerivedLead: "接派生",
  causalPlungeLead: "接下落",
  causalTitle: "主动动作触发的连携或派生动作",
  simultaneousComboTitle: "同一次触发的连携",
  playbookAriaLabel: "实战打法要点",
};

export const SCENARIO_LABELS: Record<ScenarioMode, string> = {
  sustained: "常态循环",
  hot_burst: "满能爆发",
  timed: "限时挑战",
};

export const BUILD_REGION_BADGE_LABELS: Record<string, string> = {
  arcane_wisd: "阵诀 智",
  arcane_will: "阵诀 意",
};

export function formatBuildRegionBadge(key: string | null | undefined): string | null {
  if (!key) return null;
  return BUILD_REGION_BADGE_LABELS[key] ?? formatUnknownKeyFallback(key);
}

export const SEARCH_STAGE_LABELS: Record<SearchStageKind, string> = {
  initializing: "编译规则与名册索引",
  f0_screening: "因果闭包与经济快筛",
  f1_racing: "实机物理初筛赛马",
  f2_refining: "高保真联合排轴精化",
  multi_team_packing: "多队共享库存全局求解",
  completed: "求解完成",
  cancelled: "已取消",
};

export const CAUSAL_FACT_LABELS: Record<string, string> = {
  enter_combat: "进战触发",
  final_strike_impact: "重击",
  ally_combo_executed: "连携",
  arts_infliction_applied: "法术附着",
  arts_infliction_consumed: "消耗附着",
  arts_anomaly_applied: "法术异常",
  arts_anomaly_consumed: "消耗异常",
  spell_burst_triggered: "法术爆发",
  phys_anomaly_applied: "物理异常",
  break_stacks_applied: "破防",
  break_stacks_consumed: "消耗破防",
  shattered: "碎冰",
  target_staggered: "失衡",
  stagger_node_reached: "失衡节点",
  target_control_applied: "控制",
  target_launched: "击飞",
  enemy_charging: "敌方蓄力",
  controller_attacked: "主控受击",
  sheltered_damage_taken: "庇护承伤",
  slot_hp_lost: "生命损耗",
  healed: "治疗",
  plunge_impact: "下落攻击",
};

export const STANCE_LABELS: Record<StanceId, string> = {
  default: "默认姿态",
  wisd_dominant: "阵诀 智",
  will_dominant: "阵诀 意",
};

export const RESISTANCE_GRADE_LABELS: Record<ResistanceGrade, string> = {
  weakness: "弱点",
  d: "D级",
  c: "C级",
  b: "B级",
  a: "A级",
  s: "S级",
};

export const MASTERY_TIER_SHORT_LABELS: Record<MasteryTier, string> = {
  primary: "首专",
  secondary: "次专",
  optional: "选专",
  defer: "可缓",
};

const COMBAT_ERROR_LABELS: Record<CombatErrorCode, string> = {
  invalid_input: "排轴输入参数无效",
  empty_squad: "请至少编入 1 名有效干员",
  unknown_operator: "未找到指定干员数据",
  empty_focus_slot: "当前聚焦槽位为空",
  no_feasible_solution: "当前约束下未找到可行排轴方案",
};

export function formatCombatError(
  err: CombatError | null | undefined,
  fallback = "战斗排轴计算失败",
): string {
  if (!err) return fallback;
  if (err.code === "unknown_operator" && err.operatorId) {
    return `未找到干员 ${resolveOperatorName(err.operatorId)}`;
  }
  const base = COMBAT_ERROR_LABELS[err.code] ?? fallback;
  return err.detail ? `${base}: ${err.detail}` : base;
}

export const COMBO_TRIGGER_LABELS: Record<string, string> = {
  final_strike: "主控干员造成重击后",
  final_strike_clean_target: "主控重击命中无破防且无法术附着的目标后",
  final_strike_frozen_target: "主控重击命中冻结状态目标后",
  final_strike_pulse_inflict: "主控重击或处决命中电磁附着目标后",
  final_strike_pulse_inflict_or_conduct: "主控重击命中电磁附着或导电目标后",
  final_strike_phys_vuln_or_fracture: "主控重击命中物理脆弱或碎甲目标后",
  final_strike_deplete_crystal: "支援晶体的生命回复次数耗尽后",
  final_strike_thunder_body: "主控重击命中目标并触发雷躯时",
  ally_combo_hit: "队内其他干员的连携技造成伤害时",
  target_staggered: "敌人失衡或触发失衡节点时",
  target_armor_break: "敌人进入破防状态时",
  target_max_armor_break: "敌人达到4层破防时",
  target_three_armor_break: "敌人达到3层及以上破防时",
  armor_break_consumed: "敌人被猛击或碎甲消耗破防层数后",
  target_break_and_arts_inflict: "敌人同时处于破防和法术附着状态时",
  target_frozen: "敌人进入冻结状态时",
  target_burning_or_corrupt: "敌人进入燃烧或腐蚀状态时",
  target_controlled_in_zone: "黏附守备单元的敌人进入击飞、倒地、冻结或定身时",
  target_cryst_or_natural_two_stacks: "敌人达到2层及以上寒冷或自然附着时",
  target_cryst_three_stacks: "敌人达到3层及以上寒冷附着时",
  arts_inflict_applied: "敌人被施加法术附着时",
  natural_or_two_arts_inflict: "敌人被施加自然附着或达到2层法术附着时",
  arts_inflict_or_break_on_focus: "聚焦目标进入物理异常或法术附着状态时",
  arts_inflict_on_focus: "聚焦目标被施加法术附着时",
  phys_anomaly_on_focus: "聚焦目标进入物理异常状态时",
  arts_anomaly_applied: "敌人被施加法术异常时",
  arts_inflict_or_anomaly_or_crystal_consumed: "附近目标的法术异常或源石结晶被消耗时",
  conduct_applied_or_consumed: "敌人进入导电或导电被消耗后",
  fire_inflict_consumed: "敌人的灼热附着被消耗或吸收后",
  cryst_or_fire_inflict_consumed: "敌人的寒冷或灼热附着被消耗或吸收后",
  cryst_inflict_or_spell_burst: "敌人被施加寒冷附着或受到法术爆发伤害时",
  natural_inflict_or_spell_burst_with_weapon: "持有武器且敌人被施加自然附着或受到法术爆发伤害时",
  arts_anomaly_or_consume_while_singing: "演唱姿态期间，敌人被施加或消耗法术异常时",
  revelation_eight_stacks: "自身启示叠满8层时",
  reactive_enemy_charge: "敌人开始蓄力，或主控受击后生命值低于40%时",
  reactive_ally_hit: "主控干员受到攻击后",
  reactive_enemy_attack: "主控干员受到敌人攻击后",
  reactive_ally_low_hp: "主控干员受击后生命值低于60%时",
};

export const COMBO_TRIGGER_SHORT_LABELS: Record<string, string> = {
  final_strike: "等重击",
  final_strike_clean_target: "等重击无附着未破防目标",
  final_strike_frozen_target: "等重击冻结目标",
  final_strike_pulse_inflict: "等重击电磁附着目标",
  final_strike_pulse_inflict_or_conduct: "等重击电磁或导电目标",
  final_strike_phys_vuln_or_fracture: "等重击物理脆弱或碎甲目标",
  final_strike_deplete_crystal: "等支援晶体耗尽",
  final_strike_thunder_body: "等重击触发雷躯",
  ally_combo_hit: "等队友连携命中",
  target_staggered: "等失衡",
  target_armor_break: "等破防",
  target_max_armor_break: "等4层破防",
  target_three_armor_break: "等3层破防",
  armor_break_consumed: "等消耗破防",
  target_break_and_arts_inflict: "等破防和附着",
  target_frozen: "等冻结",
  target_burning_or_corrupt: "等燃烧或腐蚀",
  target_controlled_in_zone: "等区域内敌人受控",
  target_cryst_or_natural_two_stacks: "等2层寒/自然",
  target_cryst_three_stacks: "等3层寒冷",
  arts_inflict_applied: "等挂附着",
  natural_or_two_arts_inflict: "等自然或2层附着",
  arts_inflict_or_break_on_focus: "等聚焦目标附着或物理异常",
  arts_inflict_on_focus: "等聚焦目标附着",
  phys_anomaly_on_focus: "等聚焦目标物理异常",
  arts_anomaly_applied: "等法术异常",
  arts_inflict_or_anomaly_or_crystal_consumed: "等消耗异常或结晶",
  conduct_applied_or_consumed: "等导电",
  fire_inflict_consumed: "等吞灼热",
  cryst_or_fire_inflict_consumed: "等吞寒/火",
  cryst_inflict_or_spell_burst: "等寒冷或法术爆发",
  natural_inflict_or_spell_burst_with_weapon: "持武等自然或法术爆发",
  arts_anomaly_or_consume_while_singing: "演唱时等施加或消耗异常",
  revelation_eight_stacks: "等8层启示",
  reactive_enemy_charge: "等敌方蓄力或主控受击降至40%以下",
  reactive_ally_hit: "等主控受击",
  reactive_enemy_attack: "等主控受击",
  reactive_ally_low_hp: "等主控受击降至60%以下",
};

export function formatComboTriggerLabel(triggerKey: string): string {
  return COMBO_TRIGGER_LABELS[triggerKey] ?? formatUnknownKeyFallback(triggerKey);
}

export function formatComboTriggerShortLabel(triggerKey: string): string {
  return COMBO_TRIGGER_SHORT_LABELS[triggerKey] ?? formatUnknownKeyFallback(triggerKey);
}

export const DUMMY_TRIGGER_LABELS: Record<DummyTriggerKind, string> = {
  enemy_charge: "敌人开始蓄力或主控低血受击",
  ally_hit: "主控干员受到攻击",
  enemy_attack: "敌人发动攻击命中主控",
  ally_low_hp: "主控干员受击后生命值低于60%",
};

export const TARGET_STATE_LABELS: Record<TargetStateReq, string> = {
  arts_inflict: "法术附着",
  armor_break: "破防",
  cryst_inflict: "寒冷附着",
  cryst_or_natural_inflict: "寒冷或自然附着",
  max_stacks: "满4层附着或破防",
  staggered: "失衡状态",
  frozen: "冻结状态",
  burning_or_corrupt: "燃烧或腐蚀状态",
  break_and_arts_inflict: "同时处于破防与法术附着",
  controlled: "击飞、倒地、冻结或定身控制状态",
};

export const DERIVED_POLICY_MODE_LABELS: Record<DerivedMovePolicyMode, string> = {
  auto: "自动权衡",
  prefer: "偏好编入",
  once_per_round: "每轮限1次",
  forbid: "不使用",
};

interface DerivedPolicyTemplate {
  titleSuffix: string;
  detail: string;
}

const DERIVED_POLICY_TEMPLATES: Record<string, DerivedPolicyTemplate> = {
  arcane_prison_detonate: {
    titleSuffix: "阵诀 智战技提前引爆囹圄",
    detail: "应龙四式 4s 囹圄存续期内施放摧玉网格提前引爆并返还 0.3 格技力。",
  },
  ardelia_pickup: {
    titleSuffix: "走位触碰多利影子回技",
    detail: "由驻场主控走位触碰场上的多利影子触发追击伤害并恢复队伍技力。",
  },
  camille_hunt: {
    titleSuffix: "大招后衔接0技力追猎",
    detail: "施放猩红坠雨后在 15s 窗口内施放免费派生追猎，恢复 0.4 格技力并叠血涌层数。",
  },
  fluorite_early_bomb: {
    titleSuffix: "大招提前引爆黏附炸弹",
    detail: "小惊喜倒计时结束前施放巅峰闹剧提前引爆，获得 +30% 爆炸伤害并立即施加自然附着。",
  },
  kay_pickup: {
    titleSuffix: "走位拾取武器与蜜饼点心",
    detail: "主控顺路拾取场地上投出的武器与失衡/大招点心，叠热切天性全队法伤并恢复技力。",
  },
  liino_toggle: {
    titleSuffix: "姿态中止与重开补能",
    detail: "穿插 0 技力姿态中止与 0.25 格闪耀焦点，低成本触发全队技力转充能、曜夜的首演或应龙叠层。",
  },
  mifu_battle_chain: {
    titleSuffix: "清波三艺完整衔接追形与开天",
    detail: "施放断云返还 0.5 格技力后自动衔接追形（猛击）与开天（3层破防终结）。",
  },
  mifu_combo_chain: {
    titleSuffix: "拳出无悔后直连追形与开天",
    detail: "连携技拳出无悔挂物理脆弱并直入二段窗口后，衔接追形猛击与开天终结。",
  },
  mifu_ult_chain: {
    titleSuffix: "绝心大招后衔接追形与开天",
    detail: "终结技绝心施加破防并开启二段窗口后，在爆发期内衔接追形与开天。",
  },
  mimino_unit_detonate: {
    titleSuffix: "区域肃清主动回收单元",
    detail: "无受控触发时可花费 0.5 格技力施放区域肃清立即造成破防并获得 7% 物理增幅。",
  },
  rossi_combo_p2: {
    titleSuffix: "燎影时刻衔接二段连携",
    detail: "施放一段连携后在 4.5s 窗口内衔接二段，消耗法术附着额外叠加 2 层破防并提升暴击暴伤。",
  },
  si_ink_soul: {
    titleSuffix: "起墨拉魂与收笔提前结算",
    detail: "笔意期间可穿插 0.15 格起墨与 0 技力收笔提前引爆池内固定真伤，否则在 20s 到期时自然结算。",
  },
  tangtang_plunge: {
    titleSuffix: "水阵内主控下落引爆巨浪",
    detail: "古老图形 4s 存活期内由主控穿插下落攻击，将自然巨浪替换为 700% 强化巨浪并免费卷起水龙卷挂寒冷附着与法术脆弱。",
  },
};

export function formatDerivedPolicyMeta(meta: DerivedPolicyMeta): {
  title: string;
  detail: string;
} {
  const actor = resolveOperatorName(meta.operatorId);
  const tpl = DERIVED_POLICY_TEMPLATES[meta.key];
  if (tpl) {
    return {
      title: actor ? `${actor} ${tpl.titleSuffix}` : tpl.titleSuffix,
      detail: tpl.detail,
    };
  }
  return {
    title: actor ? `${actor} 派生策略` : "派生策略",
    detail: "控制该干员专属派生动作在自动排轴中的编入策略。",
  };
}
