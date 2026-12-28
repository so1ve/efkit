import {
  OPERATOR_ID,
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import { getCombatOperator } from "#lib/domains/combat/catalog";
import type {
  AttrKey,
  HudBadgeSpec,
  InstructionActionKind,
  SkillSlotKey,
  StepDefenseSupportEvent,
} from "#lib/domains/combat/api.gen";
import {
  ACTION_KIND_FULL_LABELS,
  ACTION_KIND_SHORT_LABELS,
  ATTR_KEY_LABELS,
  opName,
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

export const CUE_HINT_LABELS: Record<string, string> = {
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

export const FIELD_KEY_LABELS: Record<string, string> = {
  any_field: "激活领域或水阵",
  arcane_matrix: "破晦阵",
  plunge_field: "古老图形水阵",
  water_field: "水阵",
};

export const ATTACHMENT_KEY_LABELS: Record<string, string> = {
  originium_crystal: "源石结晶",
};

export const DAMAGE_POOL_KEY_LABELS: Record<string, string> = {
  si_ink_pool: "笔意真伤池",
  status_burning: "燃烧",
  status_conduct: "导电",
  status_corrupt: "腐蚀",
  status_fracture: "碎甲",
};

export const ULT_P2_KEY_LABELS: Record<string, string> = {
  arcane_ult_p2: "破晦诀明",
};

export function formatFieldKey(key: string): string {
  return FIELD_KEY_LABELS[key] ?? formatUnknownKeyFallback(key);
}

export function formatAttachmentKey(key: string): string {
  return ATTACHMENT_KEY_LABELS[key] ?? formatUnknownKeyFallback(key);
}

export function formatDamagePoolKey(key: string): string {
  return DAMAGE_POOL_KEY_LABELS[key] ?? formatUnknownKeyFallback(key);
}

export function formatUltP2Label(ultP2Key?: string): string {
  if (!ultP2Key) return "二段终结技";
  return ULT_P2_KEY_LABELS[ultP2Key] ?? ACTION_KEY_LABELS[ultP2Key] ?? formatUnknownKeyFallback(ultP2Key);
}

export const BUFF_KEY_LABELS: Record<string, string> = {
  akekuri_recovery_atk: "正向反馈攻刃",
  akekuri_ult_team_atk: `${opName(OPERATOR_ID.akekuri)}潜能全队攻刃`,
  alesh_rare_fish: "愿者上钩全队攻刃",
  antal_fire_vuln: "焦点灼热脆弱",
  antal_pulse_vuln: "焦点电磁脆弱",
  antal_ult_fire_amp: "超频灼热增幅",
  antal_ult_pulse_amp: "超频电磁增幅",
  arcane_prison_cryst_vuln: "囹圄寒冷脆弱",
  arcane_prison_nat_vuln: "囹圄自然脆弱",
  arcane_ult_cryst_vuln: "破晦寒冷脆弱",
  arcane_ult_nat_vuln: "破晦自然脆弱",
  arcane_wisd_ult_amp: "破晦法术增幅",
  arclight_wild_pulse_dmg: "荒野游人全队电伤",
  ardelia_all_vuln: `${opName(OPERATOR_ID.ardelia)}全类脆弱`,
  argent_flow_conduct_omni: "奔霆全类导电",
  argent_flow_p3_pulse: `${opName(OPERATOR_ID.argent_flow)}潜能电磁增伤`,
  argent_flow_sunderization_crush: "殷雷猛击倍率",
  argent_flow_team_arts: "霆曦技艺加成",
  avywenna_pulse_shred: "天雷电磁减抗",
  avywenna_pulse_vuln: "委婉手段电磁脆弱",
  camille_fire_vuln: "绯蝠灼热脆弱",
  camille_self_fire: "血涌自身火伤",
  camille_team_fire: "血涌全队火伤",
  catcher_shelter: "刚性阻击庇护",
  chen_qianyu_slashing_edge_atk: "斩锋攻刃",
  da_pan_crush_phys: "勾芡物理增伤",
  da_pan_kill: "精烹细作物理增伤",
  ember_hit_atk: "以铁还铁攻刃",
  ember_p5_shield_atk: "铁誓护盾攻刃",
  ember_shelter: "陷阵之志庇护",
  endministrator_crystal_atk: "本质瓦解攻刃",
  endministrator_p2_others_atk: "权能映射队友攻刃",
  estella_phys_vuln: `${opName(OPERATOR_ID.estella)}物理脆弱`,
  fluorite_evade: "捉摸不定攻刃",
  gilberta_gravity_vuln: "重力场法术脆弱",
  kay_team_natural_dmg: "无底武器库自然增伤",
  kay_team_spell_dmg: "无底武器库法伤",
  laevatain_ignore: "灼心无视火抗",
  laevatain_shelter: "黄昏庇护",
  last_rite_cryst_vuln: "噬冬寒冷脆弱",
  last_rite_guard: "严霜护体减伤",
  last_rite_infusion: "低温灌注重击加成",
  lifeng_phys_vuln: `${opName(OPERATOR_ID.lifeng)}物理脆弱`,
  liino_shelter: "偶像领域庇护",
  liino_team_atk: "演唱全队攻刃",
  liino_ult_nat_amp: "高歌自然增幅",
  liino_ult_pulse_amp: "高歌电磁增幅",
  mifu_p3_atk: `${opName(OPERATOR_ID.mifu)}潜能攻刃`,
  mifu_phys_vuln: `${opName(OPERATOR_ID.mifu)}物理脆弱`,
  mimino_phys_amp: "守备区物理增幅",
  mimino_shelter: "守备区庇护",
  mimino_ult_phys_vuln: "直接瞄准物理脆弱",
  link: "连击",
  originium_crystal: "源石结晶易伤",
  perlica_p3_atk: "监督重任攻刃",
  pogranichnik_ally_arts: "士气激昂友方技艺",
  pogranichnik_ally_atk: "士气激昂友方攻刃",
  pogranichnik_banner_arts: "活着的旗帜技艺",
  pogranichnik_banner_atk: "活着的旗帜攻刃",
  pogranichnik_oath_team_atk: "战术教导攻刃",
  purrchena_guard: "立盾庇护",
  purrchena_special: "特别礼物法术脆弱",
  rossi_claw_fire_vuln: "斫痕灼热脆弱",
  rossi_claw_phys_vuln: "斫痕物理脆弱",
  rossi_combo2_crit: "红狼暴击提升",
  rossi_combo2_crit_dmg: "红狼暴伤提升",
  si_p2_atk: `${opName(OPERATOR_ID.si)}潜能攻刃`,
  si_ult_cryst_amp: "流华寒冷增幅",
  si_ult_fire_amp: "流华灼热增幅",
  suit_bonekrusha_cross_skill: "碾骨技能增伤",
  suit_eternal_xiranite_others_dmg: "长息队友增伤",
  suit_frontiers_team_dmg: "拓荒全队增伤",
  suit_lynx_dmg_red: "生物辅助减伤",
  suit_grizzled_edge_phys: "旧锋物理增伤",
  suit_hot_work_fire: "动火用灼热增伤",
  suit_hot_work_nat: "动火用自然增伤",
  suit_pulser_labs_cryst: "脉冲式寒冷增伤",
  suit_pulser_labs_pulse: "脉冲式电磁增伤",
  suit_tide_surge_spell: "潮涌法术增伤",
  suit_type50_yinglung_next_combo: "应龙连携增伤",
  tangtang_spell_vuln: "涡流法术脆弱",
  typhoeus_field: "荆棘箭阵自然爆发易伤",
  typhoeus_float_atk: "浮空攻刃",
  typhoeus_guard: "猎手专注护罩",
  wpn_amaranthine_arts: "赤缨技艺强度",
  wpn_amaranthine_tassel_phys: "赤缨物理增伤",
  wpn_ancient_canal: "古渠物理增伤",
  wpn_artzy_tyrannical: "艺术暴君寒冷增伤",
  wpn_aspirant: "仰止终结技物理增伤",
  wpn_battle_hit_atk: "武器战技命中攻击",
  wpn_beacon_self: "灯火使命自身增伤",
  wpn_beacon_team: "灯火使命全队增伤",
  wpn_blessing_of_lustrous_carmine_atk: "镀红祝福全队攻击",
  wpn_blessing_of_lustrous_carmine_fire: "镀红祝福全队灼热增伤",
  wpn_brigands_calling_cryst: "落草寒冷增伤",
  wpn_brigands_calling_vuln: "落草法术易伤",
  wpn_chimeric_justice: "嵌合正义攻击",
  wpn_chivalric_virtues_team_atk: "骑士精神全队攻击",
  wpn_clannibal_vuln: "同类相食属性易伤",
  wpn_cohesive_traction: "向心之引战技电磁增伤",
  wpn_combo_cast_atk: "武器连携施放攻击",
  wpn_delivery_guaranteed_team: "使命必达全队法术增伤",
  wpn_dessert_arts: "点心时刻技艺强度",
  wpn_dessert_spell: "点心时刻法术增伤",
  wpn_detonation_unit: "爆破单元法术易伤",
  wpn_edge_of_lightness: "O.B.J.轻芒灼热与电磁增伤",
  wpn_eminent_repute_atk: "显赫声名攻击",
  wpn_etch_figure: "作品：蚀迹队友法术增伤",
  wpn_exemplar: "典范物理增伤",
  wpn_farsight_arts: "遥望全队技艺强度",
  wpn_farsight_defense: "遥望全队防御",
  wpn_farsight_team_dmg: "遥望全队增伤",
  wpn_final_strike_atk: "武器重击命中攻击",
  wpn_finchaser_30_vuln: "逐鳞3.0寒冷易伤",
  wpn_flickers: "雾中微光电磁增伤",
  wpn_forgeborn_scathe_norm: "熔铸火焰普攻增伤",
  wpn_glorious_memory: "光荣记忆终结技增伤",
  wpn_golden_age_heal: "黄金时代治疗效率",
  wpn_golden_age_team: "黄金时代全队法术增伤",
  wpn_grand_vision: "宏愿物理增伤",
  wpn_heavy_burden: "O.B.J.重荷防御",
  wpn_home_longing: "望乡战技增伤",
  wpn_industry_arts: "聚合工业技艺强度",
  wpn_industry_pulse: "聚合工业电磁增伤",
  wpn_jade_vessel_combo: "玉中身连携技增伤",
  wpn_jade_vessel_vuln: "玉中身易伤",
  wpn_jet_b: "J.E.T.战技触发法术增伤",
  wpn_jet_c: "J.E.T.连携触发法术增伤",
  wpn_khravengger_combo: "赫拉芬格连携触发寒冷增伤",
  wpn_khravengger_cryst: "赫拉芬格战技触发寒冷增伤",
  wpn_lone_barge: "孤舟消耗异常增伤",
  wpn_lone_barge_ultimate: "孤舟终结技触发增伤",
  wpn_long_heritage_frost: "悠久传承寒冷增伤",
  wpn_long_heritage_team: "悠久传承全队法术增伤",
  wpn_lunar_calling_atk: "唤月全队攻击",
  wpn_lunar_calling_pulse: "唤月电磁增伤",
  wpn_mountain_bearer_break: "负山破防增伤",
  wpn_mountain_bearer_break_attr: "负山破防全能力",
  wpn_mountain_bearer_vuln_attr: "负山脆弱全能力",
  wpn_navigator: "领航者寒冷与自然增伤",
  wpn_navigator_crit: "领航者暴击率",
  wpn_never_rest_others: "不知归队友物理增伤",
  wpn_never_rest_self: "不知归自身物理增伤",
  wpn_obj_arts_identifier_team: "O.B.J.术识全队增伤",
  wpn_oblivion_c: "遗忘连携触发法术增伤",
  wpn_oblivion_u: "遗忘终结技触发法术增伤",
  wpn_phantom_pain: "幻想苦痛物理增伤",
  wpn_raid_comet_nat: "突击流星自然增伤",
  wpn_raid_comet_spell: "突击流星全队法术增伤",
  wpn_rapid_ascent: "扶摇物理增伤",
  wpn_rational_farewell: "理性告别攻击",
  wpn_razorhorn: "O.B.J.尖峰增伤",
  wpn_razorhorn_atk: "O.B.J.尖峰攻击",
  wpn_stanza: "悼亡诗异属性队友攻击",
  wpn_star_of_tomorrow_team: "明日之星全队增伤",
  wpn_starry_beach: "沧溟星梦法术易伤",
  wpn_sufferings_end_nat: "苦难的尽头自然增伤",
  wpn_sundered_prince: "破碎君王攻击",
  wpn_sweet_deal_spell: "甜美交易全队法术增伤",
  wpn_type42_burst: "四二式肃阵爆发易伤",
  wpn_type42_self_atk: "四二式肃阵自身攻击",
  wpn_type42_solemn_phalanx_self_spell: "四二式肃阵自身法术增伤",
  wpn_type42_vulnerability: "四二式肃阵脆弱易伤",
  wpn_umbra_of_frigid_eventide_arts: "寒夜幽影技艺强度",
  wpn_umbra_of_frigid_eventide_spell: "寒夜幽影法术增伤",
  wpn_umbral_torch: "黯色火炬灼热与自然增伤",
  wpn_velocitous: "O.B.J.迅极自然增伤",
  wpn_wedge_anomaly: "楔子异常触发法术增伤",
  wpn_wedge_battle: "楔子战技触发法术增伤",
  wpn_white_night_nova_arts: "白夜新星技艺强度",
  wpn_white_night_nova_spell: "白夜新星法术增伤",
  wpn_wild_wanderer: "迷失荒野物理与电磁增伤",
  wulfgard_self_fire: "灼热獠牙火伤",
  wulfgard_team_fire: "狩猎时刻队友火伤",
  xaihi_cryst_vuln: "启动进程寒冷脆弱",
  xaihi_spell_amp: "晶球法术增幅",
  xaihi_ult_cryst_amp: "圣域寒冷增幅",
  xaihi_ult_nat_amp: "圣域自然增幅",
  yvonne_max_crit: "满层连射额外暴伤",
  yvonne_shooter_atk: "冷冻射手攻刃",
  yvonne_shooter_crit: "冷冻射手暴伤",
  yvonne_shooter_rate: "冷冻射手暴击",
  zhuang_fangyi_ignore: "万钧风雷无视电抗",
  zhuang_fangyi_self_pulse_amp: "天地造化电磁增幅",
  // Fields & damage pools that also appear as BuffCoverageSpan.buffKey
  arcane_matrix: "破晦阵",
  water_field: "古老图形 水阵",
  si_ink_pool: "笔意真伤池",
};

export const MODIFIER_SOURCE_LABELS: Record<string, string> = {
  ...BUFF_KEY_LABELS,
  elem_vuln_amp: "脆弱倍率放大",
  ignore_res: "无视抗性",
  move_extra_dmg: "招式独立增伤",
  panel_all_dmg: "面板全伤",
  panel_attack_dmg: "普攻增伤",
  panel_battle_dmg: "战技增伤",
  panel_broken_dmg: "对失衡增伤",
  panel_combo_dmg: "连携增伤",
  panel_elem_dmg: "面板属性增伤",
  panel_spell_dmg: "面板法术增伤",
  panel_ult_dmg: "终结技增伤",
  status_conduct: "导电易伤",
  status_corrupt: "腐蚀减抗",
  status_fracture: "碎甲易伤",
  suit_aethertech: "轻超域",
  suit_qingbo_stacks: "清波叠层",
  suit_xiranflow_stacks: "壤流叠层",
};

export function formatBuffKey(buffKey: string): string {
  return (
    BUFF_KEY_LABELS[buffKey] ??
    FIELD_KEY_LABELS[buffKey] ??
    DAMAGE_POOL_KEY_LABELS[buffKey] ??
    MODIFIER_SOURCE_LABELS[buffKey] ??
    formatUnknownKeyFallback(buffKey)
  );
}

export const BADGE_KEY_LABELS: Record<string, string> = {
  active_controller: "驻场主控",
  active_stance: "强化姿态",
  arcane_array: "破晦阵",
  arcane_detonate: "囹圄引爆",
  arcane_matrix: "破晦阵",
  arcane_prison: "囹圄",
  arcane_ult_p2: "诀明",
  arcane_wisd_stance: "阵诀 智",
  ardelia_pickup: "多利影子",
  ardelia_shadow: "多利影子",
  argent_flow_benting: "奔霆",
  argent_flow_yinlei: "殷雷",
  avywenna_spears: "雷枪",
  battle: "持续引导",
  camille_hunt: "追猎",
  camille_ult_hunt: "追猎",
  chen_qianyu_edge: "斩锋",
  combo: "连携技",
  da_pan_prep: "备菜",
  fluorite_bomb: "黏弹",
  forced_controller_lock: "强制驻场",
  hold: "暂缓按技",
  kay_ground_pickup: "地面掉落物",
  kay_held_weapon: "持有武器",
  kay_pickup: "武器或点心",
  kay_weapons: "武器",
  laevatain_molten: "熔火",
  laevatain_twilight: "黄昏",
  last_rite_infusion: "灌注",
  lifeng_link: "连击",
  liino_cancel: "姿态切换",
  liino_high_song: "高歌",
  liino_sing: "演唱",
  mifu_chain_window: "多段派生",
  mifu_s2: "追形",
  mifu_s2_window: "追形二段",
  mifu_s3: "开天",
  mifu_s3_window: "开天三段",
  mimino_cancel: "区域肃清",
  mimino_unit: "守备",
  mimino_unit_active: "守备单元",
  originium_crystal: "结晶",
  pickup: "场地掉落物",
  plunge: "领域下落",
  pogranichnik_oath: "铁誓",
  purrchena_guard: "立盾庇护",
  purrchena_headbutt: "头槌反击",
  rossi_combo_p1: "一段连携",
  rossi_combo_p2: "二段窗",
  si_ink_close: "收笔结算",
  si_ink_open: "起墨",
  si_ink_pool: "笔意",
  si_ink_soul: "墨魂",
  stance: "姿态切换",
  switch_controller: "切换主控",
  tangtang_vortex: "涡流",
  typhoeus_aerial: "浮空连射",
  typhoeus_arrows: "猎矢",
  typhoeus_revelation_8: "满8点启示",
  ult: "终结技",
  ult_p2: "二段终结技",
  ultimate: "持续引导",
  water_field: "水阵",
  xaihi_crystal: "晶球",
  yvonne_instant_heavy: "瞬重击",
  yvonne_rapid: "速射",
  yvonne_ult: "冷冻射手",
  zhuang_fangyi_swords: "青霆剑",
  zhuang_fangyi_ult: "天理合真",
};

export const FOLLOWUP_WINDOW_LABELS: Record<string, string> = {
  arcane_detonate: "囹圄引爆",
  arcane_ult_p2: "破晦诀明",
  battle_consume: "追加射击",
  battle_free: "免费战技",
  ardelia_pickup: "多利影子",
  argent_flow_benting: "殷雷奔霆",
  argent_flow_yinlei: "殷雷",
  camille_hunt: "追猎",
  kay_pickup: "地面武器或点心",
  liino_cancel: "演唱姿态中止",
  mifu_s2: "追形二段",
  mifu_s3: "开天三段",
  mimino_cancel: "守备单元肃清",
  pickup: "场地掉落物",
  plunge: "特殊领域下落",
  purrchena_guard: "立盾庇护",
  purrchena_headbutt: "立盾头槌",
  rossi_combo_p2: "燎影二段",
  si_ink_close: "笔意收笔",
  si_ink_open: "笔意起墨",
  ult_p2: "二段终结技",
  zhuang_fangyi_ult: "天理合真",
};

export function formatBadgeLabel(badgeKey: string): string {
  return BADGE_KEY_LABELS[badgeKey] ?? formatUnknownKeyFallback(badgeKey);
}

export function formatFollowUpWindowLabel(
  windowKey: string,
  operatorId?: string,
  variantKey?: string,
): string {
  if (variantKey && FOLLOWUP_WINDOW_LABELS[variantKey]) {
    return FOLLOWUP_WINDOW_LABELS[variantKey];
  }
  const op = operatorId ? getCombatOperator(operatorId) : undefined;
  if (windowKey === "battle") {
    return op?.skills.battle.name ?? "战技派生";
  }
  if (windowKey === "combo") {
    return op?.skills.combo.name ?? "连携派生";
  }
  if (windowKey === "ult" || windowKey === "ultimate") {
    return op?.skills.ultimate.name ?? "终结派生";
  }
  return (
    FOLLOWUP_WINDOW_LABELS[windowKey] ??
    BADGE_KEY_LABELS[windowKey] ??
    formatUnknownKeyFallback(windowKey)
  );
}

export function formatBadgeValue(badge: HudBadgeSpec): string {
  switch (badge.badgeKey) {
    case "arcane_ult_p2":
      return "可放";
    case "camille_hunt":
      return "0耗可放";
    case "last_rite_infusion":
      return "待发";
    case "lifeng_link":
      return "强化";
    case "liino_sing":
      return "驻唱";
    case "yvonne_instant_heavy":
      return "就绪";
    case "originium_crystal":
      return badge.value != null
        ? `+${Math.round(badge.value * 100)}%易伤`
        : "+20%易伤";
    case "avywenna_spears":
      return `${badge.stacks ?? 0}支`;
    case "da_pan_prep":
      return `${badge.stacks ?? 0}次`;
    case "kay_weapons":
      return `持${badge.stacks ?? 0}/热${badge.secondaryStacks ?? 0}`;
    case "typhoeus_arrows":
      return `${badge.stacks ?? 0}矢/${badge.secondaryStacks ?? 0}启`;
    case "laevatain_twilight":
    case "liino_high_song":
    case "fluorite_bomb":
    case "mifu_s2":
    case "mifu_s3":
    case "mimino_unit":
    case "rossi_combo_p2":
    case "si_ink_pool":
    case "si_ink_soul":
    case "water_field":
    case "yvonne_rapid":
    case "zhuang_fangyi_ult":
      return badge.remainSec != null ? `${badge.remainSec.toFixed(1)}s` : "";
    default:
      if (badge.stacks != null && badge.maxStacks != null) {
        return `${badge.stacks}/${badge.maxStacks}`;
      }
      if (badge.stacks != null) {
        return `${badge.stacks}层`;
      }
      if (badge.remainSec != null) {
        return `${badge.remainSec.toFixed(1)}s`;
      }
      return "";
  }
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

interface HitKeySpec {
  label: string;
  skillSlot?: SkillSlotKey;
  subSuffix?: string;
}

const HIT_KEY_SPECS: Record<string, HitKeySpec> = {
  attack_chain: { label: "普攻连段" },
  attack_final_strike: { label: "普攻重击" },
  attack_finisher: { label: "处决" },
  battle: { label: "战技", skillSlot: "battle" },
  combo: { label: "连携技", skillSlot: "combo" },
  ultimate: { label: "终结技", skillSlot: "ultimate" },
  plunge: { label: "下落攻击" },
  interrupt: { label: "打断蓄力失衡" },
  pool_natural_settle: { label: "真伤池自然结算" },
  si_ink_close_settle: { label: "收笔真伤结算" },
  si_ink_overwrite_settle: { label: "笔意覆写结算" },
  suit_heavy_shockwave: { label: "重装震击" },
  wpn_valiant_followup: { label: "骁勇追击" },
  reaction_burning: { label: "燃烧反应" },
  reaction_burning_tick: { label: "燃烧持续伤害" },
  reaction_conduct: { label: "导电反应" },
  reaction_corrupt: { label: "腐蚀反应" },
  reaction_crush: { label: "猛击反应" },
  reaction_fracture: { label: "碎甲反应" },
  reaction_lift_knockdown: { label: "击飞或倒地" },
  reaction_frozen: { label: "冻结反应" },
  reaction_shatter: { label: "碎冰反应" },
  reaction_spell_burst: { label: "法术爆发" },
  arcane_combo_collapse: { label: "应龙四式 坍缩", skillSlot: "combo", subSuffix: "坍缩" },
  arcane_combo_pull: { label: "应龙四式 牵引", skillSlot: "combo", subSuffix: "牵引" },
  arcane_detonate: { label: "摧玉网格 引爆囹圄", skillSlot: "battle", subSuffix: "引爆囹圄" },
  arcane_prison_laser: { label: "应龙四式 囹圄激光", skillSlot: "combo", subSuffix: "囹圄激光" },
  arcane_ult_cluster: { label: "破晦阵 集束打击", skillSlot: "ultimate", subSuffix: "集束打击" },
  arcane_ult_p2: { label: "破晦诀明" },
  arclight_battle_followup: { label: "战技 追斩", skillSlot: "battle", subSuffix: "追斩" },
  arclight_ult_hit1: { label: "终结技 初击", skillSlot: "ultimate", subSuffix: "初击" },
  arclight_ult_hit2: { label: "终结技 终击", skillSlot: "ultimate", subSuffix: "终击" },
  ardelia_combo_corrupt: { label: "连携技 腐蚀", skillSlot: "combo", subSuffix: "腐蚀" },
  argent_flow_benting: { label: "奔霆" },
  argent_flow_ult_crush: { label: "终结技 猛击", skillSlot: "ultimate", subSuffix: "猛击" },
  argent_flow_ult_dash: { label: "终结技 澄锋", skillSlot: "ultimate", subSuffix: "澄锋" },
  argent_flow_yinlei_crush: { label: "殷雷 猛击引爆" },
  avywenna_lance: { label: "战技 召回雷枪", skillSlot: "battle", subSuffix: "召回雷枪" },
  avywenna_strong_lance: { label: "战技 召回强雷枪", skillSlot: "battle", subSuffix: "召回强雷枪" },
  camille_bat_burst: { label: "战技 血翼爆发", skillSlot: "battle", subSuffix: "血翼爆发" },
  camille_hunt: { label: "追猎" },
  catcher_defense: { label: "多重战备 防御追伤" },
  catcher_wave: { label: "终结技 冲击波", skillSlot: "ultimate", subSuffix: "冲击波" },
  chen_qianyu_ult_final: { label: "终结技 终斩", skillSlot: "ultimate", subSuffix: "终斩" },
  chen_qianyu_ult_flurry: { label: "终结技 剑舞", skillSlot: "ultimate", subSuffix: "剑舞" },
  endministrator_crystal_shatter: { label: "源石结晶碎裂", skillSlot: "combo", subSuffix: "源石结晶" },
  fluorite_battle_attach: { label: "战技 挂载", skillSlot: "battle", subSuffix: "挂载" },
  fluorite_battle_explode: { label: "战技 起爆", skillSlot: "battle", subSuffix: "起爆" },
  fluorite_battle_replace: { label: "战技 替换引爆", skillSlot: "battle", subSuffix: "替换引爆" },
  laevatain_battle_finisher: { label: "战技 追加攻击", skillSlot: "battle", subSuffix: "追加攻击" },
  laevatain_battle_molten: { label: "战技 满熔火", skillSlot: "battle", subSuffix: "满熔火" },
  laevatain_battle_ult: { label: "战技 强化", skillSlot: "battle", subSuffix: "强化" },
  laevatain_pulse: { label: "战技 熔火喷发", skillSlot: "battle", subSuffix: "熔火喷发" },
  last_rite_battle_mirage: { label: "战技 幻影追击", skillSlot: "battle", subSuffix: "幻影追击" },
  last_rite_spike: { label: "连携技 冰刺", skillSlot: "combo", subSuffix: "冰刺" },
  last_rite_ult_slash_1: { label: "终结技 第1斩", skillSlot: "ultimate", subSuffix: "第1斩" },
  last_rite_ult_slash_2: { label: "终结技 第2斩", skillSlot: "ultimate", subSuffix: "第2斩" },
  last_rite_ult_slash_3: { label: "终结技 第3斩", skillSlot: "ultimate", subSuffix: "第3斩" },
  lifeng_knockdown: { label: "伏魔 倒地追伤" },
  lifeng_knockdown_bonus: { label: "伏魔 强化追伤" },
  lifeng_link: { label: "终结技 连击追击", skillSlot: "ultimate", subSuffix: "连击追击" },
  lifeng_swing: { label: "战技 挥击", skillSlot: "battle", subSuffix: "挥击" },
  lifeng_thrust: { label: "连携技 突刺", skillSlot: "combo", subSuffix: "突刺" },
  liino_fireworks: { label: "终结技 终幕礼花", skillSlot: "ultimate", subSuffix: "终幕礼花" },
  liino_high_note: { label: "终结技 高歌音浪", skillSlot: "ultimate", subSuffix: "高歌音浪" },
  liino_song_attack: { label: "战技 音符攻击", skillSlot: "battle", subSuffix: "音符攻击" },
  liino_ult_finale: { label: "终结技 终幕", skillSlot: "ultimate", subSuffix: "终幕" },
  mifu_s1: { label: "清波三艺 断云", skillSlot: "battle", subSuffix: "断云" },
  mifu_s2: { label: "清波三艺 追形", skillSlot: "battle", subSuffix: "追形" },
  mifu_s3: { label: "清波三艺 开天", skillSlot: "battle", subSuffix: "开天" },
  mifu_ult_dash: { label: "终结技 冲刺", skillSlot: "ultimate", subSuffix: "冲刺" },
  mifu_ult_slam: { label: "终结技 砸地", skillSlot: "ultimate", subSuffix: "砸地" },
  mimino_armed: { label: "强化守备单元爆破", skillSlot: "battle", subSuffix: "强化爆破" },
  mimino_cancel: { label: "区域肃清", skillSlot: "battle", subSuffix: "区域肃清" },
  mimino_deploy: { label: "区域标记", skillSlot: "battle", subSuffix: "区域标记" },
  pogranichnik_oath_final: { label: "终结技 旗队决胜", skillSlot: "ultimate", subSuffix: "旗队决胜" },
  pogranichnik_oath_hit: { label: "终结技 旗队协击", skillSlot: "ultimate", subSuffix: "旗队协击" },
  pogranichnik_slash: { label: "战技 斩击", skillSlot: "battle", subSuffix: "斩击" },
  pogranichnik_ult_oath: { label: "终结技 铁誓", skillSlot: "ultimate", subSuffix: "铁誓" },
  purrchena_headbutt: { label: "离我的朋友远点！" },
  rossi_battle_wolf: { label: "战技 狼之珀", skillSlot: "battle", subSuffix: "狼之珀" },
  rossi_bleed: { label: "斫痕 流血" },
  rossi_boil: { label: "沸血 暴击追伤" },
  rossi_combo_p2: { label: "燎影时刻 二段", skillSlot: "combo", subSuffix: "二段" },
  rossi_ult_finale: { label: "沸血终爆" },
  rossi_ult_followup: { label: "沸血追击" },
  si_ult_final: { label: "终结技 终击", skillSlot: "ultimate", subSuffix: "终击" },
  si_ult_stroke: { label: "终结技 挥毫", skillSlot: "ultimate", subSuffix: "挥毫" },
  snowshine_blizzard: { label: "终结技 寒霜持续", skillSlot: "ultimate", subSuffix: "寒霜持续" },
  tangtang_plunge_tornado: { label: "呼风水龙卷", skillSlot: "battle", subSuffix: "呼风水龙卷" },
  tangtang_tornado: { label: "战技 水龙卷", skillSlot: "battle", subSuffix: "水龙卷" },
  tangtang_ult_field: { label: "终结技 古老图形", skillSlot: "ultimate", subSuffix: "古老图形" },
  tangtang_ult_plunge_wave: { label: "终结技 强化巨浪", skillSlot: "ultimate", subSuffix: "强化巨浪" },
  tangtang_ult_wave: { label: "终结技 巨浪", skillSlot: "ultimate", subSuffix: "巨浪" },
  typhoeus_battle_aerial: { label: "战技 空射", skillSlot: "battle", subSuffix: "空射" },
  typhoeus_battle_fifth: { label: "战技 终矢", skillSlot: "battle", subSuffix: "终矢" },
  typhoeus_battle_takeoff: { label: "战技 腾跃", skillSlot: "battle", subSuffix: "腾跃" },
  typhoeus_field: { label: "连携技 荆棘箭阵", skillSlot: "combo", subSuffix: "荆棘箭阵" },
  typhoeus_ult_rain: { label: "终结技 箭雨", skillSlot: "ultimate", subSuffix: "箭雨" },
  wulfgard_battle_consume: { label: "战技 追加射击", skillSlot: "battle", subSuffix: "追加射击" },
  yvonne_battle_freeze: { label: "战技 爆破", skillSlot: "battle", subSuffix: "爆破" },
  yvonne_combo_boom: { label: "连携技 自爆", skillSlot: "combo", subSuffix: "自爆" },
  yvonne_combo_tick: { label: "连携技 脉冲", skillSlot: "combo", subSuffix: "脉冲" },
  yvonne_ult_finisher: { label: "终结技 重击", skillSlot: "ultimate", subSuffix: "重击" },
  yvonne_ult_frozen: { label: "终结技 冻结追伤", skillSlot: "ultimate", subSuffix: "冻结追伤" },
  yvonne_ult_volley: { label: "终结技 连射", skillSlot: "ultimate", subSuffix: "连射" },
  zhuang_fangyi_battle_free: { label: "战技 免费", skillSlot: "battle", subSuffix: "免费" },
  zhuang_fangyi_battle_sword: { label: "战技 青霆剑", skillSlot: "battle", subSuffix: "青霆剑" },
  zhuang_fangyi_battle_ult: { label: "战技 天理合真", skillSlot: "battle", subSuffix: "天理合真" },
};

export const HIT_KEY_LABELS: Record<string, string> = Object.fromEntries(
  Object.entries(HIT_KEY_SPECS).map(([k, v]) => [k, v.label]),
);

export function formatHitKey(hitKey: string, operatorId?: string): string {
  const spec = HIT_KEY_SPECS[hitKey];
  if (spec) {
    if (spec.skillSlot && operatorId) {
      const op = getCombatOperator(operatorId);
      if (op) {
        const base = op.skills[spec.skillSlot].name;
        return spec.subSuffix ? `${base} ${spec.subSuffix}` : base;
      }
    }
    return spec.label;
  }
  return formatUnknownKeyFallback(hitKey);
}

export const GEAR_STAT_LABELS: Record<string, string> = {
  wpn_base_atk: "武器基础攻击力",
  equip_base_def: "装备基础防御力",
  attr_str: "力量",
  attr_agi: "敏捷",
  attr_wisd: "智识",
  attr_will: "意志",
  pct_str: "力量百分比加成",
  pct_agi: "敏捷百分比加成",
  pct_wisd: "智识百分比加成",
  pct_will: "意志百分比加成",
  atk_pct: "常驻攻击力加成",
  atk_flat: "固定攻击力",
  hp_flat: "最大生命值",
  hp_pct: "最大生命值加成",
  crit_rate: "暴击率",
  ult_charge: "终结技充能效率",
  arts_intensity: "源石技艺强度",
  combo_cd: "连携技冷却缩减",
  poise_up: "失衡效率加成",
  heal_out: "治疗效率加成",
  dmg_red: "全类型伤害减免",
  phys_dmg: "物理伤害加成",
  fire_dmg: "灼热伤害加成",
  pulse_dmg: "电磁伤害加成",
  cryst_dmg: "寒冷伤害加成",
  nat_dmg: "自然伤害加成",
  spell_dmg: "法术伤害加成",
  all_dmg: "全类型伤害加成",
  normal_atk_dmg: "普通攻击伤害加成",
  battle_skill_dmg: "战技伤害加成",
  combo_skill_dmg: "连携技伤害加成",
  ult_skill_dmg: "终结技伤害加成",
  all_skill_dmg: "全技能伤害加成",
  broken_dmg: "对失衡目标伤害加成",
};

const GEAR_ATTR_BY_KEY: Record<string, { attr: AttrKey; isPct: boolean }> = {
  attr_str: { attr: "str", isPct: false },
  attr_agi: { attr: "agi", isPct: false },
  attr_wisd: { attr: "wisd", isPct: false },
  attr_will: { attr: "will", isPct: false },
  pct_str: { attr: "str", isPct: true },
  pct_agi: { attr: "agi", isPct: true },
  pct_wisd: { attr: "wisd", isPct: true },
  pct_will: { attr: "will", isPct: true },
};

export function formatGearStatLabel(
  key: string,
  mainAttr?: AttrKey,
  subAttr?: AttrKey,
): string {
  const attrMeta = GEAR_ATTR_BY_KEY[key];
  if (attrMeta) {
    const zh = ATTR_KEY_LABELS[attrMeta.attr];
    if (attrMeta.isPct) {
      if (attrMeta.attr === mainAttr) return `${zh}加成 (主能力%)`;
      if (attrMeta.attr === subAttr) return `${zh}加成 (副能力%)`;
      return `${zh}百分比加成`;
    }
    if (attrMeta.attr === mainAttr) return `${zh} (主能力)`;
    if (attrMeta.attr === subAttr) return `${zh} (副能力)`;
    return zh;
  }
  return GEAR_STAT_LABELS[key] ?? formatUnknownKeyFallback(key);
}
