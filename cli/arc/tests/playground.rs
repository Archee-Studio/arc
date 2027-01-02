use arc_cli::args::{Command, parse_cli};
use arc_cli::cmd::playground::DEFAULT_PLAYGROUND_PORT;
use arc_cli::{EXIT_OK, EXIT_USAGE, run_cli};
use arc_sys::fs::MemFs;

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn playground_help_and_guide() {
    let mut fs = MemFs::new();
    let h = run_cli(&args(&["run", "--help"]), &mut fs);
    assert_eq!(h.exit_code, EXIT_OK);
    assert!(h.stdout.contains("arc run [FILE] [--with prove|fea|viewer|lsp|mcp]"), "{}", h.stdout);

    let top = run_cli(&args(&["--help"]), &mut fs);
    assert_eq!(top.exit_code, EXIT_OK);
    assert!(top.stdout.contains("run        execute"), "{}", top.stdout);

    let g = run_cli(&args(&["guide", "cli"]), &mut fs);
    assert_eq!(g.exit_code, EXIT_OK);
    assert!(g.stdout.contains("arc run"), "{}", g.stdout);
}

#[test]
fn playground_arg_parsing() {
    let parsed = parse_cli(&args(&["run", "foo.arcl", "--port", "4174", "--knobs", "knobs"]));
    let Ok(cli) = parsed else {
        assert!(parsed.is_ok(), "unexpected parse error: {parsed:?}");
        return;
    };
    assert!(matches!(
        cli.command,
        Command::Run(ref r)
            if r.file.as_deref() == Some("foo.arcl")
                && r.port == 4174
                && r.knobs.as_deref() == Some("knobs")
    ), "got {:?}", cli.command);

    let defaults = parse_cli(&args(&["run"]));
    let Ok(def_cli) = defaults else {
        assert!(defaults.is_ok(), "unexpected parse error: {defaults:?}");
        return;
    };
    assert!(matches!(
        def_cli.command,
        Command::Run(ref r)
            if r.file.is_none()
                && r.port == DEFAULT_PLAYGROUND_PORT
                && r.knobs.is_none()
    ), "got {:?}", def_cli.command);

    let eq_form = parse_cli(&args(&["run", "--port=4180", "--knobs=cfg", "bar.glb"]));
    let Ok(eq_cli) = eq_form else {
        assert!(eq_form.is_ok(), "unexpected parse error: {eq_form:?}");
        return;
    };
    assert!(matches!(
        eq_cli.command,
        Command::Run(ref r)
            if r.file.as_deref() == Some("bar.glb")
                && r.port == 4180
                && r.knobs.as_deref() == Some("cfg")
    ), "got {:?}", eq_cli.command);
}

#[test]
fn playground_arg_errors() {
    let mut fs = MemFs::new();
    let bad_port = run_cli(&args(&["run", "--port", "0"]), &mut fs);
    assert_eq!(bad_port.exit_code, EXIT_USAGE);

    let non_num = run_cli(&args(&["run", "--port", "abc"]), &mut fs);
    assert_eq!(non_num.exit_code, EXIT_USAGE);

    let unknown = run_cli(&args(&["run", "--host", "0.0.0.0"]), &mut fs);
    assert_eq!(unknown.exit_code, EXIT_USAGE);

    let extra = run_cli(&args(&["run", "a.arcl", "b.arcl"]), &mut fs);
    assert_eq!(extra.exit_code, EXIT_USAGE);
}
