//! Snapshot test (`insta`) cho grammar sinh ra từ `assets/commands.default.toml` (AC Phase 2).

use core_common::{CommandsFile, Lang, ModeSummary};
use core_nlu::{generate_grammar_for_mode, validate_commands};

const DEFAULT_COMMANDS: &str = include_str!("../../../assets/commands.default.toml");

#[test]
fn default_commands_pass_structural_validation() {
    let file = CommandsFile::parse_toml(DEFAULT_COMMANDS).expect("parse default commands");
    let issues = validate_commands(&file.command, None::<fn(Lang, &str) -> bool>);
    assert!(
        issues.is_empty(),
        "commands.default.toml has validation issues: {issues:#?}"
    );
}

#[test]
fn snapshot_default_grammars_vi_and_en() {
    let file = CommandsFile::parse_toml(DEFAULT_COMMANDS).expect("parse default commands");
    let wake_vi = vec!["máy tính ơi".to_string()];
    let wake_en = vec!["hey computer".to_string()];

    let modes = [
        ModeSummary::Sleeping,
        ModeSummary::Command,
        ModeSummary::Dictation,
        ModeSummary::Grid,
        ModeSummary::Confirm,
    ];

    let mut report = String::new();
    for lang in [Lang::Vi, Lang::En] {
        let wakes = match lang {
            Lang::Vi => &wake_vi,
            Lang::En => &wake_en,
        };
        for mode in modes {
            let grm = generate_grammar_for_mode(&file.command, wakes, lang, mode);
            report.push_str(&format!(
                "=== {:?} / {:?} ({} entries) ===\n{}\n\n",
                lang,
                mode,
                grm.len(),
                grm.join("\n")
            ));
        }
    }

    insta::assert_snapshot!("default_grammars_vi_en", report);
}
