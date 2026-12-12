mod ppo;

use std::path::PathBuf;

struct Args {
    mode: String,
    iters: u32,
    steps: usize,
    eval_every: u32,
    seed: u64,
    pretrain: bool,
    init: Option<PathBuf>,
    winit: Option<PathBuf>,
    out: PathBuf,
    report: PathBuf,
    out_explicit: bool,
}

fn parse_args() -> Args {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut a = Args {
        mode: "league".to_string(),
        iters: 2000,
        steps: 6144,
        eval_every: 20,
        seed: 0x5EED_2025_C0FFEE,
        pretrain: true,
        init: None,
        winit: None,
        out: root.join("assets/weights.json"),
        report: root.join("assets/train_report.json"),
        out_explicit: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(k) = it.next() {
        let mut next_val = || it.next();
        match k.as_str() {
            "--mode" => {
                a.mode = next_val().unwrap_or_default();
            }
            "--iters" => a.iters = next_val().and_then(|s| s.parse().ok()).unwrap_or(a.iters),
            "--steps" => a.steps = next_val().and_then(|s| s.parse().ok()).unwrap_or(a.steps),
            "--eval-every" => {
                a.eval_every = next_val()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(a.eval_every)
            }
            "--seed" => a.seed = next_val().and_then(|s| s.parse().ok()).unwrap_or(a.seed),
            "--no-pretrain" => a.pretrain = false,
            "--init" => a.init = next_val().map(PathBuf::from),
            "--winit" => a.winit = next_val().map(PathBuf::from),
            "--out" => {
                if let Some(p) = next_val() {
                    a.out = PathBuf::from(p);
                    a.out_explicit = true;
                }
            }
            "--report" => {
                if let Some(p) = next_val() {
                    a.report = PathBuf::from(p);
                }
            }
            "--help" | "-h" => {
                println!(
                    "train [--mode league|warden] [--iters N] [--steps N] [--eval-every N]\n\
                     \x20     [--seed N] [--init weights.json] [--out path] [--report path]"
                );
                std::process::exit(0);
            }
            _ => {}
        }
    }
    // Warden mode trains the order-keeper model against a frozen brawler
    // checkpoint; default artifact is the cloud-downloadable model.
    if a.mode == "warden" {
        if !a.out_explicit {
            a.out = root.join("assets/guardian.json");
        }
        if a.report.ends_with("train_report.json") {
            a.report = root.join("assets/warden_report.json");
        }
        if a.init.is_none() {
            a.init = Some(root.join("assets/weights.json"));
        }
        a.pretrain = false;
    }
    a
}

fn main() {
    if std::env::args().any(|a| a == "--teacher-check") {
        ppo::teacher_eval(0x5EED_2025_C0FFEE);
        return;
    }
    let args = parse_args();
    let cfg = ppo::Config {
        iters: args.iters,
        steps_per_iter: args.steps,
        eval_every: args.eval_every.max(1),
        seed: args.seed,
        pretrain: args.pretrain,
        init: args.init,
        warden_init: args.winit,
        weights_path: args.out,
        report_path: args.report,
    };
    if args.mode == "warden" {
        ppo::train_warden(&cfg);
    } else {
        ppo::run(&cfg);
    }
}
