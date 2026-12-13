//! 双语文案 · Bilingual copy deck.
//!
//! The primary voice is Chinese with a quiet classical cadence (典雅，
//! 不用书法字体，字形取宋体之正)，the secondary voice is compact English.
//! Every user-visible string in the game flows through here so the two
//! languages can never drift apart.

use crate::theme::{col, Painter, C_DIM, C_DIMMER};
use macroquad::prelude::{Color, Font};

/// A bilingual string pair.
#[derive(Clone, Copy)]
pub struct Bi {
    pub cn: &'static str,
    pub en: &'static str,
}

impl Bi {
    pub const fn new(cn: &'static str, en: &'static str) -> Self {
        Self { cn, en }
    }
}

// ---------------------------------------------------------------------------
// Drawing helpers — CN as the lead voice, EN as the small caption
// ---------------------------------------------------------------------------

/// Stacked pair: CN at `size`, EN right beneath at ~58% size, dimmer.
/// Returns the total consumed height (design units).
pub fn stack(p: &Painter, f: &Font, b: &Bi, x: f32, y: f32, size: f32, c: Color) -> f32 {
    p.text(f, b.cn, x, y, size, c);
    p.text(f, b.en, x, y + size * 0.92, size * 0.56, col(C_DIMMER, 0.95));
    size * 1.56
}

/// Stacked pair centred on `cx`.
pub fn stack_c(p: &Painter, f: &Font, b: &Bi, cx: f32, y: f32, size: f32, c: Color) -> f32 {
    p.text_center(f, b.cn, cx, y, size, c);
    p.text_center(f, b.en, cx, y + size * 0.92, size * 0.56, col(C_DIMMER, 0.95));
    size * 1.56
}

/// Inline pair on one baseline: 「CN · EN」 with the EN part smaller and dim.
pub fn inline(p: &Painter, f: &Font, b: &Bi, x: f32, y: f32, size: f32, c: Color) -> f32 {
    p.text(f, b.cn, x, y, size, c);
    let w = p.text_w(f, b.cn, size);
    p.text(f, b.en, x + w + size * 0.55, y + size * 0.18, size * 0.62, col(C_DIM, 0.95));
    w + size * 0.55 + p.text_w(f, b.en, size * 0.62)
}

// ---------------------------------------------------------------------------
// The copy table
// ---------------------------------------------------------------------------

// ---- identity --------------------------------------------------------------
pub const TITLE: Bi = Bi::new("神经演武场", "NEURAL TANK ARENA");
pub const SUBTITLE: Bi = Bi::new("自主装甲之阵 · 八车八脑", "AUTONOMOUS ARMORED DIVISION");
pub const CORES: Bi = Bi::new("神经核", "NEURAL CORES");
pub const CORES_ONLINE: Bi = Bi::new("八车俱醒", "8 OF 8 ONLINE");

// ---- header cluster tooltips ------------------------------------------------
pub const T_DEV: Bi = Bi::new("指挥台", "CONTROL DECK");
pub const T_PILOT: Bi = Bi::new("亲征此车", "PILOT THE FOCUSED TANK");
pub const T_PAUSE: Bi = Bi::new("暂停 · 续战", "PAUSE / RESUME");
pub const T_STEP: Bi = Bi::new("单步推进", "FRAME STEP");
pub const T_SPEED: Bi = Bi::new("调速", "SIM SPEED");
pub const T_CAM: Bi = Bi::new("镜位", "CAMERA MODE");
pub const T_VISION: Bi = Bi::new("视锥显形", "VISION CONES");
pub const T_SOUND: Bi = Bi::new("音律", "AUDIO");
pub const T_RESTART: Bi = Bi::new("重整旗鼓", "NEW MATCH");

// ---- header status ---------------------------------------------------------
pub const ROUND: Bi = Bi::new("回合", "ROUND");
pub const LIVE: Bi = Bi::new("交战", "LIVE");
pub const PAUSED: Bi = Bi::new("暂止", "PAUSED");
pub const SECTOR_CLOSED: Bi = Bi::new("战区易帜", "SECTOR CLOSED");
pub const FIRST_TO: Bi = Bi::new("先取 {} 胜", "FIRST TO {} KILLS");
pub const SECTOR: Bi = Bi::new("战区", "SECTOR");

