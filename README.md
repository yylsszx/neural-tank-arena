# Neural Tank Arena

八辆坦克，八个独立的小型神经网络。没有任何人类操作，全部由各自通过联盟 PPO 强化学习训练出来的策略实时驾驶、瞄准、走位与闪避。主体使用 **Rust** 编写，仿真核心与训练器共享同一份代码，最终编译为 **WebAssembly** 运行在浏览器与 Cloudflare Pages 上。

- 在线演示：**https://neural-tank-arena.pages.dev**
- 源码仓库：**https://github.com/yylsszx/neural-tank-arena**
- 引擎：`macroquad`（原生 + WASM）
- 模型：每辆坦克一个独立的 `52 → 96 → 4` 全连接策略网络，单模型 **5,476** 个参数
- 训练：战术行为克隆热启动（82,566 样本）+ 1,000+ 轮联盟 PPO 自我博弈（8 个独立策略 / 冻结联赛对手 / 2 个脚本陪练，可断点续训）
- 渲染：纯 Rust 即时绘制，含粒子、屏震、履带痕、动态 HUD、神经激活可视化与程序化合成音效

![战斗画面](docs/screenshots/battle.png)

![部署界面](docs/screenshots/intro.png)

![闪避与回合切换](docs/screenshots/evasion.png)

## 快速开始

```bash
# 原生运行
cargo run -p game --release

# 重新训练（行为克隆热启动 + 1500 轮联盟 PPO，输出 assets/weights.json）
cargo run -p train --release -- --iters 1500 --steps 4096

# 从检查点继续训练（持续强化学习）
cargo run -p train --release -- --iters 800 --init assets/weights.json

# 单独检查脚本陪练的击杀/闪避水平
cargo run -p train --release -- --teacher-check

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
  train/     无渲染 PPO 训练器（原生），负责产出 assets/weights.json
  game/      macroquad 客户端（原生 + WASM），内嵌训练好的权重
assets/
  fonts/     Rajdhani / Share Tech Mono（OFL）
  sfx/       由 scripts/gen_sfx.py 程序化合成的 WAV
  weights.json          最终 8 个模型（按适应度排序）
  train_report.json     每次评估的训练曲线与联赛规模
web/         HTML/CSS/JS 外壳、加载动画、WASM 加载器
scripts/     构建、部署、音效生成脚本
```

## 坦克 AI 设计

### 观测（52 维，全部归一化）

| 维度 | 含义 |
| --- | --- |
| 1 | 自身血量 |
| 1 | 装填进度（0 可开火，1 刚开火） |
| 1 | 前进速度 |
| 4 | 车体朝向 sin/cos、炮塔相对车体 sin/cos |
| 8 | 每 45° 一条墙体射线距离（近距为正） |
| 18 | 最近 3 个敌人 ×（方位 sin/cos、距离、径向速度、切向速度、血量） |
| 12 | 最紧急的 2 发来袭子弹 ×（方位 sin/cos、距离、接近速度、**带符号横向脱靶量**、**命中剩余时间**） |
| 2 | 最近敌人的炮口对准度、装填就绪度 |
| 1 | 到最近敌人的视线是否被墙阻挡 |
| 4 | 距竞技场四边距离 |

### 动作（4 维）

- `throttle ∈ [-1,1]`：前进/倒车
- `steer ∈ [-1,1]`：车体转向（带速度相关的履带转向手感）
- `turret ∈ [-1,1]`：炮塔独立转向
- `fire`：`tanh` 门控，> 0.35 且冷却完毕时开火

> 每个坦克从 `BrainPack` 中取自己的那份权重，**模型彼此独立**，HUD 中可实时看到各自的 96 维隐藏层激活、4 维输出、命中率与擦身闪避次数。

### 训练方式

1. **战术行为克隆热启动**：脚本陪练具备领先瞄准、交战距离控制、绕圈走位、低血撤退、墙体规避和**弹道预测闪避**。8 张地图采集 82,566 条状态-动作样本，用 Adam 监督模仿，MSE 从 0.80 降到 0.14，开火一致率 96.6%。
2. **联盟 PPO（真正的策略梯度强化学习）**：8 个独立策略各自拥有 Actor 与 Critic。每轮让一个主战坦克对阵 2 个脚本陪练 + 7 个从冻结联赛中采样的历史快照，用 GAE、PPO-Clip、价值回归、熵正则和优势归一化更新自己的网络。对手冻结避免同步自我博弈常见的策略塌缩。
3. **奖励设计**：击杀与伤害收益，受伤、死亡、空放惩罚；保持 140–650 px 交战距离；炮口对准塑形；低血时远离敌人；最关键的是**对“子弹擦身而过”事件给予正向奖励**，并对“即将命中却未横向移动”施加惩罚，使闪避成为可学习的主动行为。
4. **持续训练**：每 8 轮把当前策略快照加入联赛（上限 40 个），训练器支持 `--init` 从任意检查点继续，评估分数持续记录在 `train_report.json`。
5. 只在评估分数提升时写回 `assets/weights.json`；游戏编译时通过 `include_str!` 内嵌。
6. 训练器与游戏共用 `tanksim`，物理、传感器和碰撞完全同源，训练/部署行为一致。

最终检查点在评估环境中的表现：约 **4.3 击杀 / 45 秒**，伤害 **436**，平均交战距离 **305 px**（不再贴脸冲锋），每辆坦克每 45 秒约 **11.8 次** 子弹擦身闪避；在“子弹将在 0.85 秒内命中”的威胁步中，**35%** 的时间在主动横向脱离弹道。

## 游戏内容

- 8 辆 AI 坦克自由混战，先达到 12 击杀者赢得该回合；回合结束后自动切图、重开
- 程序化对称地图：可破坏砖墙、钢制掩体、十字主干道、出生点安全区、连通性校验
- 坦克：独立炮塔、后坐、枪口火焰、履带印、护盾、血条、呼号
- 反馈：命中闪白、碎砖、火花、爆炸、烟尘、冲击波、屏震、击杀播报
- 观战：点击坦克 / 1–8 键检视单个模型，叠加墙体射线、最近威胁矢量与炮线；右侧遥测面板同步显示每个模型的输出、隐藏层活动、命中率与擦身闪避（EV）计数，闪避成功时坦克上方会弹出 `EVADE`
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
