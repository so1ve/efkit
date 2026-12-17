import {
  COMBAT_CATALOG,
  ELEMENT_LABELS,
  type CombatCatalogOperator,
  type CombatElement,
  type CombatRole,
} from "./catalog";
import {
  pickEquipSetForSuit,
  recommendGearForRole,
  resolveMainControlOp,
  resolvePrimaryCarryLoadout,
  type CombatPlannerState,
} from "./loadout";
import {
  computeOperatorPanelStats,
  type OperatorCombatLoadout,
  type OperatorPanelStats,
} from "./panel";

export interface SynergyEdge {
  from: string;
  to: string;
  via: string;
}

export interface OffMetaBuildPrediction {
  id: string;
  operatorName: string;
  title: string;
  badge: string;
  active: boolean;
  summary: string;
  actionLabel?: string;
  applyPatch: (squad: CombatPlannerState["squad"]) => CombatPlannerState["squad"];
}

export interface SynergyConflictItem {
  title: string;
  detail: string;
}

export interface SynergyDimensionScore {
  label: string;
  score: number;
  max: number;
}

export interface SynergySimulationSnapshot {
  durationSeconds: number;
  spConsumedTotal: number;
  spRecoveredTotal: number;
  attackCastsTotal: number;
  skillCastsTotal: number;
  comboCastsByOp: Record<string, number>;
  ultReadyTimeByOp: Record<string, number | null>;
}

export interface SquadSynergyReport {
  edges: SynergyEdge[];
  unmetTriggers: Array<{ operatorName: string; reason: string }>;
  conflicts: SynergyConflictItem[];
  dimensionScores: SynergyDimensionScore[];
  closedLoopScore: number;
  loopSummary: string;
  predictions: OffMetaBuildPrediction[];
}

interface SquadEmissionContext {
  activeLoadouts: OperatorCombatLoadout[];
  squadNames: string[];
  mainControlName: string;
  slot1Name: string;
  slot1Op: CombatCatalogOperator | undefined;
  statsMap: Map<string, OperatorPanelStats>;
  emitsByOp: Map<string, Set<string>>;
  activeBattleInflicts: Map<string, CombatElement>;
  fireAppliers: number;
  crystAppliers: number;
  pulseAppliers: number;
  natAppliers: number;
  noguardAppliers: number;
  hasJueWillCopy: boolean;
  hasCrossElemReaction: boolean;
  countEmit: (tag: string) => number;
}