// ---- deck tabs --------------------------------------------------------------
pub const TAB_SIM: Bi = Bi::new("演武", "SIM");
pub const TAB_VIEW: Bi = Bi::new("观阵", "VIEW");
pub const TAB_UNITS: Bi = Bi::new("兵制", "UNITS");
pub const TAB_TUNE: Bi = Bi::new("调律", "TUNE");
pub const TAB_EVO: Bi = Bi::new("天演", "EVO");
pub const TAB_WARDEN: Bi = Bi::new("守卫", "WARDEN");

// ---- SIM tab ----------------------------------------------------------------
pub const PAUSE: Bi = Bi::new("暂停", "PAUSE");
pub const RESUME: Bi = Bi::new("续战", "RESUME");
pub const STEP: Bi = Bi::new("单步", "STEP");
pub const SLOWMO: Bi = Bi::new("阵亡慢镜", "KILL-CAM SLOW MOTION");
pub const STATUS_FPS: Bi = Bi::new("帧率", "FPS");
pub const FX_TIER: Bi = Bi::new("特效", "FX");
pub const EVO_TIER: Bi = Bi::new("天演", "EVO / F");

// ---- VIEW tab ---------------------------------------------------------------
pub const VISION_CONES: Bi = Bi::new("视锥显形", "VISION CONES · ALL UNITS");
pub const OBS_VECTOR: Bi = Bi::new("观测向量", "FOCUS OBSERVATION VECTOR");
pub const GRID: Bi = Bi::new("战术网格", "TACTICAL GRID");
pub const FPS_METER: Bi = Bi::new("帧率负载", "FPS + LOAD METER");
pub const FX_QUALITY: Bi = Bi::new("特效品第", "FX QUALITY");
pub const Q_AUTO: Bi = Bi::new("自适", "AUTO");
pub const Q_HIGH: Bi = Bi::new("高", "HIGH");
pub const Q_BAL: Bi = Bi::new("中", "BALANCED");
pub const Q_LITE: Bi = Bi::new("简", "LITE");

// ---- UNITS tab --------------------------------------------------------------
pub const SPAWN: Bi = Bi::new("就地生车", "SPAWN AT CURSOR");
pub const REVIVE: Bi = Bi::new("尽数复起", "REVIVE ALL");
pub const FIELD: Bi = Bi::new("阵中 {} 车 · 守卫 {}", "FIELD {} / 10 · WARDEN {}");
pub const DRIVE_MODE: Bi = Bi::new("易驾操控", "EASY-DRIVE (U)");
pub const DRIVE_CLASSIC: Bi = Bi::new("经典操控", "CLASSIC TANK (U)");

// ---- TUNE tab (slider labels) ----------------------------------------------
pub const TUNE_LIVE: Bi = Bi::new("即改即生效，无需重启", "LIVE · NO RESTART NEEDED");
pub const RESET_DEFAULTS: Bi = Bi::new("还于旧制", "RESET DEFAULTS");

// ---- EVO tab ----------------------------------------------------------------
pub const EVOLVE_ON: Bi = Bi::new("天演开启", "EVOLVE ON");
pub const EVOLVING: Bi = Bi::new("天演行中", "EVOLVING");
pub const SAVE_BRAINS: Bi = Bi::new("存录心智", "SAVE BRAINS");
pub const RESET_FACTORY: Bi = Bi::new("还于出厂", "RESET FACTORY");
pub const GEN: Bi = Bi::new("世代 {} · 战 {} · 局", "GEN {} · BATTLES {} · MATCH");

