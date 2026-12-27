use clap::Parser as _;

use super::super::Cli;
use super::super::Verb;
use super::Mend;
use super::mend;

fn args(line: &str) -> Vec<String> {
    std::iter::once("arc")
        .chain(line.split_whitespace())
        .map(str::to_owned)
        .collect()
}

fn mended(line: &str) -> Mend {
    let given = args(line);
    match Cli::try_parse_from(&given) {
        Ok(_) => panic!("`{line}` parsed"),
        Err(err) => mend(&given, &err),
    }
}

fn again(line: &str) -> (String, String) {
    match mended(line) {
        Mend::Again { args, note } => {
            assert!(Cli::try_parse_from(&args).is_ok(), "{args:?}");
            (args.get(1..).unwrap_or_default().join(" "), note)
        }
        Mend::Fix(text) => panic!("`{line}` was refused: {text}"),
    }
}

fn fix(line: &str) -> String {
    match mended(line) {
        Mend::Fix(text) => text,
        Mend::Again { args, .. } => panic!("`{line}` ran as {args:?}"),
    }
}

#[test]
fn search_json_gives_the_json_form() {
    let cli = Cli::try_parse_from(args("search worm_plan --json")).unwrap();
    assert!(matches!(cli.verb, Some(Verb::Search { json: true, .. })));
}

#[test]
fn search_source_reads_the_library_part() {
    let (ran, note) = again("search belt_drive --source");
    assert_eq!(ran, "read std/drive.arcl belt_drive --source");
    assert!(note.contains("belongs to read"), "{note}");
}

#[test]
fn search_runs_without_a_library_scope() {
    for line in [
        "search gear --scope library",
        "search gear --scope=std",
        "search --scope all gear",
    ] {
        let (ran, note) = again(line);
        assert_eq!(ran, "search gear", "{line}");
        assert!(note.contains("std library and the language"), "{note}");
    }
}

#[test]
fn search_names_the_call_for_a_scope_it_does_not_cover() {
    let text = fix("search gear --scope project");
    assert!(text.contains("`arc search gear`"), "{text}");
    assert!(text.contains("`arc read <folder>`"), "{text}");
}

#[test]
fn background_runs_in_the_foreground() {
    let (ran, note) =
        again("render design/reducer.arcl --to png -o scratch/reducer.png --background");
    assert_eq!(
        ran,
        "render design/reducer.arcl --to png -o scratch/reducer.png"
    );
    assert!(note.contains("foreground"), "{note}");
}

#[test]
fn drawing_with_json_names_the_two_calls() {
    let text = fix("verify design/wb100.arcl --drawing outputs/WB-100.dxf --json");
    assert!(text.contains("do not go together"), "{text}");
    assert!(
        text.contains("`arc verify design/wb100.arcl --json`"),
        "{text}"
    );
    assert!(
        text.contains("`arc verify design/wb100.arcl --drawing outputs/WB-100.dxf`"),
        "{text}"
    );
}

#[test]
fn against_with_sweep_names_the_two_calls() {
    let text = fix("verify part.arcl --against two-views.dxf --sweep x=1..2:1");
    assert!(
        text.contains("`arc verify part.arcl --against two-views.dxf`"),
        "{text}"
    );
    assert!(
        text.contains("`arc verify part.arcl --sweep x=1..2:1`"),
        "{text}"
    );
}

#[test]
fn change_with_the_kind_of_its_output_drops_to() {
    let (ran, note) =
        again("render uploads/plate.dwg --change scratch/plate.arql -o outputs/plate.dwg --to dwg");
    assert_eq!(
        ran,
        "render uploads/plate.dwg --change scratch/plate.arql -o outputs/plate.dwg"
    );
    assert!(note.contains("ending of -o"), "{note}");
}

