# efkit

明日方舟：终末地玩家工具箱（`ef.so1ve.dev`）。

## 当前功能

### 帝江号基建排班
- **全干员收录**：支持当前 35 名可排班干员（含米米诺、小刻），支持一键全员精四满级、干员与技能节点勾选、以及 JSON 导入/导出。
- **两班制全局优化**：支持总控中枢、会客室、制造舱 Ⅰ/Ⅱ、培养舱全等级与产出配置，支持按优先级排序与自定义权重，支持好友助力多日轮转。
- **临时捞线索微调**：一键选择缺失线索（缺 1–7），支持零损 / 轻倾 / 强捞三档权衡与「只动会客室」模式，高亮换人差异并可一键恢复日常排班。
- **实时微调与可视化**：支持手动点击换人、锁定干员/换班时刻重算、24 小时逐刻心情曲线与线索 1–7 日均分布统计，适配桌面端与移动端。

### 干员 / 武器养成规划
- **1–90 级分段精算**：区分 1–60 级作战记录与 61–90 级认知载体，支持同步规划配套武器升级与折金票消耗，支持已有库存抵扣。
- **联动帝江号基建产出**：实时读取当前帝江号排班的日均干员/武器经验产出，对比纯刷本与联动基建的毕业天数与省下的理智，并可根据净缺口一键切换制造舱产出类型重算排班。

## 部署（GitHub Pages）

项目通过 GitHub Actions（[.github/workflows/deploy.yml](./.github/workflows/deploy.yml)）自动构建并发布到 GitHub Pages，自定义域名由 [public/CNAME](./public/CNAME)（`ef.so1ve.dev`）声明：

1. 在 DNS 服务商处添加 CNAME 记录：`ef.so1ve.dev` → `so1ve.github.io`；
2. 推送到 `main` 即自动构建并部署最新站点。

## 本地开发

前端开发与构建（仓库已内置预编译 WASM，直接运行即可）：

```bash
npm install
npm run dev
```

如需修改 Rust 求解器并重新编译 WASM（需要 `rustup target add wasm32-unknown-unknown` 与 `wasm-bindgen-cli`）：

```bash
npm run test:rust
npm run build:wasm
npm run build
```

## 声明

本项目为非官方玩家工具，干员立绘、图标与游戏内技能文本等素材版权归鹰角网络（Hypergryph）所有。