// ---- WARDEN tab --------------------------------------------------------------
pub const W_ON: Bi = Bi::new("守卫临阵（小模型驾驶）", "WARDEN FIELDED (AI MODEL)");
pub const W_RELOAD: Bi = Bi::new("云端重载", "RELOAD CLOUD");
pub const W_EMBED: Bi = Bi::new("内嵌后备", "USE EMBEDDED");
pub const W_HEAT: Bi = Bi::new("执法烈度", "ENFORCEMENT HEAT");
pub const W_FIELD_ACTIVE: Bi = Bi::new("临阵", "FIELD ACTIVE");
pub const W_REDEPLOYING: Bi = Bi::new("复起", "REDEPLOYING");
pub const W_BENCHED: Bi = Bi::new("待命", "BENCHED");
pub const W_MISSING: Bi = Bi::new("模型缺失 · 请先训练 --mode warden", "MODEL MISSING · TRAIN --MODE WARDEN");
pub const W_STATE: Bi = Bi::new("模型 {} · {} · {:.0}µs/决 · {} 决", "MODEL {} · {} · {:.0}µs/dec · {} dec");
pub const W_EXPLAIN_1: &str = "守卫之脑，非语言大模型（LLM），乃一具微型多层";
pub const W_EXPLAIN_2: &str = "感知机：94-144-9 · 约 1.3 万参数 · 数十 KB，";
pub const W_EXPLAIN_3: &str = "以 PPO 自博弈训练，单次决策仅数微秒。";
pub const W_EXPLAIN_EN: &str = "A tiny 94-144-9 MLP policy (13k params, not an LLM) — PPO-trained, ~µs per decision.";
pub const W_LINK_TITLE: Bi = Bi::new("模型接入 · MODEL LINK", "PRESETS · URL · LOCAL FILE");
pub const W_PRESET_OFFICIAL: Bi = Bi::new("官方云端", "OFFICIAL CLOUD");
pub const W_PRESET_JSDELIVR: Bi = Bi::new("云册 CDN", "JSDELIVR");
pub const W_PRESET_GITHUB: Bi = Bi::new("仓库原本", "GITHUB RAW");
pub const W_PRESET_CUSTOM: Bi = Bi::new("自定网址", "CUSTOM URL");
pub const W_PRESET_FILE: Bi = Bi::new("本地文件", "LOCAL FILE");
pub const W_LINK_NOTE: Bi = Bi::new(
    "接入仅需 HTTPS 直链之 BrainPack JSON，无需账号密钥",
    "ANY HTTPS BRAINPACK JSON · NO ACCOUNT · NO API KEY",
);

// ---- FLEET pack link (whole-league hot-swap) --------------------------------
pub const F_LINK_TITLE: Bi = Bi::new("车队换脑 · FLEET PACK", "ALL 8 TANKS · PRESET · URL · FILE");
pub const F_EXPLAIN_1: &str = "全队换脑：八脑之包按位接管全队；";
pub const F_EXPLAIN_2: &str = "独脑之包广播八车。换后天演自新基重启。";
pub const F_EXPLAIN_EN: &str = "An 8-brain pack fields one-for-one; a single strong policy broadcasts to all eight. Live evolution restarts from the new base.";
pub const F_PRESET_OFFICIAL: Bi = Bi::new("官方八脑包", "OFFICIAL 8-BRAIN");
pub const F_PRESET_JSDELIVR: Bi = Bi::new("云册 CDN", "JSDELIVR");
pub const F_PRESET_GITHUB: Bi = Bi::new("仓库原本", "GITHUB RAW");
pub const F_PRESET_FILE: Bi = Bi::new("本地模型包", "LOCAL PACK FILE");
pub const F_LINK_NOTE: Bi = Bi::new(
    "开局 ?pack=<HTTPS 直链> 即全队换脑；本地即选即换",
    "BOOT ?pack=<url> FIELDS THE FLEET · OR PICK A LOCAL BrainPack JSON",
);
pub const F_STATUS: Bi = Bi::new("现装 {} · 每脑 {} 参 · {} 代", "FIELDING {} · {} PARAMS EACH · {} GEN");
pub const F_SWAPPED: &str = "全队已换脑 · FLEET PACK SWAPPED";
pub const F_INVALID: &str = "包不合 · INVALID FLEET PACK";

// ---- footer ------------------------------------------------------------------
pub const FOOT_DECK_OPEN: Bi = Bi::new(
    "1-8 查看 · `/TAB 指挥台 · P 亲征 · Z 镜位 · V 视锥 · SPACE 暂停 · F 调速 · R 重开 · M 音律",
    "INSPECT · DECK · PILOT · CAMERA · VISION · PAUSE · SPEED · RESTART · AUDIO",
);
pub const FOOT_DECK_CLOSED: Bi = Bi::new(
    "关闭指挥台 · 滑杆即拖即改 · G 生车 · K 诛灭焦点",
    "CLOSE DECK · LIVE SLIDERS · SPAWN · KILL FOCUS",
);
pub const FOOT_RIGHT: Bi = Bi::new(
    "RUST/WASM · 五类地形 · 94 维观测 · 天演就绪 · {:.0} FPS · 特效 {}",
    "RUST/WASM · 5 TERRAIN ARCHETYPES · 94-INPUT POLICIES · LIVE EVOLUTION READY",
);

