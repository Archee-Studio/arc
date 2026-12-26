use std::cell::Cell;

use arc_design::{Library, Value};

use super::{GeoShelf, HitKind, load_or_solve, store};
use crate::show::steps::{Order, Yard};
use crate::verify::miss::misses;

const SHAFT: &str = include_str!("../../tests/parts/shaft.arcl");

fn loaded(text: &str) -> Library {
    let owned = text.to_owned();
    Library::load("shaft.arcl", &|_| Some(owned.clone()))
        .unwrap_or_else(|_| panic!("the shaft reads"))
}

fn shelf() -> (tempfile::TempDir, GeoShelf) {
    let dir = tempfile::tempdir().unwrap_or_else(|_| panic!("a temp dir"));
    let shelf = GeoShelf::at(dir.path().join("verify"), 1 << 30);
    (dir, shelf)
}

fn cad_title(design: &arc_design::Design) -> Option<&str> {
    design.root.hint("cad", "title").and_then(Value::text)
}

fn cad_first_note(design: &arc_design::Design) -> Option<&str> {
    match design.root.hint("cad", "notes")? {
        Value::List(items) => items.first().and_then(Value::text),
        _ => None,
    }
}

fn with_cad_block(base: &str, title: &str, note: &str, dossier_rev: &str) -> String {
    let replaced = base.replace(
        "cad = { turn = -90 deg }",
        &format!(
            "cad = {{ turn = -90 deg, title = \"{title}\", notes = [\"{note}\"], tables = [{{ name = \"{title}\" }}] }}\n  dossier = {{ revision = \"{dossier_rev}\" }}"
        ),
    );
    assert_ne!(replaced, base, "expected cad line in shaft.arcl");
    replaced
}

#[test]
fn exact_hit_skips_order_and_miss_recomputation() {
    let (_dir, shelf) = shelf();
    let library = loaded(SHAFT);

    let (first, save_ctx) = load_or_solve(Some(&shelf), &library, None, &[])
        .unwrap_or_else(|err| panic!("first verify solve: {err:?}"));
    assert_eq!(first.hit, HitKind::Miss);
    assert!(first.cached_order.is_none());
    assert!(first.cached_misses.is_none());
    let order = Yard::new(&first.design, &first.bodies).order();
    let found_misses = misses(&first.bodies);
    let save_ctx = save_ctx.unwrap_or_else(|| panic!("save ctx present on miss"));
    store(
        save_ctx,
        &first.design,
        &first.bodies,
        &order,
        &found_misses,
    );

    let (second, save_ctx_2) = load_or_solve(Some(&shelf), &library, None, &[])
        .unwrap_or_else(|err| panic!("second verify solve: {err:?}"));
    assert_eq!(second.hit, HitKind::Exact);
    assert!(save_ctx_2.is_none());

    let order_calls = Cell::new(0usize);
    let miss_calls = Cell::new(0usize);
    let cached_order: Order = second.cached_order.unwrap_or_else(|| {
        order_calls.set(order_calls.get() + 1);
        Yard::new(&second.design, &second.bodies).order()
    });
    let cached_misses: Vec<String> = second.cached_misses.unwrap_or_else(|| {
        miss_calls.set(miss_calls.get() + 1);
        misses(&second.bodies)
    });

    assert_eq!(order_calls.get(), 0);
    assert_eq!(miss_calls.get(), 0);
    assert_eq!(cached_order, order);
    assert_eq!(cached_misses, found_misses);
    assert_eq!(second.bodies, first.bodies);
    assert_eq!(second.geo_hex, first.geo_hex);
}

