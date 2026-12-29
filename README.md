<p align="center">
  <a href="https://ef.so1ve.dev">
    <img src="./static/favicon.svg" width="64" height="64" alt="EFKit" />
  </a>
</p>

<h1 align="center">EFKit</h1>

<p align="center">
  非官方《明日方舟：终末地》工具箱
  <br />
  <a href="https://ef.so1ve.dev"><strong>ef.so1ve.dev</strong></a>
</p>

## 功能

- **[战斗排轴](https://ef.so1ve.dev/combat)** — 自动排轴、配装寻优、充能阈值与伤害明细
- **[养成规划](https://ef.so1ve.dev/planner)** — 干员与武器升级成本、库存抵扣与刷本路线
- **[基质刷取](https://ef.so1ve.dev/essence)** — 能量淤积点预刻写方案与无瑕基质防误拆速查
- **[帝江号排班](https://ef.so1ve.dev/dijiang)** — 两班制排班优化、线索调班与 24h 心情曲线
- **[干员 / 武器 / 仓库](https://ef.so1ve.dev/operators)** — 统一账号底表，支持森空岛同步、本地截图识别及 MaaEnd / RIIC-Web / Endfield-IS 数据互通

## 本地开发

推荐使用 [devenv](https://devenv.sh)（自动配置 Node 26、pnpm 12、Rust nightly、`wasm-bindgen` 与 `binaryen`）：

```bash
devenv shell
pnpm install
just build-wasm
just dev
```

更多任务见 [Justfile](./Justfile)（`just --list`）。

## 许可与声明

本项目代码基于 [The Unlicense](./LICENSE) 释放至公共领域；游戏内图像、图标与数值素材版权归鹰角网络 / 峘形山 / Gryphline 所有，本项目与官方无关。