// ---- panel -------------------------------------------------------------------
pub const TELEMETRY: Bi = Bi::new("战况遥测", "MODEL TELEMETRY");
pub const TRAINED: Bi = Bi::new("联盟 PPO 自博弈训练", "LEAGUE PPO SELF-PLAY");
pub const P_LIVE: Bi = Bi::new("在测", "LIVE");
pub const P_FOOT: Bi = Bi::new("{} 脑 · 每脑 {} 参 · {} 代", "{} MODELS · {} PARAMS EACH · {} GEN");
pub const P_WARDEN: Bi = Bi::new("守卫 {} · {:.0}µs/决", "WARDEN {} · {:.0}µs/dec");
pub const P_EXTRA: Bi = Bi::new("+ {} 增援已至", "+ {} EXTRA UNITS DEPLOYED");
pub const RESPAWN_IN: Bi = Bi::new("复起 {:.1}s", "RESPAWN {:.1}s");
pub const HIDDEN_LAYER: Bi = Bi::new("隐层 {}", "HIDDEN {}");

// ---- pause overlay -----------------------------------------------------------
pub const O_PAUSE: Bi = Bi::new("演武暂停", "SIMULATION PAUSED");
pub const O_SUB: Bi = Bi::new("阵前屏息", "THE LEAGUE HOLDS ITS BREATH");
pub const O_RESUME: Bi = Bi::new("续战", "RESUME");
pub const O_RESTART: Bi = Bi::new("重整旗鼓 [R]", "RESTART MATCH [R]");
pub const O_DECK: Bi = Bi::new("指挥台 [`]", "CONTROL DECK [`]");

// ---- intro -------------------------------------------------------------------
pub const I_KICKER: Bi = Bi::new("神经战术演武", "TACTICAL NEURAL SIMULATION");
pub const I_LINE1: Bi = Bi::new(
    "每一辆车，皆由自博弈训练之微型策略网络所驭。",
    "EVERY HULL IS DRIVEN BY ITS OWN TINY POLICY NETWORK, TRAINED WITH LEAGUE PPO SELF-PLAY.",
);
pub const I_LINE2: Bi = Bi::new(
    "守卫——云端下发的小模型——巡行阵中，以正军纪。",
    "THE WARDEN, A CLOUD-DELIVERED AI MODEL, PATROLS TO KEEP THE BATTLE HONEST.",
);
pub const I_M_MODELS: Bi = Bi::new("各自为政之脑", "INDEPENDENT MODELS");
pub const I_M_PARAMS: Bi = Bi::new("参数每脑", "PARAMETERS EACH");
pub const I_M_ITERS: Bi = Bi::new("PPO 迭代", "PPO ITERS");
pub const I_M_WARDEN: Bi = Bi::new("云端守卫模型", "CLOUD WARDEN MODEL");
pub const I_DEPLOY: Bi = Bi::new("点 击 出 阵", "CLICK TO DEPLOY");
pub const I_TAP: Bi = Bi::new("点按 / 空格 出阵", "TAP / CLICK / SPACE");
pub const I_HINT: Bi = Bi::new(
    "1-8 查看 · SPACE 暂停 · F 调速 · R 重开 · M 音律",
    "INSPECT · PAUSE · SPEED · RESTART · AUDIO",
);
pub const I_HINT2: Bi = Bi::new(
    "部阵之后音律方启 · ` / TAB 随时开指挥台",
    "AUDIO LINK ACTIVATES ON DEPLOY · THE DECK OPENS ANYTIME",
);

// ---- rotate hint ---------------------------------------------------------------
pub const R_TITLE: Bi = Bi::new("请横置此机", "ROTATE TO LANDSCAPE");
pub const R_SUB: Bi = Bi::new("战场辽阔 · 请侧转观之", "THE BATTLEFIELD IS WIDE · TURN YOUR DEVICE SIDEWAYS");

// ---- camera / focus chips -----------------------------------------------------
pub const CAM_OVERVIEW: Bi = Bi::new("镜位·全景", "CAM OVERVIEW");
pub const CAM_FOLLOW: Bi = Bi::new("镜位·随行", "CAM FOLLOW");
pub const CAM_FREE: Bi = Bi::new("镜位·自由", "CAM FREE");
pub const CAM_TIP1: Bi = Bi::new("[Z] 近观此车", "[Z] ZOOM TO UNIT");
pub const CAM_TIP2: Bi = Bi::new("[Z] 自由驰骋 · 滚轮缩放", "[Z] FREE ROAM · WHEEL ZOOM");
pub const CAM_TIP3: Bi = Bi::new("[Z] 回到全景 · 右键平移", "[Z] OVERVIEW · RIGHT-DRAG PAN");