#[test]
fn editing_vietnamese_notes_title_and_dossier_reuses_3d_cache() {
    let (_dir, shelf) = shelf();
    let v1 = with_cad_block(SHAFT, "Trục chính v1", "Ghi chú kỹ thuật ban đầu", "A");
    let v2 = with_cad_block(SHAFT, "Trục chính v2", "Ghi chú tiếng Việt cập nhật", "B");

    let lib1 = loaded(&v1);
    let (first, save_ctx) = load_or_solve(Some(&shelf), &lib1, None, &[])
        .unwrap_or_else(|err| panic!("v1 solve: {err:?}"));
    assert_eq!(first.hit, HitKind::Miss);
    assert_eq!(cad_title(&first.design), Some("Trục chính v1"));
    assert_eq!(
        cad_first_note(&first.design),
        Some("Ghi chú kỹ thuật ban đầu")
    );
    let order = Yard::new(&first.design, &first.bodies).order();
    let found_misses = misses(&first.bodies);
    store(
        save_ctx.unwrap_or_else(|| panic!("expected save ctx")),
        &first.design,
        &first.bodies,
        &order,
        &found_misses,
    );

    let lib2 = loaded(&v2);
    let (second, save_ctx_2) = load_or_solve(Some(&shelf), &lib2, None, &[])
        .unwrap_or_else(|err| panic!("v2 solve: {err:?}"));
    assert_eq!(second.hit, HitKind::GeoPatched);
    assert!(save_ctx_2.is_none());
    assert_eq!(second.geo_hex, first.geo_hex);
    assert_eq!(second.bodies, first.bodies);
    assert_eq!(second.cached_order, Some(order));
    assert_eq!(second.cached_misses, Some(found_misses));
    assert_eq!(cad_title(&second.design), Some("Trục chính v2"));
    assert_eq!(
        cad_first_note(&second.design),
        Some("Ghi chú tiếng Việt cập nhật")
    );
    let rev = second
        .design
        .root
        .hint("dossier", "revision")
        .and_then(Value::text);
    assert_eq!(rev, Some("B"));

    let (third, save_ctx_3) = load_or_solve(Some(&shelf), &lib2, None, &[])
        .unwrap_or_else(|err| panic!("v2 repeat solve: {err:?}"));
    assert_eq!(third.hit, HitKind::Exact);
    assert!(save_ctx_3.is_none());
    assert_eq!(cad_title(&third.design), Some("Trục chính v2"));
}

#[test]
fn geo_hex_mismatch_preserves_cache_file() {
    let (_dir, shelf) = shelf();
    let lib = loaded(SHAFT);
    let (_, save_ctx) = load_or_solve(Some(&shelf), &lib, None, &[])
        .unwrap_or_else(|err| panic!("initial solve: {err:?}"));
    let ctx = save_ctx.unwrap_or_else(|| panic!("expected save ctx"));
    let path = shelf.path(&ctx.key);
    let (first, save_first) = load_or_solve(Some(&shelf), &lib, None, &[])
        .unwrap_or_else(|err| panic!("cached solve: {err:?}"));
    assert_eq!(first.hit, HitKind::Miss);
    let order = Yard::new(&first.design, &first.bodies).order();
    let found_misses = misses(&first.bodies);
    store(
        save_first.unwrap_or_else(|| panic!("save ctx")),
        &first.design,
        &first.bodies,
        &order,
        &found_misses,
    );
    assert!(path.exists());
    assert!(shelf.get(&ctx.key, &"0".repeat(64)).is_none());
    assert!(path.exists());
}

#[test]
fn params_swaps_use_sorted_geo_cache_key() {
    let (_dir, shelf) = shelf();
    let lib = loaded(SHAFT);
    let start = SHAFT.find("2 mm").unwrap_or_else(|| panic!("edge value"));
    let swaps = [(arc_design::Spot { file: 0, start }, 0.003)];
    let (first, save_ctx) = load_or_solve(Some(&shelf), &lib, None, &swaps)
        .unwrap_or_else(|err| panic!("swapped solve: {err:?}"));
    assert_eq!(first.hit, HitKind::Miss);
    let order = Yard::new(&first.design, &first.bodies).order();
    let found_misses = misses(&first.bodies);
    store(
        save_ctx.unwrap_or_else(|| panic!("expected save ctx for swaps")),
        &first.design,
        &first.bodies,
        &order,
        &found_misses,
    );
    let (second, save_ctx_2) = load_or_solve(Some(&shelf), &lib, None, &swaps)
        .unwrap_or_else(|err| panic!("swapped repeat solve: {err:?}"));
    assert_eq!(second.hit, HitKind::Exact);
    assert!(save_ctx_2.is_none());

    let other_swaps = [(arc_design::Spot { file: 0, start }, 0.004)];
    let (third, save_ctx_3) = load_or_solve(Some(&shelf), &lib, None, &other_swaps)
        .unwrap_or_else(|err| panic!("different swaps solve: {err:?}"));
    assert_eq!(third.hit, HitKind::Miss);
    assert!(save_ctx_3.is_some());
}

