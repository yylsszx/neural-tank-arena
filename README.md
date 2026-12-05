# Neural Tank Arena

八辆坦克，八个独立的小型神经网络。没有任何人类操作，全部由各自进化出来的策略实时驾驶、瞄准与开火。主体使用 **Rust** 编写，仿真核心与训练器共享同一份代码，最终编译为 **WebAssembly** 运行在浏览器与 Cloudflare Pages 上。

- 在线演示：**https://neural-tank-arena.pages.dev**
- 源码仓库：**https://github.com/yylsszx/neural-tank-arena**
- 引擎：`macroquad`（原生 + WASM）
- 模型：每辆坦克一个独立的 `37 → 40 → 4` 全连接策略网络，单模型 **1,684** 个参数
- 训练：行为克隆热启动（49,825 样本，开火一致率 97.3%）+ 400 代协同进化（8 基因组 + 2 个脚本陪练）
- 渲染：纯 Rust 即时绘制，含粒子、屏震、履带痕、动态 HUD、神经激活可视化与程序化合成音效

![战斗画面](docs/screenshots/battle.png)

![部署界面](docs/screenshots/intro.png)

## 快速开始

```bash
# 原生运行
cargo run -p game --release

# 重新训练（行为克隆热启动 + 400 代进化，输出 assets/weights.json）
cargo run -p train --release -- --gens 400 --matches 3

# 构建 Web 版本（wasm32-unknown-unknown）
rustup target add wasm32-unknown-unknown
./scripts/build_web.sh
# 本地预览
python3 -m http.server 8080 -d web/dist
```

Web 版不依赖 wasm-bindgen：`macroquad 0.4` 使用自带 `mq_js_bundle.js` 直接加载 `.wasm`。该文件已放入 `web/` 中，页面完全自包含，无外部 CDN 依赖。

## 目录结构

```
crates/
  tanksim/   共享仿真库：地图、物理、坦克、子弹、传感器、神经网络、脚本陪练
  train/     无渲染进化训练器（原生），负责产出 assets/weights.json
  game/      macroquad 客户端（原生 + WASM），内嵌训练好的权重
assets/
  fonts/     Rajdhani / Share Tech Mono（OFL）
  sfx/       由 scripts/gen_sfx.py 程序化合成的 WAV
  weights.json          最终 8 个模型（按适应度排序）
  train_report.json     每代训练曲线
web/         HTML/CSS/JS 外壳、加载动画、WASM 加载器
scripts/     构建、部署、音效生成脚本
```

## 坦克 AI 设计

### 观测（37 维，全部归一化）

| 维度 | 含义 |
| --- | --- |
| 1 | 自身血量 |
| 1 | 装填进度（0 可开火，1 刚开火） |
| 1 | 前进速度 |
| 4 | 车体朝向 sin/cos、炮塔相对车体 sin/cos |
| 4 | 前/左/后/右墙体射线距离（近距为正） |
| 18 | 最近 3 个敌人 ×（方位 sin/cos、距离、径向速度、切向速度、血量） |
| 4 | 最近来袭子弹 ×（方位 sin/cos、距离、接近速度） |
| 4 | 距竞技场四边距离 |

### 动作（4 维）

- `throttle ∈ [-1,1]`：前进/倒车
- `steer ∈ [-1,1]`：车体转向（带速度相关的履带转向手感）
- `turret ∈ [-1,1]`：炮塔独立转向
- `fire`：`tanh` 门控，> 0.35 且冷却完毕时开火

> 每个坦克从 `BrainPack` 中取自己的那份权重，**模型彼此独立**，HUD 中可实时看到各自的 40 维隐藏层激活与 4 维输出。

### 训练方式

1. **行为克隆热启动**：用脚本陪练（领先瞄准、保持交战距离、墙体规避）在 3 张地图上采集 49,825 条状态-动作样本，用 Adam 监督训练网络模仿，MSE 从 0.566 降到 0.055，开火一致率 97.3%
2. **协同进化**：种群大小 8，每代让 8 个基因组 + 2 个脚本陪练在 3 张程序化对称地图 × 3 个种子（共 9 场）中混战
3. 适应度：击杀、伤害输出、生存时间、瞄准对准度（稠密塑形），并惩罚死亡、受伤、空放与中弹
4. 选择：精英保留 2 + 锦标赛选择 + 均匀交叉 + 高斯变异（变异强度随代数衰减）
5. 训练 400 代后，保存平均适应度最高的种群，按适应度排序写入 `assets/weights.json`；游戏编译时通过 `include_str!` 内嵌
6. 训练器只依赖 `tanksim`，与游戏物理完全同源，保证训练/部署行为一致

最终种群在训练环境中的表现：约 **5.9 击杀 / 45 秒**，伤害 602，命中率 53%（最佳个体适应度 870.5）。

## 游戏内容

- 8 辆 AI 坦克自由混战，先达到 12 击杀者赢得该回合；回合结束后自动切图、重开
- 程序化对称地图：可破坏砖墙、钢制掩体、十字主干道、出生点安全区、连通性校验
- 坦克：独立炮塔、后坐、枪口火焰、履带印、护盾、血条、呼号
- 反馈：命中闪白、碎砖、火花、爆炸、烟尘、冲击波、屏震、击杀播报
- 观战：点击坦克 / 1–8 键检视单个模型，叠加墙体射线、最近威胁矢量与炮线；右侧遥测面板同步显示每个模型的输出与隐藏层活动
- 控制：空格暂停，F 切换 1×/2×/4× 速度，R 重开，M 静音

## 部署

```bash
export CLOUDFLARE_API_TOKEN=...
export CLOUDFLARE_ACCOUNT_ID=...
./scripts/deploy_pages.sh
```

脚本会先构建 WASM，再通过 Wrangler 上传到 Cloudflare Pages 项目 `neural-tank-arena`。

## 许可与致谢

- 代码：MIT
- 字体：[Rajdhani](https://fonts.google.com/specimen/Rajdhani)（Indian Type Foundry）、[Share Tech Mono](https://fonts.google.com/specimen/Share+Tech+Mono)，SIL Open Font License
- `macroquad` / `miniquad` / `mq_js_bundle.js`：MIT，作者 not-fl3 及贡献者
- 音效由 `scripts/gen_sfx.py` 使用 NumPy 程序化合成，无外部采样