function collectSquadEmissions(
  activeLoadouts: OperatorCombatLoadout[],
  preferredMainControlOp?: string
): SquadEmissionContext {
  const squadNames = activeLoadouts.map((s) => s.operatorName);
  const mainControlName = resolveMainControlOp(
    activeLoadouts,
    preferredMainControlOp
  );
  const slot1Name = activeLoadouts[0]?.operatorName ?? "";
  const slot1Op = COMBAT_CATALOG.operators[slot1Name];

  const statsMap = new Map<string, OperatorPanelStats>();
  for (const l of activeLoadouts) {
    const st = computeOperatorPanelStats(l, activeLoadouts);
    if (st) statsMap.set(l.operatorName, st);
  }

  const emitsByOp = new Map<string, Set<string>>();
  const activeBattleInflicts = new Map<string, CombatElement>();

  for (const l of activeLoadouts) {
    const op = COMBAT_CATALOG.operators[l.operatorName];
    if (!op) continue;
    const emits = new Set<string>();
    const isDriver =
      l.operatorName === mainControlName ||
      l.operatorName === "莱万汀" ||
      l.operatorName === "伊冯";
    if (isDriver) {
      emits.add("lastcombo");
      emits.add("poiseknot");
    }

    const allTags = new Set([
      ...op.skills.battle.tags,
      ...op.skills.combo.tags,
      ...op.skills.ultimate.tags,
    ]);

    for (const tag of allTags) {
      if (op.name === "诀" && statsMap.get("诀")?.activeStance === "阵诀 意") {
        if (tag === "naturalinflict" || tag === "corrupt") continue;
      }
      emits.add(tag);
      if (["airborne", "knockdown"].includes(tag) || tag === "noguard") {
        emits.add("noguard");
        emits.add("physicalstatus");
      }
      if (["crush", "fracture"].includes(tag)) {
        emits.add("physicalstatus");
        emits.add("consume_noguard");
      }
      if (tag === "fireinflict") emits.add("spellinflict");
      if (tag === "pulseinflict") emits.add("spellinflict");
      if (tag === "crystinflict") emits.add("spellinflict");
      if (tag === "naturalinflict") emits.add("spellinflict");
      if (tag.endsWith("burst")) emits.add("spellburst");
      if (["burning", "conduct", "frozen", "corrupt"].includes(tag)) {
        emits.add("spellstatus");
      }
    }

    if (op.name === "诀") {
      const isWill = statsMap.get("诀")?.activeStance === "阵诀 意";
      if (isWill) {
        emits.add("jue_copy_inflict");
        emits.add("spellvul");
      } else {
        emits.add("naturalinflict");
        emits.add("spellinflict");
        emits.add("corrupt");
        emits.add("spellstatus");
        activeBattleInflicts.set("诀", "Natural");
      }
    } else if (op.name === "祀") {
      const s1Fire = slot1Op?.element === "Fire";
      emits.add(s1Fire ? "fireinflict" : "crystinflict");
      emits.add("spellinflict");
      emits.add("immobilize");
      activeBattleInflicts.set("祀", s1Fire ? "Fire" : "Cryst");
    } else if (op.skills.battle.tags.includes("fireinflict")) {
      activeBattleInflicts.set(op.name, "Fire");
    } else if (op.skills.battle.tags.includes("crystinflict")) {
      activeBattleInflicts.set(op.name, "Cryst");
    } else if (op.skills.battle.tags.includes("pulseinflict")) {
      activeBattleInflicts.set(op.name, "Pulse");
    } else if (op.skills.battle.tags.includes("naturalinflict")) {
      activeBattleInflicts.set(op.name, "Natural");
    }

    if (op.name === "莱万汀") {
      emits.add("fireinflict");
      emits.add("burning");
      emits.add("spellstatus");
      emits.add("fire_consumed");
    }
    if (op.name === "别礼") {
      emits.add("crystinflict");
      emits.add("spellinflict");
      emits.add("cryst_consumed");
    }
    if (op.name === "伊冯" || op.name === "阿列什") {
      emits.add("cryst_consumed");
      emits.add("frozen");
      emits.add("spellstatus");
    }
    if (op.name === "庄方宜") {
      emits.add("pulse_consumed");
      emits.add("conduct");
      emits.add("spellstatus");
    }
    if (op.name === "明河") {
      emits.add("noguard");
      emits.add("physicalstatus");
      emits.add("pulseinflict");
      emits.add("spellinflict");
      emits.add("pulse_consumed");
      emits.add("conduct");
      emits.add("spellstatus");
      emits.add("crush");
      emits.add("consume_noguard");
      activeBattleInflicts.set("明河", "Pulse");
    }
    if (op.name === "洛茜") {
      emits.add("noguard");
      emits.add("physicalstatus");
      emits.add("airborne");
      emits.add("fireinflict");
      emits.add("spellinflict");
      emits.add("fire_consumed");
      emits.add("cryst_consumed");
    }
    emitsByOp.set(op.name, emits);
  }

  const countEmit = (tag: string) =>
    activeLoadouts.filter((l) => {
      const e = emitsByOp.get(l.operatorName);
      return e?.has(tag) || (tag.endsWith("inflict") && e?.has("jue_copy_inflict"));
    }).length;

  const fireAppliers = activeLoadouts.filter((l) =>
    emitsByOp.get(l.operatorName)?.has("fireinflict")
  ).length;
  const crystAppliers = activeLoadouts.filter((l) =>
    emitsByOp.get(l.operatorName)?.has("crystinflict")
  ).length;
  const pulseAppliers = activeLoadouts.filter((l) =>
    emitsByOp.get(l.operatorName)?.has("pulseinflict")
  ).length;
  const natAppliers = activeLoadouts.filter((l) =>
    emitsByOp.get(l.operatorName)?.has("naturalinflict")
  ).length;
  const noguardAppliers = activeLoadouts.filter((l) =>
    emitsByOp.get(l.operatorName)?.has("noguard")
  ).length;
  const hasJueWillCopy =
    squadNames.includes("诀") && statsMap.get("诀")?.activeStance === "阵诀 意";
  const hasCrossElemReaction = new Set(activeBattleInflicts.values()).size >= 2;

  return {
    activeLoadouts,
    squadNames,
    mainControlName,
    slot1Name,
    slot1Op,
    statsMap,
    emitsByOp,
    activeBattleInflicts,
    fireAppliers,
    crystAppliers,
    pulseAppliers,
    natAppliers,
    noguardAppliers,
    hasJueWillCopy,
    hasCrossElemReaction,
    countEmit,
  };
}

