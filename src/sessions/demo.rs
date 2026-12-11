//! Made-up sessions, so the tree can be shown without exposing real work.

use super::{BackgroundTask, Session, State, TaskKind, now_ms};

pub fn demo_sessions() -> Vec<Session> {
    use State::*;
    let rows: [(&str, &str, State, &str); 18] = [
        ("Wrap the presents", "workshop", Running, "Bash: cargo test --workspace"),
        ("Check the list twice", "naughty-nice", Waiting, "AskUserQuestion"),
        ("Route planning for the 24th", "sleigh", Background, "Agent: compare polar routes"),
        ("Watch the weather radar", "sleigh", Monitoring, "Monitor: storm front over Oslo"),
        ("Polish the bells", "sleigh", Done, "Edit: src/bells.rs"),
        ("Gingerbread structural review", "bakery", Done, "Read: plans/roof.md"),
        ("Fix the cookie oven timer", "bakery", Running, "Edit: oven/timer.ts"),
        ("Reindeer feed inventory", "stables", Ended, "Bash: npm run report"),
        ("Letter parser rewrite", "mailroom", Running, "Write: parser/src/lib.rs"),
        ("Translate 4,000 letters", "mailroom", Background, "Agent: batch 7 of 12"),
        ("Stocking capacity limits", "workshop", Done, "Bash: make bench"),
        ("Toy train firmware", "workshop", Error, "Bash: flash --port usb0"),
        ("Carol setlist", "choir", Done, "Write: setlist.md"),
        ("Snow globe shader", "workshop", Running, "Edit: globe.wgsl"),
        ("Elf shift scheduler", "hr", Monitoring, "Monitor: nightly CI"),
        ("Cocoa supply forecast", "bakery", Ended, "Bash: python forecast.py"),
        ("Chimney clearance dataset", "sleigh", Done, "Read: data/chimneys.csv"),
        ("Mistletoe access policy", "hr", Waiting, "Bash: terraform plan"),
    ];
    let now = now_ms();
    rows.into_iter()
        .enumerate()
        .map(|(i, (title, project, state, action))| {
            let i = i as u64;
            Session {
                id: format!("demo-{i:02}"),
                title: title.into(),
                project: project.into(),
                cwd: format!("/north-pole/{project}"),
                branch: Some(format!("feature/{}", title.to_lowercase().replace(' ', "-"))),
                state,
                waiting_for: (state == Waiting).then(|| "Which list is the source of truth?".into()),
                model: Some("claude-opus-5-5".into()),
                entrypoint: if i == 7 { "claude-desktop" } else { "cli" }.into(),
                last_prompt: Some(format!("{title}, and let me know when it is ready.")),
                last_action: Some(action.into()),
                background: match state {
                    Background => vec![BackgroundTask { kind: TaskKind::Agent, description: action.into() }],
                    Monitoring => vec![BackgroundTask { kind: TaskKind::Monitor, description: action.into() }],
                    _ => vec![],
                },
                pr_url: None,
                turns: 3 + (i as u32 * 7) % 19,
                output_tokens: 8_000 + i * 13_700,
                context_tokens: 40_000 + i * 9_100,
                started_at: now - (i + 1) * 1_900_000,
                state_since: now - (i * 97_000) % 2_400_000,
                host: None,
                // Closed ones sit in an Orca worktree, and one came from Claude
                // Desktop, so the card shows every way to open a session.
                in_orca_worktree: state == Ended,
                desktop_id: (i == 7).then(|| format!("local_demo-{i:02}")),
            }
        })
        .collect()
}
