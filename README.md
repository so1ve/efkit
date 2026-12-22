# efkit

非官方《明日方舟：终末地》玩家综合工具箱（[ef.so1ve.dev](https://ef.so1ve.dev)）。

## 功能模块

### 连携排轴与伤害计算
- **多轮充能与爆发排轴**：支持 36 名干员、87 把武器与 T4 金装套装串联模拟，区分充能轴与爆发轴，支持冷启动 / 热启动、0.1% 精度充能阈值配装与 Rust WASM 全局束搜索排轴。
- **八乘区验算与抗性矩阵**：逐动作展示技力、四人终结能量、附着/异常状态与八大乘区公式明细，对比弱点至 S 级六档抗性下的团队 DPS 与减抗收益。

### 帝江号基建排班
- **两班制全局优化**：收录当前 35 名可排班干员，支持总控中枢、会客室、制造舱 Ⅰ/Ⅱ、培养舱全等级与产出配置，支持优先级排序、自定义权重与好友助力多日轮转。
- **临时捞线索与手动微调**：支持缺失线索（缺 1–7）零损 / 轻倾 / 强捞三档调班、锁定干员或换班时刻重算、24 小时逐刻心情曲线与线索分布统计。

### 干员与武器养成规划
- **分段消耗精算与刷本路线**：区分 1–60 级与 61–90 级升级材料、精英化、四项技能专精与配套武器消耗，自动抵扣材料仓库库存并生成协议空间刷本路线与毕业天数。
- **跨工具联动**：可读取帝江号日均经验与培养舱产出，支持一键按缺口回调制造舱与培养舱配比，或将目标专武送入基质联刷。

### 武器基质联刷与防误拆速查
- **预刻写方案穷举**：遍历 14 个重度能量淤积点与全部「3 基础属性 + 1 锁定词条」刻写组合，按覆盖优先推荐最优联刷淤积点并标出同点顺带毕业武器。
- **无瑕基质防误拆速查**：按掉落基质词条反查匹配的 6★ / 5★ 武器，避免误拆毕业胚子。

### 干员名册与材料仓库
- **共享账号底表**：一处维护持有状态、精阶、技能与库存，所有计算模块自动同步；支持浏览器纯本地截图识别导入干员列表与背包材料，以及整站 JSON 档案导入/导出与全局撤销重做。

## 本地开发

devenv 通过 `so1ve/js-toolchain-overlay` 使用 Node.js 26，并通过 `rust-toolchain.toml` 使用最新 Rust nightly 与 `wasm-bindgen` 工具链，同时已配置 direnv：

```bash
direnv allow
# 或手动进入开发环境
devenv shell

npm install
npm run dev
```

若未使用 Nix / devenv，请准备 Node.js 26+、Rust nightly（含 `wasm32-unknown-unknown` 目标）以及与 `crates/solver/Cargo.toml` 一致的 `wasm-bindgen` CLI（当前为 `0.2.130`）。

常用命令：

```bash
npm run typecheck
npm run test:ts
npm run test:rust
npm test
npm run build
npm run build:wasm
npm run build:all
```

仓库已内置预编译 WASM。修改 Rust 求解器后，`npm run build:wasm` 会重新生成 `src/wasm`，`npm run build:all` 会先更新 WASM 再构建前端；`npm run build` 仅执行类型检查与前端打包。`npm test` 同时运行 TypeScript 回归测试与 Rust 求解器测试。

## 部署（Cloudflare Workers Static Assets）

项目通过 GitHub Actions（[.github/workflows/deploy.yml](./.github/workflows/deploy.yml)）从源码编译 Rust WASM 并执行 `npm run build` 生成静态产物 `dist/`，再使用 Cloudflare CLI（`cf deploy ./dist` / `cf previews deploy ./dist`）将静态资源发布到 Cloudflare Workers（配置见 [cloudflare.config.ts](./cloudflare.config.ts) 与 [static/_headers](./static/_headers)，自定义域名 `ef.so1ve.dev`）。

GitHub 仓库需在 **Settings → Secrets and variables → Actions** 中配置：

- `CLOUDFLARE_API_TOKEN`（拥有目标账号的 Workers Scripts 编辑、Workers Routes / Custom Domains 编辑与 Account Settings 读取权限）
- `CLOUDFLARE_ACCOUNT_ID`（Cloudflare 账号 ID）

## 免责声明

本项目为非官方玩家同人开源工具（[github.com/so1ve/efkit](https://github.com/so1ve/efkit)），与鹰角网络（Hypergryph）、峘形山（Mountain Contour）及 Gryphline 无任何关联。游戏内干员图像、图标与技能数值文本等素材版权归原权利人所有。