function matchComboTriggerEdge(
  ctx: SquadEmissionContext,
  targetOp: CombatCatalogOperator,
  sourceName: string,
  srcEmits: Set<string>
): string | null {
  const {
    squadNames,
    mainControlName,
    statsMap,
    fireAppliers,
    crystAppliers,
    pulseAppliers,
    natAppliers,
    noguardAppliers,
    hasJueWillCopy,
    hasCrossElemReaction,
    countEmit,
  } = ctx;
  const nm = targetOp.name;

  if (nm === "管理员") {
    return sourceName !== nm ? "友方连携伤害 → 触发锁闭序列挂源石结晶" : null;
  }
  if (nm === "小刻") {
    if (srcEmits.has("naturalinflict")) {
      return "施加自然附着 → 触发小刻连携投武+强制自然爆发+回0.12格技力";
    }
    if (
      srcEmits.has("spellburst") ||
      (srcEmits.has("jue_copy_inflict") &&
        fireAppliers + crystAppliers + pulseAppliers + natAppliers >= 1) ||
      (srcEmits.has("crystinflict") && crystAppliers >= 2) ||
      (srcEmits.has("fireinflict") && fireAppliers >= 2) ||
      (srcEmits.has("pulseinflict") && pulseAppliers >= 2)
    ) {
      return "同色叠层法术爆发 → 触发小刻连携投武+回0.12格技力";
    }
    return null;
  }
  if (nm === "提弗洛斯") {
    return srcEmits.has("naturalburst") || srcEmits.has("naturalinflict")
      ? "自然附着/自然爆发 → 叠满8点启示触发野棘丛生转4猎矢"
      : null;
  }
  if (nm === "诀") {
    const stance = statsMap.get("诀")?.activeStance ?? "阵诀 意";
    if (stance === "阵诀 意") {
      return sourceName !== "诀" && srcEmits.has("spellinflict")
        ? "队友法术附着 → 触发阵诀 意连携拉球聚怪+复制同色附着+双脆弱"
        : null;
    }
    if (srcEmits.has("naturalinflict")) {
      return "自然附着 → 触发阵诀 智连携挂囹圄待战技提前引爆";
    }
    if (
      srcEmits.has("spellinflict") &&
      (crystAppliers >= 2 || fireAppliers >= 2 || pulseAppliers >= 2)
    ) {
      return "2层异系法术附着 → 触发阵诀 智连携挂囹圄";
    }
    return null;
  }
  if (nm === "莱万汀") {
    if (
      srcEmits.has("burning") ||
      srcEmits.has("corrupt") ||
      (hasCrossElemReaction &&
        (srcEmits.has("fireinflict") || srcEmits.has("naturalinflict")))
    ) {
      return "燃烧/腐蚀状态 → 触发莱万汀沸腾连携叠熔火+回终结能量";
    }
    if (sourceName !== "莱万汀" && srcEmits.has("fireinflict")) {
      return "队友灼热附着 → 主控重击灼心吸收叠4熔火引爆燃烧触发沸腾";
    }
    return null;
  }
  if (nm === "洁尔佩塔") {
    return srcEmits.has("spellstatus") || hasCrossElemReaction
      ? "法术异常状态 → 触发洁尔佩塔连携重力聚怪+强制击飞破防"
      : null;
  }
  if (nm === "梨诺") {
    return srcEmits.has("spellstatus") ||
      hasCrossElemReaction ||
      srcEmits.has("cryst_consumed") ||
      srcEmits.has("pulse_consumed")
      ? "演唱期间法术异常施加/消耗 → 触发梨诺连携回20能量+战技返0.1格技力"
      : null;
  }
  if (nm === "庄方宜" || nm === "艾维文娜") {
    return sourceName !== nm &&
      (srcEmits.has("pulseinflict") ||
        srcEmits.has("conduct") ||
        (srcEmits.has("jue_copy_inflict") && pulseAppliers >= 1))
      ? `电磁附着/导电 + 主控重击 → 触发${nm}连携`
      : null;
  }
  if (nm === "弧光") {
    return srcEmits.has("conduct")
      ? "导电施加/消耗 → 触发弧光3秒短CD连携回0.1格技力"
      : null;
  }
  if (nm === "汤汤") {
    return (sourceName !== "汤汤" && srcEmits.has("crystinflict")) ||
      (srcEmits.has("jue_copy_inflict") && crystAppliers >= 1) ||
      srcEmits.has("spellburst")
      ? "寒冷附着/法术爆发 → 触发汤汤连携生涡流（战技返0.2~0.4格技力+法术脆弱）"
      : null;
  }
  if (nm === "伊冯") {
    return srcEmits.has("frozen") ||
      (sourceName !== "伊冯" && srcEmits.has("crystinflict"))
      ? "寒冷附着转冻结 + 主控/终结重击 → 触发伊冯速冻仔连携回20能量"
      : null;
  }
  if (nm === "埃特拉") {
    return srcEmits.has("frozen") ? "冻结状态 → 触发埃特拉碎冰破防连携" : null;
  }
  if (nm === "别礼") {
    const totalCrystSources = crystAppliers + (hasJueWillCopy ? 1 : 0);
    return sourceName !== "别礼" &&
      totalCrystSources >= 2 &&
      (srcEmits.has("crystinflict") || srcEmits.has("jue_copy_inflict"))
      ? "协同叠满3层寒冷附着 → 触发别礼噬冬连携（+85~100终结能量+低温症寒冷脆弱）"
      : null;
  }
  if (nm === "萤石") {
    return (srcEmits.has("crystinflict") && countEmit("crystinflict") >= 2) ||
      (srcEmits.has("naturalinflict") && countEmit("naturalinflict") >= 2)
      ? "叠满2层寒冷/自然附着 → 触发萤石连携回0.1格技力"
      : null;
  }
  if (nm === "陈千语" || nm === "明河") {
    return sourceName !== nm && srcEmits.has("noguard")
      ? `队友施加破防 → 触发${nm}连携`
      : null;
  }
  if (nm === "弭弗") {
    return sourceName !== nm && noguardAppliers >= 2 && srcEmits.has("noguard")
      ? "破防叠满3层 → 触发弭弗拳出无悔挂物理脆弱并解锁追形"
      : null;
  }
  if (nm === "大潘") {
    return sourceName !== nm && noguardAppliers >= 2 && srcEmits.has("noguard")
      ? "破防叠满4层 → 触发大潘加料！1.2倍强化猛击"
      : null;
  }
  if (nm === "骏卫") {
    return srcEmits.has("consume_noguard") && noguardAppliers >= 1
      ? "猛击/碎甲消耗破防 → 触发骏卫盈月邀击连携高额回技力"
      : null;
  }
  if (nm === "黎风") {
    return noguardAppliers >= 1 &&
      (srcEmits.has("physicalvul") || srcEmits.has("fracture"))
      ? "物理脆弱/碎甲 + 主控重击 → 触发黎风连携获连击增幅"
      : null;
  }
  if (nm === "洛茜") {
    return noguardAppliers >= 1 &&
      fireAppliers + crystAppliers + pulseAppliers + natAppliers >= 1 &&
      (srcEmits.has("noguard") || srcEmits.has("spellinflict"))
      ? "破防与法术附着同时存在 → 触发洛茜双段连携"
      : null;
  }
  if (nm === "卡缪") {
    return fireAppliers >= 1 &&
      (srcEmits.has("fire_consumed") ||
        (hasCrossElemReaction && srcEmits.has("spellinflict")))
      ? "灼热附着被消耗/吸收 → 触发卡缪锥心之棘连携回0.2格技力"
      : null;
  }
  if (nm === "祀") {
    const hasCrystConsumer =
      squadNames.includes("别礼") ||
      squadNames.includes("伊冯") ||
      squadNames.includes("阿列什") ||
      squadNames.includes("洛茜") ||
      (crystAppliers >= 1 && hasCrossElemReaction);
    const hasFireConsumer =
      squadNames.includes("莱万汀") ||
      squadNames.includes("洛茜") ||
      (fireAppliers >= 1 && hasCrossElemReaction);
    return sourceName !== "祀" &&
      ((hasCrystConsumer && srcEmits.has("cryst_consumed")) ||
        (hasFireConsumer && srcEmits.has("fire_consumed")) ||
        (hasCrossElemReaction &&
          (crystAppliers >= 1 || fireAppliers >= 1) &&
          srcEmits.has("spellinflict")))
      ? "寒冷/灼热附着被消耗或吸收 → 触发祀成竹在胸750%墨龙连携"
      : null;
  }
  if (nm === "阿列什") {
    return srcEmits.has("cryst_consumed") ||
      srcEmits.has("pulse_consumed") ||
      squadNames.includes("管理员")
      ? "法术异常/源石结晶消耗 → 触发阿列什垂钓连携回技力"
      : null;
  }
  if (nm === "米米诺") {
    return sourceName !== "米米诺" &&
      (srcEmits.has("airborne") ||
        srcEmits.has("knockdown") ||
        srcEmits.has("frozen") ||
        srcEmits.has("immobilize"))
      ? "击飞/倒地/冻结/定身控制 → 触发米米诺连携强化引爆守备单元"
      : null;
  }
  if (nm === "赛希") {
    return sourceName === mainControlName
      ? `主控（${mainControlName}）2次重击耗尽晶体 → 触发赛希压力测试挂寒冷附着`
      : null;
  }
  if (nm === "佩丽卡") {
    return sourceName === mainControlName
      ? `主控（${mainControlName}）重击 → 触发佩丽卡闪链强制导电`
      : null;
  }
  if (nm === "艾尔黛拉") {
    return sourceName === mainControlName
      ? `主控（${mainControlName}）对无附着/无破防目标重击 → 触发火山云强制腐蚀`
      : null;
  }
  if (nm === "狼卫" || nm === "安塔尔") {
    return sourceName !== nm &&
      (srcEmits.has("spellinflict") ||
        (nm === "安塔尔" && srcEmits.has("physicalstatus")))
      ? `队友附着/异常 → 触发${nm}连携`
      : null;
  }
  if (nm === "秋栗") {
    return sourceName === mainControlName
      ? `主控（${mainControlName}）打出失衡节点 → 触发秋栗连携回技力`
      : null;
  }
  if (["余烬", "昼雪", "卡契尔", "噗切娜"].includes(nm)) {
    return sourceName === mainControlName
      ? `主控（${mainControlName}）受击/高压环境 → 触发${nm}援护连携`
      : null;
  }
  return null;
}