#[test]
fn change_with_another_kind_is_told_the_ending_decides() {
    let text =
        fix("render uploads/plate.dwg --change scratch/plate.arql -o outputs/plate.dwg --to dxf");
    assert!(text.contains("-o ends with"), "{text}");
    assert!(
        text.contains(
            "`arc render uploads/plate.dwg --change scratch/plate.arql -o outputs/plate.dwg`"
        ),
        "{text}"
    );
}

#[test]
fn a_misspelt_command_names_the_right_one() {
    let text = fix("verfy design/part.arcl");
    assert!(text.contains("no command `verfy`"), "{text}");
    assert!(text.contains("`arc verify design/part.arcl`"), "{text}");
}

#[test]
fn a_command_from_another_tool_names_the_arc_one() {
    let text = fix("lint design/part.arcl");
    assert!(text.contains("`arc verify design/part.arcl`"), "{text}");
}

#[test]
fn a_flag_before_its_command_moves_after_it() {
    let (ran, note) = again("--json read design/part.arcl");
    assert_eq!(ran, "read design/part.arcl --json");
    assert!(note.contains("goes after `read`"), "{note}");
}

#[test]
fn a_flag_of_another_command_names_that_command() {
    let text = fix("read design/part.arcl --dossier pdf");
    assert!(text.contains("belongs to `arc render`"), "{text}");
    assert!(
        text.contains("`arc render design/part.arcl --dossier pdf`"),
        "{text}"
    );
}

#[test]
fn a_misspelt_flag_names_the_right_one() {
    let text = fix("read design/part.arcl --feilds path,value --json");
    assert!(
        text.contains("`arc read design/part.arcl --fields path,value --json`"),
        "{text}"
    );
}

#[test]
fn a_wrong_value_names_the_nearest() {
    let text = fix("render design/part.arcl --to pdff");
    assert!(
        text.contains("`arc render design/part.arcl --to pdf`"),
        "{text}"
    );
}

#[test]
fn every_fix_is_one_problem_line_and_one_fix_line() {
    for line in [
        "verfy x.arcl",
        "read x.arcl --to png",
        "verify x.arcl --drawing y.dxf --json",
        "render x.arcl --to pdff",
    ] {
        let text = fix(line);
        assert_eq!(text.lines().count(), 2, "{text}");
        assert!(
            text.lines().nth(1).unwrap().starts_with("    fix: "),
            "{text}"
        );
    }
}

#[test]
fn init_accepts_positional_kind_and_dir_and_flag_forms() {
    let dir = std::env::temp_dir().join(format!("arc_init_pos_{}", std::process::id()));
    let _removed = std::fs::remove_dir_all(&dir);
    let dir_str = dir.to_string_lossy().into_owned();

    let cli = Cli::try_parse_from(args(&format!("init drive {dir_str} --full"))).unwrap();
    let Some(Verb::Init(init_args)) = cli.verb else {
        panic!("expected Verb::Init");
    };
    let (out, ok) = super::super::init::run(init_args).unwrap();
    assert!(ok, "{out}");
    assert!(dir.join("drive.arcl").is_file(), "{out}");
    let _removed = std::fs::remove_dir_all(&dir);

    let dir2 = std::env::temp_dir().join(format!("arc_init_dirflag_{}", std::process::id()));
    let _removed = std::fs::remove_dir_all(&dir2);
    let dir2_str = dir2.to_string_lossy().into_owned();
    let cli2 = Cli::try_parse_from(args(&format!("init --kind bracket --dir {dir2_str}"))).unwrap();
    let Some(Verb::Init(init_args2)) = cli2.verb else {
        panic!("expected Verb::Init");
    };
    let (out2, ok2) = super::super::init::run(init_args2).unwrap();
    assert!(ok2, "{out2}");
    assert!(dir2.join("bracket.arcl").is_file(), "{out2}");
    let _removed = std::fs::remove_dir_all(&dir2);
}

#[test]
fn read_card_accepts_match_without_like_conflict() {
    let cli = Cli::try_parse_from(args("read std/material.arcl --card --match C45")).unwrap();
    assert!(matches!(cli.verb, Some(Verb::Read { card: true, .. })));
}

