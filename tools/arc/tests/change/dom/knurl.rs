use arc_geom::sheet::Mark;

use super::{Command, Path, read};

#[test]
fn every_knurl_line_is_grouped_with_its_part() {
    let dir = tempfile::tempdir().unwrap();
    for (name, body) in [
        (
            "breather_cap",
            "cad = { views = [\"front\", \"section_top\"] }\n  breather = vent { size = \"M16\" }",
        ),
        (
            "oil_gauge",
            "cad = { views = [\"front\", \"left\"] }\n  gauge = dipstick { size = \"M16x1.5\", depth = 90 mm }",
        ),
    ] {
        let file = dir.path().join(format!("{name}.arcl"));
        let text = format!("arc 0.1.0\n\nuse std/accessory\n\npart {name} {{\n  {body}\n}}\n");
        std::fs::write(&file, text).unwrap();
        let out = file.with_extension("dxf");
        let done = Command::new(env!("CARGO_BIN_EXE_arc"))
            .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")))
            .args(["render", file.to_str().unwrap(), "--to", "dxf", "-o"])
            .arg(&out)
            .output()
            .unwrap();
        assert!(done.status.success(), "{done:?}");
        let sheet = read(&out, Some("Model"));
        let slanted: Vec<&String> = sheet
            .entities()
            .filter(|item| sheet.layers[usize::try_from(item.look.layer).unwrap()].name == "THIN")
            .filter(|item| {
                matches!(&item.mark, Mark::Line([ax, ay, bx, by])
                    if (ax - bx).abs() > 0.05 && (ay - by).abs() > 0.05)
            })
            .map(|item| &item.look.handle)
            .collect();
        let loose = slanted
            .iter()
            .filter(|own| !sheet.bundles.iter().flatten().any(|held| held == **own));
        assert!(
            slanted.len() >= 4 && loose.count() == 0,
            "{name}: {slanted:?}"
        );
    }
}