// ---- focus chip ----------------------------------------------------------------
pub const INSPECT: Bi = Bi::new("观测", "INSPECT");
pub const PILOTED: Bi = Bi::new("亲征", "PILOTED");
pub const SENSORS_LIVE: Bi = Bi::new("感知在测", "SENSORS LIVE");
pub const UNIT_DOWN: Bi = Bi::new("车毁", "UNIT DOWN");

// ---- pilot hint card -----------------------------------------------------------
pub const H_DRIVE: Bi = Bi::new("驾驶 W A S D · 方向键", "WASD / ARROWS DRIVE");
pub const H_AIM: Bi = Bi::new("瞄准 鼠标 · 开火 左键", "MOUSE AIM · LMB FIRE");
pub const H_SKILL: Bi = Bi::new("技能 1-5 · 刹停 X", "1-5 SKILLS · X BRAKE");
pub const H_MODE: Bi = Bi::new("易驾 / 经典 · U 切换", "EASY / CLASSIC · U");
pub const YOU: Bi = Bi::new("此车属君", "YOU");

// ---- battle events -------------------------------------------------------------
pub const SK_DASH: Bi = Bi::new("疾行", "DASH");
pub const SK_SHIELD: Bi = Bi::new("结界", "SHIELD");
pub const SK_REPAIR: Bi = Bi::new("修缮", "REPAIR");
pub const SK_SMOKE: Bi = Bi::new("烟幕", "SMOKE");
pub const SK_EMP: Bi = Bi::new("雷殛", "EMP");
pub const SK_EVADE: Bi = Bi::new("闪避", "EVADE");
pub const DOWN: Bi = Bi::new("{} 阵亡", "{} DOWN");
pub const SUPPRESSED: Bi = Bi::new("镇压 —— {} 阵亡", "SUPPRESSED — {} DOWN");
pub const WARDEN_ONLINE: Bi = Bi::new("守卫临阵", "WARDEN ONLINE");
pub const EVOLUTION_SAVED: Bi = Bi::new("天演已存", "EVOLUTION SAVED");
pub const GEN_EVOLVED: Bi = Bi::new("第 {} 代已演", "GEN {} EVOLVED");
pub const CLOUD_RELOADED: Bi = Bi::new("云端已载", "CLOUD MODEL RELOADED");
pub const CLOUD_OFFLINE: Bi = Bi::new("云端不达", "CLOUD MODEL OFFLINE");
pub const MODEL_SWAPPED: Bi = Bi::new("模型已易", "MODEL HOT-SWAPPED");
pub const MODEL_INVALID: Bi = Bi::new("模型不合", "INVALID MODEL FILE");
pub const MODEL_URL_SET: Bi = Bi::new("自定模型已载", "CUSTOM MODEL LOADED");
pub const MAX_UNITS: Bi = Bi::new("满员", "MAX UNITS");
pub const BLOCKED: Bi = Bi::new("阻隔之地", "BLOCKED");

// ---- banners -------------------------------------------------------------------
pub const B_ROUND: Bi = Bi::new("第 {:02} 回合", "ROUND {:02}");
pub const B_ROUND_SUB: Bi = Bi::new("{} · 战区 {:04X} · 八车自战{}", "{} · SECTOR {:04X} · 8 AUTONOMOUS UNITS{}");
pub const B_EVO_NOTE: Bi = Bi::new(" · 天演第 {} 代已纳", " · EVOLUTION GEN {} APPLIED");
pub const B_TAKE: Bi = Bi::new("{} 得此阵地", "{} TAKES THE SECTOR");
pub const B_EXPIRED: Bi = Bi::new("沙漏已尽", "SECTOR TIME EXPIRED");
pub const B_REDEPLOY: Bi = Bi::new("五秒后再战 · 八脑如旧", "REDEPLOYING IN 5 SECONDS · SAME EIGHT BRAINS");

// ---- map kinds -----------------------------------------------------------------
pub const MAP_CENTRAL: Bi = Bi::new("中垒", "CENTRAL KEEP");
pub const MAP_BASTION: Bi = Bi::new("十字堡", "BASTION CROSS");
pub const MAP_RUINS: Bi = Bi::new("断垣街巷", "RUINED STREETS");
pub const MAP_MEADOW: Bi = Bi::new("高莽之原", "TALL MEADOW");
pub const MAP_RIVER: Bi = Bi::new("渡河之阵", "RIVER CROSSING");