function diagnoseSquadConflicts(ctx: SquadEmissionContext): SynergyConflictItem[] {
  const {
    squadNames,
    slot1Name,
    slot1Op,
    statsMap,
    activeBattleInflicts,
    crystAppliers,
    noguardAppliers,
    hasJueWillCopy,
  } = ctx;
  const conflicts: SynergyConflictItem[] = [];

  if (
    squadNames.includes("祀") &&
    squadNames.includes("莱万汀") &&
    slot1Op?.element !== "Fire"
  ) {
    conflicts.push({
      title: "01号位非灼热干员（祀战技未转为灼热附着）",
      detail: `当前 01 号位为「${slot1Name}」（${
        slot1Op ? ELEMENT_LABELS[slot1Op.element] : ""
      }），祀的战技「河山共影」将默认施加寒冷附着而非灼热附着，会与莱万汀所需的火附着互冲成冻结/融毁，导致莱万汀无法灼心吸火叠 4 层熔火。建议将莱万汀或灼热队友移至 01 号位（无需改变实战主控）。`,
    });
  }

  if (
    squadNames.includes("别礼") &&
    squadNames.includes("诀") &&
    statsMap.get("诀")?.activeStance === "阵诀 智"
  ) {
    conflicts.push({
      title: "别礼冰队携带了「阵诀 智」形态的诀（异色腐蚀冲层）",
      detail:
        "别礼连携「噬冬」刚需叠满 3 层及以上纯寒冷附着才能触发并获取 85~100 终结能量；智诀高频施放自然战技会把寒冷附着转化为腐蚀清空层数。非智诀主C队请将诀切为「阵诀 意」（意志 > 智识）后台复制寒冷附着辅助。",
    });
  }

  if (squadNames.includes("别礼")) {
    const offElemPolluters = [...activeBattleInflicts.entries()].filter(
      ([nm, el]) => el !== "Cryst" && nm !== "诀"
    );
    if (offElemPolluters.length > 0) {
      conflicts.push({
        title: "异色法术附着干扰别礼 3 层寒冷叠层",
        detail: `队伍中「${offElemPolluters
          .map(([n]) => n)
          .join("、")}」的战技会施加非寒冷附着触发异色异常，清空正在累积的寒冷附着层数，拖慢别礼噬冬与 240 能量终结技回转。`,
      });
    }
    const totalCryst = crystAppliers + (hasJueWillCopy ? 1 : 0);
    if (totalCryst < 2) {
      conflicts.push({
        title: "寒冷附着源不足（别礼单挂冰难以速叠 3 层）",
        detail:
          "别礼自身仅能通过战技灌注+重击幻影缓慢单挂寒冷，建议搭配汤汤、祀或阵诀 意诀快速叠满 3~4 层寒冷附着。",
      });
    }
  }

  if (squadNames.includes("伊冯") && noguardAppliers >= 2) {
    conflicts.push({
      title: "高频物理异常容易提前「碎冰」打断伊冯冻结重击与大招加成",
      detail:
        "伊冯连携「速冻仔」需主控重击命中处于冻结状态的敌人，且终结技「冷冻射手」命中冻结目标额外+600%倍率；过多物理破防技能会触发碎冰提前消耗冻结状态。",
    });
  }

  return conflicts;
}

