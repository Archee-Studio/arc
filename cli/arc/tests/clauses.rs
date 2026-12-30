use arc_cli::{EXIT_OK, run_cli};
use arc_sys::fs::{Fs, MemFs};

const BODY: &str = "    body = cylinder(d: 30 mm, length: 30 mm)\n";
const ENV: &str = "trait Env {\n    t: Temp\n    fn wall(x: Length) -> Length\n}\n";

fn told(word: &str, before: &str, members: &str) -> (i32, String) {
    let mut fs = MemFs::new();
    let lib = "use std.mcad.shape.{cylinder}\n\npart Hidden() {\n    body = cylinder(d: 3 mm, length: 3 mm)\n}\n";
    let source = format!("use std.mcad.shape.{{cylinder}}\n{before}\npub part Pin() {{\n{members}{BODY}}}\n");
    for (path, text) in [("lib.arcl", lib), ("pin.arcl", &source)] {
        let wrote = fs.write_atomic(path, text.as_bytes());
        assert!(wrote.is_ok(), "{wrote:?}");
    }
    let out = run_cli(&[word.to_owned(), "pin.arcl".to_owned()], &mut fs);
    (out.exit_code, out.stdout + &out.stderr)
}

fn refused(before: &str, members: &str, wanted: &str) {
    let (code, said) = told("check", before, members);
    assert!(code != EXIT_OK && said.contains(wanted), "{before}{members}\n{said}");
}

#[test]
fn a_rule_on_a_line_of_its_own_is_refused() {
    refused("", "    1 mm > 2 mm\n", "nothing checks `1 mm > 2 mm` on a line of its own; write `require 1 mm > 2 mm`");
    refused("fn f() -> Length {\n    1 mm > 2 mm\n    1 mm\n}", "    x = f()\n", "write `require");
    refused("test \"a\" {\n    1 mm > 2 mm\n    1 mm < 2 mm\n}", "", "write `require");
}

#[test]
fn a_layer_gives_what_its_trait_asks_for() {
    let layer = |body: &str| format!("{ENV}layer Lab: Env {{\n{body}\n}}");
    let wall = "    fn wall(x: Length) -> Length { x }";
    refused(&layer("    t = 293 K"), "", "`Lab` does not give `wall`, which `Env` asks for");
    refused(&layer(wall), "", "`Lab` does not give `t`");
    refused(&layer(&format!("    t = 293 K\n    zz = 3 mm\n{wall}")), "", "`Env` has no `zz`");
    refused(&layer("    t = 293 K\n    fn wall(x: Length, y: Length) -> Length { x }"), "", "takes 1 inputs in `Env` and 2 here");
    refused(&layer("    t = 293 K\n    fn wall(x: Mass) -> Length { 1 mm }"), "", "`wall` has");
    assert_eq!(told("check", &layer(&format!("    t = 293 K\n{wall}")), "").0, EXIT_OK);
    let warm = "type Warm = Temp require self > 300 K\ntrait Env { t: Warm }\nlayer Lab: Env { t = 293 K }\nfn g() -> Temp needs { Env } { t }";
    refused(warm, "    q = provide { Lab } { g() }\n", "`Warm` asks for `self > 300 K`");
}

#[test]
fn a_port_takes_the_values_it_states() {
    let bore = "type Pos = Length require self > 0 mm\nport Bore { d: Pos = 3 mm }";
    refused(bore, "    port a: Bore(3 kg)\n", "`d` of `Bore` is");
    refused(bore, "    port a: Bore(3 mm, 4 mm)\n", "`Bore` is given 2 inputs");
    refused(bore, "    port a: Bore(-3 mm)\n", "`Pos` asks for `self > 0 mm`");
    refused("port Bore { d: Length = 3 kg }", "", "`d` of `Bore` is");
    assert_eq!(told("check", bore, "    port a: Bore(9 mm)\n").0, EXIT_OK);
}

#[test]
fn an_enum_is_used_whole_and_by_its_own_names() {
    let with = |body: &str| format!("enum Side {{ Left, Right }}\nfn f(s: Side) -> Length {{ {body} }}");
    refused(&with("match s { .Left => 1 mm }"), "", "this `match` has no arm for `Right` of `Side`");
    refused(&with("match s { .Left => 1 mm, .Up => 2 mm, _ => 3 mm }"), "", "`Side` has no `Up`");
    refused(&with("if s == .Up { 1 mm } else { 2 mm }"), "", "`Side` has no `Up`");
    refused("enum Side { Left, Right }\nfn f() -> Side { .Up }", "", "`Side` has no `Up`");
    assert_eq!(told("check", &with("match s { .Left => 1 mm, _ => 2 mm }"), "").0, EXIT_OK);
}

#[test]
fn what_nothing_reads_is_refused() {
    refused("use lib.{Hidden}", "    q = Hidden()\n", "`Hidden` is private to its file");
    refused("", "    @soon\n", "nothing reads `@soon`");
    refused("fn f<X: Nowhere>(x: X) -> X { x }", "", "there is no trait `Nowhere` here");
    refused("enum Side { Left, Left }", "", "`Side` has `Left` twice");
    refused("fn f(a: Length, a: Length) -> Length { a }", "", "`f` has `a` twice");
    refused("port Bore { d: Length, d: Mass }", "", "`Bore` has `d` twice");
    refused("test \"a\" { true }\ntest \"a\" { true }", "", "this file has `a` twice");
}

#[test]
fn a_range_of_a_test_stays_inside_the_rule_of_its_type() {
    let big = "type Big = Length require self > 9 mm\ntest \"a\" (x: Big in 1 mm..20 mm) { x > 0 mm }";
    let (code, said) = told("test", big, "");
    assert!(code != EXIT_OK && said.contains("the range of `x` is too wide"), "{said}");
}