#[test]
fn editing_3d_dimension_invalidates_geo_cache() {
    let (_dir, shelf) = shelf();
    let v1 = SHAFT.to_owned();
    let v2 = SHAFT.replace("length = 80 mm", "length = 95 mm");
    assert_ne!(v1, v2, "fixture must modify a 3D dimension");

    let lib1 = loaded(&v1);
    let (first, save_ctx) = load_or_solve(Some(&shelf), &lib1, None, &[])
        .unwrap_or_else(|err| panic!("v1 solve: {err:?}"));
    let order = Yard::new(&first.design, &first.bodies).order();
    let found_misses = misses(&first.bodies);
    store(
        save_ctx.unwrap_or_else(|| panic!("expected save ctx")),
        &first.design,
        &first.bodies,
        &order,
        &found_misses,
    );

    let lib2 = loaded(&v2);
    let (second, save_ctx_2) = load_or_solve(Some(&shelf), &lib2, None, &[])
        .unwrap_or_else(|err| panic!("v2 solve: {err:?}"));
    assert_eq!(second.hit, HitKind::Miss);
    assert!(save_ctx_2.is_some());
    assert_ne!(second.geo_hex, first.geo_hex);
    assert!(second.cached_order.is_none());
    assert!(second.cached_misses.is_none());
}

#[test]
fn error_inside_edited_cad_notes_is_not_masked_by_geo_cache() {
    let (_dir, shelf) = shelf();
    let v1 = with_cad_block(SHAFT, "OK", "Fine", "A");
    let lib1 = loaded(&v1);
    let (first, save_ctx) = load_or_solve(Some(&shelf), &lib1, None, &[])
        .unwrap_or_else(|err| panic!("v1 solve: {err:?}"));
    let order = Yard::new(&first.design, &first.bodies).order();
    let found_misses = misses(&first.bodies);
    store(
        save_ctx.unwrap_or_else(|| panic!("expected save ctx")),
        &first.design,
        &first.bodies,
        &order,
        &found_misses,
    );

    let broken = SHAFT.replace(
        "cad = { turn = -90 deg }",
        "cad = { turn = -90 deg, title = missing_symbol }",
    );
    assert_ne!(broken, SHAFT, "expected cad line in shaft.arcl");
    let lib2 = loaded(&broken);
    let res = load_or_solve(Some(&shelf), &lib2, None, &[]);
    assert!(res.is_err(), "error in cad block must surface");
}

#[test]
fn corrupted_cache_entry_is_dropped_and_recomputed() {
    let (_dir, shelf) = shelf();
    let lib = loaded(SHAFT);
    let (_, save_ctx) = load_or_solve(Some(&shelf), &lib, None, &[])
        .unwrap_or_else(|err| panic!("initial solve: {err:?}"));
    let ctx = save_ctx.unwrap_or_else(|| panic!("expected save ctx"));
    let path = shelf.path(&ctx.key);
    std::fs::create_dir_all(&shelf.dir).unwrap_or_else(|_| panic!("mkdir"));
    std::fs::write(&path, b"corrupt").unwrap_or_else(|_| panic!("write corrupt"));

    let (retry, save_ctx_2) = load_or_solve(Some(&shelf), &lib, None, &[])
        .unwrap_or_else(|err| panic!("retry solve: {err:?}"));
    assert_eq!(retry.hit, HitKind::Miss);
    assert!(save_ctx_2.is_some());
    assert!(!path.exists());
}