function buildOffMetaPredictions(
  ctx: SquadEmissionContext
): OffMetaBuildPrediction[] {
  const { activeLoadouts, mainControlName, slot1Name, slot1Op, statsMap, noguardAppliers } =
    ctx;
  const predictions: OffMetaBuildPrediction[] = [];
  const names = new Set(activeLoadouts.map((s) => s.operatorName));

  if (names.has("祀")) {
    if (names.has("莱万汀") && slot1Op?.element !== "Fire") {
      predictions.push({
        id: "jsspsi-slot01-fire-fix",
        operatorName: "祀",
        title: "祀 × 01号位火系联动修正：将灼热干员移至 01 号位",
        badge: "关键站位联动",
        active: false,
        actionLabel: "一键将莱万汀移至 01 号位",
        summary:
          "祀的战技「河山共影」仅在 01 号位为灼热属性干员时才会变为施加【灼热附着】，且天赋「代理人的眷顾」在开大后会使 01 号位干员连携冷却 -20s。将莱万汀移至 01 号位即可同时激活祀战技挂火与刷新沸腾连携（实战仍可自由选择任意干员主控）！",
        applyPatch: (prev) => {
          const next = [...prev] as CombatPlannerState["squad"];
          const fireIdx = next.findIndex(
            (s) =>
              s.operatorName === "莱万汀" ||
              COMBAT_CATALOG.operators[s.operatorName]?.element === "Fire"
          );
          if (fireIdx > 0) {
            const tmp = next[0];
            next[0] = next[fireIdx];
            next[fireIdx] = tmp;
          }
          return next;
        },
      });
    } else if (!names.has("莱万汀")) {
      const jsspsiInSlot1 = slot1Name === "祀";
      const carryName = resolvePrimaryCarryLoadout(activeLoadouts).operatorName;
      predictions.push({
        id: "jsspsi-slot01-cd-choice",
        operatorName: "祀",
        title: jsspsiInSlot1
          ? "祀站 01 号位：终结技自减 20s 冷却实现「双墨龙 750% 连携」（实战主控可设为主C）"
          : `当前 01 号位为「${slot1Name}」：祀终结技将定向刷新「${slot1Name}」20s 连携冷却`,
        badge: "01号位减CD联动",
        active: true,
        actionLabel: jsspsiInSlot1
          ? `改将 ${carryName} 移至 01 号位`
          : "改将 祀 移至 01 号位打双墨龙",
        summary: jsspsiInSlot1
          ? `B站/NGA「祀别汤诀」主流进阶站位：将祀放在 01 号位（主控仍设为 ${mainControlName}），祀开启终结技「谁都不许扫兴」后自身「成竹在胸」连携立刻 -20s 冷却完毕，配合专武「玉中身」开大后下个连携 +70% 增伤，可在爆发窗内连喷两次 750% 倍率墨龙！`
          : `祀天赋「代理人的眷顾」在施放终结技后会使 01 号位（${slot1Name}）连携冷却 -20s；若想让祀吃满专武「玉中身」在爆发窗连喷双墨龙，也可将祀移至 01 号位并保持 ${mainControlName} 为实战主控。`,
        applyPatch: (prev) => {
          const next = [...prev] as CombatPlannerState["squad"];
          const targetSwapName = jsspsiInSlot1 ? carryName : "祀";
          const idx = next.findIndex((s) => s.operatorName === targetSwapName);
          if (idx > 0) {
            const tmp = next[0];
            next[0] = next[idx];
            next[idx] = tmp;
          }
          return next;
        },
      });
    }
  }

  const jueLoadout = activeLoadouts.find((s) => s.operatorName === "诀");
  if (jueLoadout) {
    const jueStats = statsMap.get("诀");
    const isWillMode = jueStats?.activeStance === "阵诀 意";
    const hasOtherMainCarry = activeLoadouts.some(
      (s) => s.operatorName !== "诀" && s.role === "main_dps"
    );
    predictions.push({
      id: "jue-dual-stance",
      operatorName: "诀",
      title: isWillMode
        ? "诀：当前为「阵诀 意」通用辅助（专武四二式肃阵 + 长息高意志，意志 > 智识）"
        : "诀：当前为「阵诀 智」输出形态（智识 ≥ 意志，仅推荐智诀主C或纯自然双核队）",
      badge:
        !isWillMode && hasOtherMainCarry && !names.has("提弗洛斯")
          ? "建议切回阵诀 意辅助"
          : "面板阈值形态切换",
      active: isWillMode || !hasOtherMainCarry || names.has("提弗洛斯"),
      actionLabel: isWillMode
        ? "切换为「阵诀 智」输出配装"
        : "切换为「阵诀 意」专武长息辅助配装",
      summary: isWillMode
        ? `当前面板 意志(${jueStats?.will}) > 智识(${jueStats?.wisd})：保留 6★ 专武「四二式 肃阵」46.4% 充能与 33.6% 敌方法术易伤，连携被任意法术附着触发后自动拉球聚怪并复制队友同色附着（绝不乱丢自然战技污染冰/火/电叠层），终结技叠加自然/寒冷双脆弱！`
        : `当前面板 智识(${jueStats?.wisd}) ≥ 意志(${jueStats?.will})：主打前台高频战技提前引爆囹圄（1000%倍率+返0.3格技力）与破晦阵强制 25s 腐蚀 + 1440% 破晦诀明；若在冰/火/电主C队做辅助，请一键切为「阵诀 意」避免自然附着冲层。`,
      applyPatch: (prev) =>
        prev.map((slot) => {
          if (slot.operatorName !== "诀") return slot;
          const nextRole: CombatRole = isWillMode ? "sub_dps" : "support";
          const rec = recommendGearForRole("诀", nextRole);
          return {
            ...slot,
            role: nextRole,
            weaponId: rec.weaponId,
            equipIds: rec.equipIds,
            battleRule: rec.battleRule,
          };
        }) as CombatPlannerState["squad"],
    });
  }

  const sweetLoadout = activeLoadouts.find((s) => s.operatorName === "小刻");
  if (sweetLoadout) {
    const isJetSubDps =
      sweetLoadout.weaponId === "wpn_lance_0011" &&
      statsMap.get("小刻")?.activeSuit?.id === "suit_fire_natr01";
    predictions.push({
      id: "xiaoke-jet-offmeta",
      operatorName: "小刻",
      title: "小刻 J.E.T. + 动火套 邪修副C流",
      badge: isJetSubDps ? "已启用邪修构筑" : "检测到高收益邪修潜力",
      active: isJetSubDps,
      summary:
        "小刻携带 6★ 长柄「J.E.T.」（主能力+132 / 攻击+39% / 战技+连携双独立法伤最高 +100.8%）与「动火用」3件套（源石技艺+30）：投满 3 把武器后施放 600% 倍率战技强制施加【燃烧】，同时点亮 J.E.T. 第二层法伤与动火套 +50% 自然伤害（10s），副C爆发直伤翻倍且不丢回技力功能！",
      applyPatch: (prev) =>
        prev.map((slot) => {
          if (slot.operatorName !== "小刻") return slot;
          const rec = recommendGearForRole("小刻", "sub_dps");
          return {
            ...slot,
            role: "sub_dps",
            weaponId: rec.weaponId,
            equipIds: rec.equipIds,
            battleRule: "max_stack",
            ultRule: "align_burst",
          };
        }) as CombatPlannerState["squad"],
    });
  }

  if (names.has("小刻") && names.has("莱万汀")) {
    const sweetMaxStack = sweetLoadout?.battleRule === "max_stack";
    predictions.push({
      id: "laevat-xiaoke-burn-corrupt",
      operatorName: "莱万汀",
      title: "莱万汀 × 小刻 燃腐双核跨系互拐流",
      badge: sweetMaxStack ? "燃腐闭环已激活" : "跨系邪修联动预测",
      active: Boolean(sweetMaxStack),
      summary:
        "小刻满 3 层热切天性战技强制施加【燃烧】，直接触发莱万汀「沸腾」连携（540%倍率 + 叠熔火 + 回 25~35 终结能量）；同时自然与灼热交错触发【腐蚀】削减敌方全属性抗性。",
      applyPatch: (prev) =>
        prev.map((slot) => {
          if (slot.operatorName === "小刻") {
            const rec = recommendGearForRole("小刻", "sub_dps");
            return {
              ...slot,
              role: "sub_dps",
              weaponId: rec.weaponId,
              equipIds: rec.equipIds,
              battleRule: "max_stack",
            };
          }
          if (slot.operatorName === "莱万汀") {
            return { ...slot, role: "main_dps", battleRule: "max_stack" };
          }
          return slot;
        }) as CombatPlannerState["squad"],
    });
  }

  const liinoLoadout = activeLoadouts.find((s) => s.operatorName === "梨诺");
  if (liinoLoadout) {
    const has50Yinglong = activeLoadouts.some(
      (s) => statsMap.get(s.operatorName)?.activeSuit?.id === "suit_atk02"
    );
    predictions.push({
      id: "liino-toggle-battery-tech",
      operatorName: "梨诺",
      title: "梨诺 0.25格技力开关战技穿插充能 / 应龙速叠流",
      badge: has50Yinglong ? "应龙速叠已就绪" : "高频穿插细节手法",
      active: liinoLoadout.weaponId === "wpn_lance_0014",
      summary:
        "利用「姿态中止(0技力) → 闪耀焦点(0.25格技力)」在主控攻击间隙后台穿插开关：既能用 0.25 格技力颗粒度精准补满全队最后缺口的终结能量，又能叠满队友「50式应龙」3 层连携增伤与「曜夜的首演」4 层全队攻刃！",
      applyPatch: (prev) =>
        prev.map((slot) => {
          if (slot.operatorName !== "梨诺") return slot;
          return {
            ...slot,
            weaponId: "wpn_lance_0014",
            equipIds: pickEquipSetForSuit("suit_usp02", "will", "charge"),
          };
        }) as CombatPlannerState["squad"],
    });
  }

  const endminLoadout = activeLoadouts.find((s) => s.operatorName === "管理员");
  if (endminLoadout && noguardAppliers >= 1) {
    predictions.push({
      id: "endmin-crystal-shatter",
      operatorName: "管理员",
      title: "管理员「源石结晶」终结技 1400% 核爆轴",
      badge: "连携轴序优化",
      active: endminLoadout.ultRule === "align_burst",
      summary:
        "友方连携命中触发管理员「锁闭序列」挂【源石结晶】；爆发轴保留结晶并对齐碎甲与连击增幅，用 80 终结能量的「轰击序列」直接引爆结晶打出 800%+600% = 1400% 单发核爆！",
      applyPatch: (prev) =>
        prev.map((slot) =>
          slot.operatorName === "管理员"
            ? { ...slot, ultRule: "align_burst" }
            : slot
        ) as CombatPlannerState["squad"],
    });
  }

  return predictions;
}

