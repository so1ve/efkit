# efkit

非官方《明日方舟：终末地》玩家综合工具箱（[ef.so1ve.dev](https://ef.so1ve.dev)）。

## 功能模块

### 工具导航首页（`/`）
- 轻量级工具入口与账号概览，不预加载 WASM 求解器与大型配置表；支持一键开启「自动回到上次工具」偏好。

### 连携排轴与伤害计算（`/combat`）
- **多轮充能与爆发排轴**：支持 36 名干员、87 把武器与 T4 金装套装串联模拟，区分充能轴与爆发轴，支持冷启动 / 热启动、0.1% 精度充能阈值配装与 Rust WASM 全局束搜索排轴。
- **八乘区验算与抗性矩阵**：逐动作展示技力、四人终结能量、附着/异常状态与八大乘区公式明细，对比弱点至 S 级六档抗性下的团队 DPS 与减抗收益。

### 帝江号基建排班（`/dijiang`）
- **两班制全局优化**：覆盖全站 36 名干员中的 35 名可排班干员（管理员无基建技能），支持总控中枢、会客室、制造舱 Ⅰ/Ⅱ、培养舱全等级与产出配置，支持优先级排序、自定义权重与好友助力多日轮转。
- **临时捞线索与手动微调**：支持缺失线索（缺 1–7）零损 / 轻倾 / 强捞三档调班、锁定干员或换班时刻重算、24 小时逐刻心情曲线与线索分布统计。

### 干员与武器养成规划（`/planner`）
- **分段消耗精算与刷本路线**：区分 1–60 级与 61–90 级升级材料、精英化、四项技能专精与配套武器消耗，自动抵扣材料仓库库存并生成协议空间刷本路线与毕业天数。
- **跨工具联动**：可读取帝江号日均经验与培养舱产出，支持一键按缺口回调制造舱与培养舱配比，或将目标专武送入基质联刷。

### 武器基质联刷与防误拆速查（`/essence`）
- **预刻写方案穷举**：遍历 14 个重度能量淤积点与全部「3 基础属性 + 1 锁定词条」刻写组合，按覆盖优先推荐最优联刷淤积点并标出同点顺带毕业武器。
- **无瑕基质防误拆速查**：按掉落基质词条反查匹配的 6★ / 5★ 武器，避免误拆毕业胚子。

### 干员图鉴、名册与材料仓库（`/operators`、`/operators/<slug>`、`/inventory`）
- **干员图鉴与共享账号底表**：集中查看 36 名干员机制与配装要点，一处维护持有状态、精阶、技能与库存，所有计算模块自动同步；支持浏览器纯本地截图识别导入干员列表与背包材料，以及整站 JSON 档案导入/导出与分域撤销重做。

## 本地开发

devenv 通过 `so1ve/js-toolchain-overlay` 使用 Node.js 26 与 pnpm 12，并通过 `rust-toolchain.toml` 固定 Rust nightly（含 `wasm32-unknown-unknown` 目标与 `rust-src` 组件），同时内置 `wasm-bindgen` 与 `binaryen`（`wasm-opt`）工具链并已配置 direnv：

```bash
direnv allow
# 或手动进入开发环境
devenv shell

pnpm install
just build-wasm
just dev
```

若未使用 Nix / devenv，请准备 Node.js 26+、`pnpm`、`just`、`rust-toolchain.toml` 中固定版本的 Rust nightly（含 `wasm32-unknown-unknown` 目标与 `rust-src` 组件，用于 `-Z build-std=panic_abort,std` 与 `wasm-bindgen-rayon` 多线程 WASM 编译）、可选 `binaryen`（`wasm-opt`）以及与 根 `Cargo.toml` 一致的 `wasm-bindgen` CLI（当前为 `0.2.130`）。

> 战斗求解器在浏览器中通过 COOP/COEP（`Cross-Origin-Opener-Policy: same-origin` 与 `Cross-Origin-Embedder-Policy: require-corp`）启用 `SharedArrayBuffer` 与 `wasm-bindgen-rayon` 线程池加速。`localhost` / `127.0.0.1` 与 HTTPS 部署环境会自动满足 `crossOriginIsolated`；若通过局域网手机真机调试，请使用 HTTPS、`adb reverse` 端口转发或 Cloudflare Preview URL，否则明文 HTTP 局域网地址无法启用 `SharedArrayBuffer`。

常用命令（统一由 [Justfile](./Justfile) 与 Rust [xtask](./crates/xtask) 编排，`package.json` 仅保留纯前端脚本）：

```bash
just --list               # 查看全部任务
just build-wasm           # cargo xtask build-wasm：编译多线程 WASM 至 src/lib/wasm（不纳入 Git）
just ts-bindings          # cargo xtask ts-bindings：生成 Rust -> TypeScript API 绑定
just check-ts-bindings    # cargo xtask ts-bindings --check：校验绑定无漂移
just codegen              # 重新生成双端干员注册表
just sync-data            # 从 TableCfg 同步全量领域数据与注册表
just typecheck            # SvelteKit 类型检查
just lint-rust            # Rust 格式化与 Clippy 检查
just test                 # 运行干员一致性、绑定检查、Vitest 与 Rust 求解器测试
just build                # 类型检查并构建前端静态产物
just build-all            # 全量重建（codegen -> ts-bindings -> wasm -> web）
just ci                   # 本地一键运行全套 CI 检查与部署干跑
```

预编译 WASM 产物（`src/lib/wasm/`）不纳入 Git 仓库，首次本地运行或修改 Rust 求解器后请执行 `just build-wasm`（或 `cargo xtask build-wasm`）。

## 部署（Cloudflare Workers Static Assets）

项目通过 GitHub Actions（[.github/workflows/deploy.yml](./.github/workflows/deploy.yml)）从源码编译 Rust WASM 并执行 `pnpm run build` 生成静态产物 `dist/`，再使用 Cloudflare CLI（`cf deploy ./dist` / `cf previews deploy ./dist`）将静态资源发布到 Cloudflare Workers（配置见 [cloudflare.config.ts](./cloudflare.config.ts) 与 [static/_headers](./static/_headers)，自定义域名 `ef.so1ve.dev`）。

GitHub 仓库需在 **Settings → Secrets and variables → Actions** 中配置：

- `CLOUDFLARE_API_TOKEN`（拥有目标账号的 Workers Scripts 编辑、Workers Routes / Custom Domains 编辑与 Account Settings 读取权限）
- `CLOUDFLARE_ACCOUNT_ID`（Cloudflare 账号 ID）

## 免责声明

本项目为非官方玩家同人开源工具（[github.com/so1ve/efkit](https://github.com/so1ve/efkit)），与鹰角网络（Hypergryph）、峘形山（Mountain Contour）及 Gryphline 无任何关联。游戏内干员图像、图标与技能数值文本等素材版权归原权利人所有。
