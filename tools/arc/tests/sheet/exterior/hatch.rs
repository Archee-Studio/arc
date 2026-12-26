use std::fs;

fn loop_has(ring: &[(arc_cad::P2, f64)], p: arc_cad::P2) -> bool {
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .filter(|((a, _), (b, _))| {
            (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x).mul_add((p.y - a.y) / (b.y - a.y), a.x)
        })
        .count()
        % 2
        == 1
}

pub(super) fn compose_sheet(name: &str, text: &str) -> (arc_cad::Sheet, Vec<arc_cad::Note>) {
    let dir = crate::place::own(module_path!()).join(format!("ext_{name}"));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(format!("{name}.arcl")), text).unwrap();
    let made = arc::Record::read(&dir)
        .unwrap()
        .draw(&format!("{name}.arcl"), None, arc::Form::Svg)
        .unwrap();
    (made.sheet, made.notes)
}

pub(super) fn sheet_hatch_loops(sheet: &arc_cad::Sheet) -> Vec<&Vec<(arc_cad::P2, f64)>> {
    sheet
        .items
        .iter()
        .filter_map(|item| match item {
            arc_cad::Item::Hatch(h) => Some(&h.loops),
            _ => None,
        })
        .flatten()
        .collect()
}

pub(super) fn hatch_filled(loops: &[&Vec<(arc_cad::P2, f64)>], p: arc_cad::P2) -> bool {
    loops.iter().filter(|r| loop_has(r, p)).count() % 2 == 1
}
