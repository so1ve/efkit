import { getCombatOperator } from "#lib/domains/combat/catalog";
import type {
  InstructionActionKind,
  SkillSlotKey,
  StepDefenseSupportEvent,
} from "#lib/domains/combat/api.gen";
import {
  OPERATOR_ID,
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import {
  ACTION_KIND_FULL_LABELS,
  ACTION_KIND_SHORT_LABELS,
} from "./combat-core";

function formatUnknownKeyFallback(key: string): string {
  const trimmed = key.trim();
  if (!trimmed) return "";
  return trimmed.replace(/_/g, " ");
}

export const DEFENSE_EVENT_LABELS: Record<StepDefenseSupportEvent["kind"], string> = {
  guarded: "格挡",
  counter_triggered: "弹反成功",
  evaded: "闪避",
  shield_applied: "护盾",
  healed: "治疗",
  controller_damaged: "主控受伤",
  enemy_telegraph: "敌方蓄力",
};

export const VARIANT_KEY_LABELS: Record<string, string> = {
  arcane_detonate: "引爆",
  arcane_ult_p2: "二段",
  ardelia_pickup: "拾取",
  argent_flow_benting: "奔霆",
  blocked_horizon: "超时",
  blocked_missing_operator: "缺失",
  camille_hunt: "追猎",
  kay_pickup: "拾取",
  liino_cancel: "中止",
  mifu_s2: "追形",
  mifu_s3: "开天",
  mimino_cancel: "肃清",
  plunge: "下落",
  purrchena_headbutt: "头槌",
  rossi_combo_p2: "二段连",
  si_ink_close: "收笔",
  si_ink_open: "起墨",
  switch_controller: "切主控",
  hold_max_stacks: "憋满4层状态",
  hold_pool_settle: "等待真伤池结算",
  hold_custom_duration: "持续平A",
};

interface ActionKeySpec {
  full: string;
  short: string;
  skillSlot?: SkillSlotKey;
  subSuffix?: string;
}

const ACTION_KEY_SPECS: Record<string, ActionKeySpec> = {
  attack: { full: "普通攻击", short: "普攻", skillSlot: "attack" },
  battle: { full: "战技", short: "战技", skillSlot: "battle" },
  combo: { full: "连携技", short: "连携", skillSlot: "combo" },
  ult: { full: "终结技", short: "终结", skillSlot: "ultimate" },
  ultimate: { full: "终结技", short: "终结", skillSlot: "ultimate" },
  ult_sub: { full: "二段终结技", short: "二段", skillSlot: "ultimate" },
  plunge: { full: "下落攻击", short: "下落" },
  pickup: { full: "场地拾取", short: "拾取" },
  switch_controller: { full: "切换主控", short: "切主控" },
  hold: { full: "暂缓按技", short: "暂缓按技" },
  hold_max_stacks: { full: "憋满4层状态", short: "等满层" },
  hold_pool_settle: { full: "等待真伤池结算", short: "等结算" },
  hold_custom_duration: { full: "持续平A", short: "持续平A" },
  blocked: { full: "触发受阻", short: "受阻" },
  blocked_horizon: { full: "超出限时", short: "超时" },
  blocked_missing_operator: { full: "不在队伍中", short: "缺失" },
  arcane_detonate: { full: "引爆囹圄", short: "引爆", skillSlot: "battle", subSuffix: "引爆囹圄" },
  arcane_ult_p2: { full: "破晦诀明", short: "诀明" },
  ardelia_pickup: { full: "触碰多利影子", short: "拾取" },
  argent_flow_benting: { full: "奔霆", short: "奔霆" },
  camille_hunt: { full: "追猎", short: "追猎" },
  kay_pickup: { full: "顺路拾武捡点心", short: "拾取" },
  liino_cancel: { full: "姿态中止", short: "中止" },
  mifu_s1: { full: "断云", short: "断云", skillSlot: "battle", subSuffix: "断云" },
  mifu_s2: { full: "追形", short: "追形", skillSlot: "battle", subSuffix: "追形" },
  mifu_s3: { full: "开天", short: "开天", skillSlot: "battle", subSuffix: "开天" },
  mimino_deploy: { full: "区域标记", short: "布雷", skillSlot: "battle", subSuffix: "区域标记" },
  mimino_cancel: { full: "区域肃清", short: "肃清", skillSlot: "battle", subSuffix: "区域肃清" },
  purrchena_headbutt: { full: "离我的朋友远点！", short: "头槌" },
  rossi_combo_p2: { full: "燎影时刻 二段", short: "二段连", skillSlot: "combo", subSuffix: "二段" },
  si_ink_open: { full: "起墨", short: "起墨" },
  si_ink_close: { full: "收笔", short: "收笔" },
  laevatain_battle_molten: { full: "满熔火", short: "战技", skillSlot: "battle", subSuffix: "满熔火" },
  laevatain_battle_ult: { full: "强化", short: "战技", skillSlot: "battle", subSuffix: "强化" },
  zhuang_fangyi_battle_free: { full: "免费", short: "战技", skillSlot: "battle", subSuffix: "免费" },
  zhuang_fangyi_battle_ult: { full: "天理合真", short: "战技", skillSlot: "battle", subSuffix: "天理合真" },
};

export const ACTION_KEY_LABELS: Record<string, string> = Object.fromEntries(
  Object.entries(ACTION_KEY_SPECS).map(([k, v]) => [k, v.full]),
);

export function formatCueActionLabel(
  operatorId: string | undefined,
  action: InstructionActionKind,
  actionKey: string,
  variantKey?: string,
): { actionLabel: string; shortLabel: string } {
  const op = operatorId ? getCombatOperator(operatorId) : undefined;
  const spec = ACTION_KEY_SPECS[actionKey];
  const varLabel = variantKey ? VARIANT_KEY_LABELS[variantKey] : undefined;

  if (spec) {
    if (spec.skillSlot && op) {
      const baseName = op.skills[spec.skillSlot].name;
      const actionLabel = spec.subSuffix ? `${baseName} ${spec.subSuffix}` : baseName;
      return { actionLabel, shortLabel: varLabel ?? spec.short };
    }
    return { actionLabel: spec.full, shortLabel: varLabel ?? spec.short };
  }

  if (op) {
    if (action === "battle") {
      return { actionLabel: op.skills.battle.name, shortLabel: varLabel ?? "战技" };
    }
    if (action === "combo") {
      return { actionLabel: op.skills.combo.name, shortLabel: varLabel ?? "连携" };
    }
    if (action === "ultimate") {
      return {
        actionLabel: op.skills.ultimate.name,
        shortLabel: varLabel ?? ACTION_KIND_SHORT_LABELS[action],
      };
    }
  }

  return {
    actionLabel: ACTION_KIND_FULL_LABELS[action] ?? formatUnknownKeyFallback(actionKey),
    shortLabel: varLabel ?? ACTION_KIND_SHORT_LABELS[action] ?? "战技",
  };
}

export function formatActionKeyShort(
  operatorId: string | undefined,
  actionKey: string,
  fallbackAction: InstructionActionKind = "battle",
): string {
  return formatCueActionLabel(operatorId, fallbackAction, actionKey).actionLabel;
}

export function formatPaletteMoveLabel(
  action: InstructionActionKind,
  variantKey?: string,
): string {
  if (variantKey && VARIANT_KEY_LABELS[variantKey]) {
    return VARIANT_KEY_LABELS[variantKey];
  }
  return ACTION_KIND_SHORT_LABELS[action];
}

const CUE_HINT_LABELS: Record<string, string> = {
  add_inflict_stack: "补1层附着",
  amp_reduce_cd: "增幅减冷却",
  apply_break: "施加破防",
  apply_corrupt_shred: "挂腐蚀减抗",
  apply_high_spell_vuln: "挂高额法脆",
  apply_phys_vuln_break: "挂物脆+破防",
  apply_phys_vuln_window: "挂物脆开窗",
  apply_pulse_fire_amp: "挂电火增幅",
  apply_pulse_fire_vuln: "挂电火脆弱",
  armed_five_shot: "持矢五连射",
  attach_slow_bomb: "挂减速炸弹",
  blizzard_freeze: "暴风雪冻结",
  blocked: "触发受阻",
  blocked_horizon: "超出限时",
  blocked_missing_operator: "干员缺失",
  break_apply_scar: "破防挂斫痕",
  break_open_s2: "破防进追形",
  break_phys_vuln: "破防挂物脆",
  break_shelter: "破防开庇护",
  break_weaken: "破防挂虚弱",
  burst_window: "爆发窗口按",
  combo_p2_2_break: "二段叠2破防",
  combo_ready: "亮起即按",
  combo_sp_gain: "连击回技力",
  consume_3_break_s3: "消3破开天",
  consume_anomaly_burst: "吞异常爆射",
  consume_break_fracture: "消破挂碎甲",
  consume_conduct_forge: "消导电铸剑",
  consume_conduct_sp: "消导电回技",
  consume_corrupt_vuln: "消腐蚀挂脆弱",
  consume_cryst_energy: "吞冰高伤回能",
  consume_cryst_freeze_energy: "消冰冻结回能",
  consume_cryst_freeze_sp: "消冰冻结回技",
  consume_pulse_omni_conduct: "消电全导电",
  convert_to_arrows: "充能转猎矢",
  copy_inflict: "复制挂附着",
  copy_vuln: "复制挂脆弱",
  counter_stack_break: "反击叠破防",
  crush_break: "猛击消破防",
  crush_consume_break: "猛击清破防",
  cryst_natural_amp: "寒自然增幅",
  deploy_spears: "部署3柄雷枪",
  detonate_phys_vuln: "引爆挂物脆",
  detonate_prison_sp: "引爆囹圄返技",
  drop_spear_shred: "降雷枪减抗",
  early_detonate_bomb: "提前引爆炸弹",
  early_settle_pool: "提前结真伤",
  emergency_heal: "紧急治疗",
  enhanced_normal_burst: "强化普攻爆发",
  fire_slam_shield: "灼热砸护盾",
  five_shot_consume_natural: "五连消自然",
  followup_claw_mark: "追击挂爪印",
  followup_gain_link: "追击获连击",
  followup_inflict_cryst: "追击挂寒冷",
  followup_inflict_fire: "追击挂灼热",
  followup_pulse: "追击挂电磁",
  followup_sp_gain: "追击回技力",
  followup_stack_break: "追击叠破防",
  followup_stack_molten: "追击叠熔火",
  force_burning: "强制挂燃烧",
  force_conduct: "强制挂导电",
  fracture_or_break: "碎甲或补破防",
  free_followup: "派生即按",
  free_forge_3_swords: "免费铸3剑",
  free_hunt_sp: "0耗追猎回技",
  gather_freeze_energy: "聚怪冻结回能",
  gather_inflict_natural: "聚怪挂自然",
  grant_amp: "提供增幅",
  gravity_strike: "重力场打击",
  half_sp_crush: "半格猛击",
  half_sp_phys_amp: "半格挂物增",
  half_sp_s3_slash: "半格开天斩",
  hammer_sp_gain: "砸锤回技力",
  heal_energy: "回血回能量",
  high_crit_fire_burst: "高暴伤火爆发",
  high_cryst_slash: "高倍寒冷斩",
  high_mult_followup: "高倍追击",
  hold: "暂缓按技",
  hold_custom_duration: "持续平A",
  hold_duration: "暂缓按技",
  hold_max_stacks: "憋满4层状态",
  hold_pool_settle: "等待真伤池结算",
  hold_timeout: "等待超时",
  inflict_cryst: "挂寒冷附着",
  inflict_cryst_shelter: "挂冰开庇护",
  inflict_cryst_sp: "挂冰回技力",
  inflict_fire: "挂灼热附着",
  inflict_fire_open_hunt: "挂火开追猎",
  inflict_fire_vuln: "挂火+脆弱",
  inflict_natural: "挂自然附着",
  inflict_pulse: "挂电磁附着",
  inflict_pulse_crush: "挂电接猛击",
  infused_inflict_cryst: "强化挂寒冷",
  intercept_shield: "拦截给护盾",
  knockdown_heal: "倒地回血",
  knockdown_stack_break: "击倒叠破防",
  launch_break: "击飞挂破防",
  launch_stack_break: "击飞叠破防",
  lightning_energy: "雷击补能量",
  link_stack_2_break: "连击叠2破防",
  load_enhanced_arrows: "装填强化箭",
  max_molten_slash: "满熔火强斩",
  multi_natural_strike: "多段自然冲击",
  natural_strike: "自然冲击",
  on_prompt: "亮起即按",
  one_vortex_sp: "1涡流返技",
  open_ink_pool_cryst: "铺笔意挂冰",
  open_ink_pool_fire: "铺笔意挂火",
  open_ink_soul: "起墨拉墨魂",
  open_prison_vuln: "立囹圄挂脆",
  open_shelter_sp: "展开庇护返技",
  open_sing_atk: "开演唱加攻",
  phys_hook: "物理挥钩",
  phys_launch_pierce: "物理挑飞强刺",
  pickup_sp_gain: "拾取回技力",
  plunge_in_field: "领域内下落",
  plunge_field: "水阵下落浪",
  pulse_burst_lightning: "电磁爆发落雷",
  pulse_sp_gain: "电击回技力",
  quad_inflict: "四连补附着",
  quick_thrust: "快速突刺",
  ready_sp: "够技力即按",
  reapply_conduct: "消电重挂导电",
  recall_spears: "召回雷枪穿刺",
  recall_weapons_burning: "收武挂燃烧",
  recall_weapons_natural: "收武挂自然",
  refund_half_sp_deploy: "返半格布雷",
  refund_half_sp_s2: "返半格接追形",
  seal_crystal: "封印挂结晶",
  seven_slash_burst: "七连斩爆发",
  shatter_crystal_burst: "碎结晶高伤",
  shatter_crystal_crush: "碎结晶猛击",
  shatter_phys_vuln: "碎冰挂物脆",
  spawn_vortex: "生成涡流",
  spend_1_sp: "满1格即按",
  stack_2_break: "叠2层破防",
  stack_molten: "叠熔火层数",
  summon_crystal: "召唤支援晶",
  summon_sword_lightning: "唤剑落雷",
  switch_controller: "切换驻场主控",
  tangtang_water_field: "铺4s水阵待下落",
  throw_spear: "投枪雷击",
  throw_weapon_sp: "掷武器回技",
  twilight_enhanced_basic: "4段强普攒熔火",
  two_vortex_sp: "2涡流返技",
  ult_p2_burst: "二段大爆发",
  ult_ready: "满能即按",
  ult_sp_gain: "三段回技力",
  arcane_open_matrix: "破晦阵需2重击",
  cancel_sing_stance: "中止演唱姿态",
  iron_oath_sp_gain: "铁誓5次返技",
  open_arcane_matrix: "破晦阵需2重击",
  open_water_field: "铺4s水阵待下落",
  zhuang_enhanced_stance: "3段强普+0耗铸剑",
};

const EMPTY_ULT_HINT_BY_OPERATOR: Partial<Record<OperatorId, string>> = {
  [OPERATOR_ID.laevatain]: "4段强普攒熔火",
  [OPERATOR_ID.zhuang_fangyi]: "3段强普+0耗铸剑",
  [OPERATOR_ID.tangtang]: "铺4s水阵待下落",
  [OPERATOR_ID.arcane]: "破晦阵需2重击",
  [OPERATOR_ID.pogranichnik]: "铁誓5次返技",
};

export const STANCE_DIRECTIVE_LABELS: Record<string, string> = {
  yvonne_ult: "连射叠暴→尾刀",
  yvonne_rapid: "连射叠暴→尾刀",
  laevatain_twilight: "4段魔剑吸火",
  zhuang_fangyi_ult: "3段强普+铸剑",
  typhoeus_aerial: "点射浮空猎矢",
  typhoeus_float: "点射浮空猎矢",
  liino_high_song: "禁中止保终幕",
  liino_sing: "驻唱全队攻刃",
};

export function formatCueHint(
  cueHintKey: string,
  cueHintSec?: number,
  fallbackCtx?: {
    operatorId?: string;
    action?: InstructionActionKind;
    formId?: string;
  },
): string {
  if (!cueHintKey) {
    if (fallbackCtx?.formId === "liino_cancel") {
      return CUE_HINT_LABELS.cancel_sing_stance;
    }
    if (fallbackCtx?.action === "ultimate" && fallbackCtx.operatorId) {
      const opId = resolveOperatorId(fallbackCtx.operatorId);
      if (opId && EMPTY_ULT_HINT_BY_OPERATOR[opId]) {
        return EMPTY_ULT_HINT_BY_OPERATOR[opId]!;
      }
    }
    return "";
  }
  if (cueHintKey === "hold_duration" && cueHintSec !== undefined) {
    return `${cueHintSec}s`;
  }
  return CUE_HINT_LABELS[cueHintKey] ?? formatUnknownKeyFallback(cueHintKey);
}

export const ALREADY_IN_STANCE_LABELS: Record<string, string> = {
  active_controller: "该干员已是当前驻场主控",
  arcane_matrix: "破晦阵持续中",
  camille_hunt: "当前处于追猎免费派生窗口，请先施放追猎",
  forced_controller_lock: "强制驻场锁定，暂无法接管主控",
  laevatain_twilight: "黄昏强化状态持续中",
  liino_high_song: "高歌终结姿态持续中",
  liino_sing: "已处于演唱或高歌姿态，需先中止姿态方可重开闪耀焦点",
  mifu_chain_window: "当前处于多段派生窗口，请先施放追形或开天",
  mimino_unit_active: "场上已有守备单元，可触发连携或施放区域肃清",
  purrchena_guard: "当前处于立盾庇护姿态，可施放头槌撞击",
  rossi_combo_p2: "当前处于二段连携窗口",
  si_ink_pool: "场上已有笔意真伤池，请等待结算或施放收笔",
  si_ink_soul: "已拉出墨魂，请施放收笔结算或重铺河山共影",
  typhoeus_aerial: "浮空连射状态持续中",
  yvonne_ult: "冷冻射手状态持续中",
  zhuang_fangyi_ult: "天理合真状态持续中",
};

export const NEEDS_PRIOR_STATE_LABELS: Record<string, string> = {
  arcane_array: "未开启破晦阵，破晦诀明未解锁",
  arcane_prison: "场上无囹圄可引爆",
  arcane_wisd_stance: "需切换至阵诀 智姿态方可由战技引爆囹圄",
  ardelia_shadow: "场地上暂无可触碰的多利影子",
  camille_ult_hunt: "需先施放猩红坠雨解锁追猎",
  kay_ground_pickup: "场地上暂无可拾取的武器或蜜饼点心",
  kay_held_weapon: "手中无可用武器，需战技召回或走位拾取",
  liino_sing: "需先开启闪耀焦点进入演唱姿态",
  mifu_s2_window: "需先施放断云、拳出无悔或绝心进入追形二段",
  mifu_s3_window: "需在目标3层破防下施放追形解锁三段开天",
  mimino_unit_active: "需场上存在存活的便携式守备单元",
  purrchena_guard: "需先施放战技立盾方可施放头槌撞击",
  rossi_combo_p1: "需先施放一段连携解锁燎影时刻二段",
  si_ink_soul: "需先在笔意期间施放起墨拉出墨魂方可收笔",
  typhoeus_revelation_8: "启示未满8层，野棘丛生未就绪",
};