#[test]
fn unexpected_positional_on_subcommand_does_not_say_no_command() {
    let text = fix("init drive design extra");
    assert!(!text.contains("no command"), "{text}");
    assert!(text.contains("unexpected argument `extra`"), "{text}");
}

#[test]
fn read_accepts_fields_and_compact_together() {
    let cli = Cli::try_parse_from(args("read design/part.arcl --fields path,value --compact"))
        .expect("fields and compact should parse together");
    let Some(Verb::Read { filter, .. }) = cli.verb else {
        panic!("expected Verb::Read");
    };
    assert!(filter.compact);
    assert_eq!(filter.fields, ["path", "value"]);
}

#[test]
fn pack_list_and_add_subcommands_parse() {
    assert!(Cli::try_parse_from(args("pack list")).is_ok());
    assert!(Cli::try_parse_from(args("pack list --json --dir design")).is_ok());
    assert!(Cli::try_parse_from(args("pack add drivetrain")).is_ok());
    assert!(Cli::try_parse_from(args("pack add drivetrain --dir design")).is_ok());
}

#[test]
fn recovery_example_gives_subcommand_example() {
    let ex = super::recovery_example(&args("render --bad"));
    assert_eq!(ex, "arc render design/part.arcl --to dxf,pdf");
    let patch_ex = super::recovery_example(&args("patch --bad"));
    assert_eq!(
        patch_ex,
        "arc patch design/part.arcl --part main --set d=20mm"
    );
    let fallback = super::recovery_example(&args("unknowncmd"));
    assert_eq!(fallback, "arc --skill quick");
}

#[test]
fn elsewhere_never_suggests_unparseable_combined_flags() {
    let from_check = fix("check design/drive.arcl --m6-patch --agent");
    assert!(
        !from_check.contains("arc verify design/drive.arcl --m6-patch --agent"),
        "{from_check}"
    );
    assert!(
        from_check.contains("arc check design/drive.arcl --agent"),
        "{from_check}"
    );
    assert!(
        from_check.contains("arc verify design/drive.arcl --m6-patch"),
        "{from_check}"
    );
    assert_eq!(from_check.lines().count(), 2, "{from_check}");

    let from_verify = fix("verify design/drive.arcl --m6-patch --agent");
    assert!(
        !from_verify.contains("arc check design/drive.arcl --m6-patch --agent"),
        "{from_verify}"
    );
    assert!(
        from_verify.contains("arc verify design/drive.arcl --m6-patch"),
        "{from_verify}"
    );
    assert!(
        from_verify.contains("arc check design/drive.arcl --agent"),
        "{from_verify}"
    );
    assert_eq!(from_verify.lines().count(), 2, "{from_verify}");
}

#[test]
fn a_query_with_a_part_flag_is_shown_its_own_way_to_say_it() {
    let said = fix("query faces design/drive.arcl --part wheel");
    assert!(
        said.contains("`arc query faces design/drive.arcl wheel`"),
        "{said}"
    );
}

#[test]
fn a_package_call_runs_and_names_what_it_left_out() {
    let (ran, note) = again("render design/a.arcl --to pdf,dxf --package -o outputs");
    assert!(ran.contains("--package") && !ran.contains("--to"), "{ran}");
    assert!(note.contains("second call"), "{note}");
}

#[test]
fn a_command_that_moved_answers_with_one_line_saying_what_to_type() {
    let new = super::moved(&args("new plate demo")).unwrap();
    assert!(new.contains("arc init KIND DIR"), "{new}");
    assert!(new.contains("arc init --list"), "{new}");
    assert_eq!(new.lines().count(), 1, "{new}");
    let card = super::moved(&args("card --llm")).unwrap();
    assert!(card.contains("arc read std --card"), "{card}");
    assert_eq!(card.lines().count(), 1, "{card}");
    assert!(super::moved(&args("read std")).is_none());
}