export function analyzeSquadSynergy(
  squad: readonly OperatorCombatLoadout[],
  preferredMainControlOp?: string,
  simSnapshot?: SynergySimulationSnapshot
): SquadSynergyReport {
  const activeLoadouts = squad.filter(
    (s) => s.operatorName && COMBAT_CATALOG.operators[s.operatorName]
  );
  const ctx = collectSquadEmissions(activeLoadouts, preferredMainControlOp);
  const {
    squadNames,
    statsMap,
    emitsByOp,
    activeBattleInflicts,
    fireAppliers,
    crystAppliers,
    pulseAppliers,
    natAppliers,
    noguardAppliers,
  } = ctx;

  const edges: SynergyEdge[] = [];
  const unmetTriggers: Array<{ operatorName: string; reason: string }> = [];

  let structurallyTriggeredOps = 0;
  for (const targetLoadout of activeLoadouts) {
    const targetOp = COMBAT_CATALOG.operators[targetLoadout.operatorName];
    if (!targetOp) continue;
    let matched = false;
    for (const srcLoadout of activeLoadouts) {
      const srcEmits = emitsByOp.get(srcLoadout.operatorName);
      if (!srcEmits) continue;
      const reason = matchComboTriggerEdge(
        ctx,
        targetOp,
        srcLoadout.operatorName,
        srcEmits
      );
      if (reason && srcLoadout.operatorName !== targetOp.name) {
        edges.push({
          from: srcLoadout.operatorName,
          to: targetOp.name,
          via: reason,
        });
        matched = true;
      }
    }
    if (
      !matched &&
      targetOp.name === "诀" &&
      statsMap.get("诀")?.activeStance === "阵诀 智"
    ) {
      edges.push({
        from: "诀",
        to: "诀",
        via: "自身战技施加自然附着 → 自触发阵诀 智连携挂囹圄循环",
      });
      matched = true;
    }

    const simCombos = simSnapshot?.comboCastsByOp[targetOp.name];
    if (matched && (simCombos === undefined || simCombos > 0)) {
      structurallyTriggeredOps += 1;
    } else if (!matched) {
      const rawHint = (
        targetOp.skills.combo.triggerHint ||
        "当前队伍缺少该干员连携技所需的附着/破防/控制前置"
      )
        .replace(/\{count:0\}/g, "3")
        .replace(/\{[^{}]+\}/g, "");
      unmetTriggers.push({
        operatorName: targetOp.name,
        reason: rawHint,
      });
    } else if (simCombos === 0) {
      unmetTriggers.push({
        operatorName: targetOp.name,
        reason:
          "理论前置存在，但在当前单轮排轴内因技力竞争或附着被异色反应冲掉而 0 次触发连携",
      });
    }
  }

  const conflicts = diagnoseSquadConflicts(ctx);
  const distinctBattleElems = new Set(activeBattleInflicts.values());

  // 4-Dimension Honest Closed-Loop Score (0..100)
  const totalSimCombos = simSnapshot
    ? Object.values(simSnapshot.comboCastsByOp).reduce((a, b) => a + b, 0)
    : edges.length;
  const comboCoverageRatio =
    activeLoadouts.length > 0
      ? structurallyTriggeredOps / activeLoadouts.length
      : 0;
  const comboFreqBonus = Math.min(7, Math.floor(totalSimCombos * 1.1));
  const dimCombo = Math.min(
    35,
    Math.max(0, Math.round(comboCoverageRatio * 28 + comboFreqBonus))
  );

  let dimCoherence = 25 - conflicts.length * 10;
  if (
    distinctBattleElems.size >= 3 ||
    (noguardAppliers === 1 &&
      !squadNames.includes("洛茜") &&
      !squadNames.includes("洁尔佩塔") &&
      fireAppliers + crystAppliers + pulseAppliers + natAppliers >= 2)
  ) {
    dimCoherence -= 5;
  }
  if (unmetTriggers.length > 0) {
    dimCoherence -= unmetTriggers.length * 4;
  }
  dimCoherence = Math.max(0, Math.min(25, dimCoherence));

  let dimSp = 14;
  if (simSnapshot) {
    const dur = Math.max(1, simSnapshot.durationSeconds);
    const activeRecovery = Math.max(
      0,
      simSnapshot.spRecoveredTotal - dur * 8.5
    );
    const refundRatio =
      simSnapshot.spConsumedTotal > 0
        ? activeRecovery / simSnapshot.spConsumedTotal
        : 0;
    const deadAirPenalty =
      simSnapshot.attackCastsTotal > simSnapshot.skillCastsTotal * 1.25 ? 5 : 0;
    dimSp = Math.round(
      Math.max(
        3,
        Math.min(20, 8 + Math.min(12, refundRatio * 22) - deadAirPenalty)
      )
    );
  }

  let dimUlt = 15;
  if (simSnapshot) {
    const readyTimes = activeLoadouts
      .map((s) => simSnapshot.ultReadyTimeByOp[s.operatorName])
      .filter((v): v is number => v != null && v > 0);
    const unreadyCount = activeLoadouts.filter(
      (s) => simSnapshot.ultReadyTimeByOp[s.operatorName] == null
    ).length;
    if (unreadyCount > 0) {
      dimUlt -= unreadyCount * 6;
    }
    if (readyTimes.length >= 2) {
      const spread = Math.max(...readyTimes) - Math.min(...readyTimes);
      if (spread <= 6) dimUlt += 5;
      else if (spread <= 12) dimUlt += 2;
      else if (spread > 20) dimUlt -= 4;
    } else if (readyTimes.length === 0 && unreadyCount === 0) {
      dimUlt = 18;
    }
    dimUlt = Math.max(2, Math.min(20, dimUlt));
  }

  const dimensionScores: SynergyDimensionScore[] = [
    { label: "连携触发", score: dimCombo, max: 35 },
    { label: "体系协同", score: dimCoherence, max: 25 },
    { label: "技力回转", score: dimSp, max: 20 },
    { label: "充能对齐", score: dimUlt, max: 20 },
  ];

  const closedLoopScore = Math.max(
    0,
    Math.min(100, dimCombo + dimCoherence + dimSp + dimUlt)
  );

  const loopSummary =
    conflicts.length > 0
      ? `检测到 ${conflicts.length} 项站位或附着冲突（自洽度 ${closedLoopScore}%），请按下方诊断调整 01 号位或形态`
      : unmetTriggers.length > 0
        ? `存在 ${unmetTriggers.length} 名干员连携断链或零触发（自洽度 ${closedLoopScore}%），循环运转受阻`
        : closedLoopScore >= 85
          ? `四维循环高度自洽（${closedLoopScore}%）：连携触发、同系叠层、技力返还与充能窗口紧密咬合`
          : `连携链路可运转（${closedLoopScore}%），但技力回转或充能对齐仍有优化空间`;

  const predictions = buildOffMetaPredictions(ctx);

  return {
    edges,
    unmetTriggers,
    conflicts,
    dimensionScores,
    closedLoopScore,
    loopSummary,
    predictions,
  };
}
