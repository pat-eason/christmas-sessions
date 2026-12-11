//! A log cabin whose Christmas tree is lit by your Claude Code sessions.

mod annotate;
mod audio;
mod icon;
mod camera;
mod core;
mod env;
mod player;
mod render;
mod scene;
mod sessions;
mod settings;
mod stations;
mod shot;
mod ui;
mod window;
mod world;

use std::collections::HashMap;

const HELP: &str = "\
christmas-sessions [options]

  --demo            show made-up sessions, and leave saved settings alone
  --list-sessions   print what would hang on the tree, then exit
  --measure         time the window for a few seconds, print the frame rate, exit
  --shot FILE       render one PNG without opening a window (see src/shot.rs)
  --help";

fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn,wgpu_hal=error,wgpu_core=error")).init();
    let raw: Vec<String> = std::env::args().skip(1).collect();
    match raw.first().map(String::as_str) {
        Some("--annotate") => return annotate::run(&raw[1..]),
        Some("--make-icon") => return icon::run(&raw[1..]),
        _ => {}
    }
    let args = parse(raw.into_iter());
    if args.contains_key("help") {
        println!("{HELP}");
        return Ok(());
    }
    if args.contains_key("list-sessions") {
        for s in sessions::Watcher::spawn(|| {}).wait() {
            println!("{:<16}  {:<22}  {}", s.state.label(), s.project, s.title);
        }
        return Ok(());
    }
    if args.contains_key("shot") {
        return shot::run(&args);
    }
    window::run(args.contains_key("demo"), args.contains_key("measure"))
}

/// `--key value` pairs; a key without a value maps to an empty string.
fn parse(args: impl Iterator<Item = String>) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut it = args.peekable();
    while let Some(a) = it.next() {
        if let Some(k) = a.strip_prefix("--") {
            let v = it.next_if(|n| !n.starts_with("--")).unwrap_or_default();
            out.insert(k.to_owned(), v);
        }
    }
    out
}