// ---- touch controls -------------------------------------------------------------
pub const TC_MOVE: Bi = Bi::new("驱动", "MOVE");
pub const TC_FIRE: Bi = Bi::new("开火", "FIRE");

// ---- callsign glosses ------------------------------------------------------------
pub const CALLSIGN_CN: [&str; 8] = [
    "星驰", "灵蛇", "回声", "玄鸦", "巨灵", "幽影", "玄璧", "焰羽",
];
pub const WARDEN_CN: &str = "守卫";

// ---- v8 season ladder + drivers ------------------------------------------------
pub const LADDER_TITLE: Bi = Bi::new("演武天梯", "SEASON LADDER");
pub const LADDER_SUB: Bi = Bi::new("跨回合 Elo · 存于此册页", "ELO ACROSS ROUNDS · PERSISTED IN THIS BROWSER");
pub const ELO: Bi = Bi::new("天梯分", "ELO");
pub const TIER: Bi = Bi::new("段位", "TIER");
pub const WINS: Bi = Bi::new("胜", "WINS");
pub const STREAK: Bi = Bi::new("连捷", "STREAK");
pub const ROUNDS_N: Bi = Bi::new("历 {} 合", "ROUNDS {}");
pub const ELO_HISTORY: Bi = Bi::new("天梯走势 · 近 {}", "ELO HISTORY · LAST {}");
pub const EVO_FITNESS: Bi = Bi::new("演化适值 · 最佳/均值", "EVOLUTION FITNESS · BEST / AVG");
pub const RESET_LADDER: Bi = Bi::new("重铸天梯", "RESET LADDER");
pub const CLOSE: Bi = Bi::new("回阵", "CLOSE");
pub const LADDER_EMPTY: Bi = Bi::new("尚无战绩 · 演武回合终了自入册", "NO ROUNDS RECORDED · THE LADDER FILLS AS BATTLES END");
pub const LADDER_KEY: Bi = Bi::new("L 开天梯", "L LADDER PAGE");
/// Tier ladder, low -> high (新卒 → 武圣 / RECRUIT → LEGEND).
pub const TIERS: [Bi; 8] = [
    Bi::new("新卒", "RECRUIT"),
    Bi::new("百夫", "CENTURION"),
    Bi::new("校尉", "CAPTAIN"),
    Bi::new("都尉", "COMMANDER"),
    Bi::new("裨将", "GENERAL"),
    Bi::new("先锋", "VANGUARD"),
    Bi::new("上将", "WARLORD"),
    Bi::new("武圣", "LEGEND"),
];
/// 段位序 — tier index from an Elo rating.
pub fn tier_index(elo: f32) -> usize {
    match elo as i32 {
        i if i >= 1700 => 7,
        i if i >= 1600 => 6,
        i if i >= 1500 => 5,
        i if i >= 1400 => 4,
        i if i >= 1300 => 3,
        i if i >= 1200 => 2,
        i if i >= 1100 => 1,
        _ => 0,
    }
}
/// Tier label for an Elo rating.
pub fn tier_of(elo: f32) -> &'static Bi {
    &TIERS[tier_index(elo)]
}

// ---- drivers (v8: who steers each hull) -----------------------------------------
pub const DRIVER: Bi = Bi::new("驾式", "DRIVER");
pub const DRIVER_ALL: Bi = Bi::new("全军驾式", "ALL UNITS");
pub const DRIVER_FOCUS: Bi = Bi::new("焦点此车", "FOCUS UNIT");
pub const D_NEURAL: Bi = Bi::new("神经", "NEURAL");
pub const D_TACTICAL: Bi = Bi::new("战术", "TACTICAL");
pub const D_HYBRID: Bi = Bi::new("融合", "HYBRID");
pub const DRIVER_NOTE: Bi = Bi::new(
    "融合式 = 神经走位 × 战术炮术与技能时机",
    "HYBRID = NEURAL MOVEMENT × TACTICAL GUNNERY + SKILLS",
);

// ---- evolution strip (v8: on by default, visible in telemetry) ------------------
pub const EVO_STRIP: Bi = Bi::new("天演 {} 代 · {} 战 · 局", "EVO GEN {} · {} BATTLES · MATCH");
pub const EVO_NOTE_ON: Bi = Bi::new("天演进行中 · 每代完成自动入阵", "EVOLVING · NEW BRAINS ADOPTED EVERY GENERATION");
