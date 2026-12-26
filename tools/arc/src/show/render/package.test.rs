use super::{dxf_dimension_count, guard_dxf_dimensions};
use arc_design::{Design, Library, design as build_design};

fn design_from_src(src: &str) -> Design {
    let lib = Library::load("sample.arcl", &|name| {
        (name == "sample.arcl").then(|| src.to_owned())
    })
    .unwrap();
    let (built, _) = build_design(&lib, None).unwrap();
    built
}

#[test]
fn guard_rejects_zero_dim_dxf_unless_suppressed() {
    let empty = b"0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n0\nENDSEC\n0\nEOF\n";
    let with_dim = b"0\nSECTION\n2\nENTITIES\n0\nDIMENSION\n8\n0\n0\nENDSEC\n0\nEOF\n";
    assert_eq!(dxf_dimension_count(empty), 0);
    assert_eq!(dxf_dimension_count(with_dim), 1);
    let default_design = design_from_src(
        "arc 0.1.0\npart sample { body = block { length = 10 mm, width = 10 mm, height = 10 mm } }\n",
    );
    assert!(guard_dxf_dimensions("assembly", &default_design, empty).is_err());
    assert!(guard_dxf_dimensions("assembly", &default_design, with_dim).is_ok());
    let suppressed = design_from_src(
        "arc 0.1.0\npart sample {\n  body = block { length = 10 mm, width = 10 mm, height = 10 mm }\n  cad = { dims = false }\n}\n",
    );
    assert!(guard_dxf_dimensions("assembly", &suppressed, empty).is_ok());
}
