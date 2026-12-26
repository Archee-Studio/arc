use std::io::{Cursor, Read as _};

use arc_solid::{Leaf, Outline, Pose, Shape};
use zip::ZipArchive;

use super::{ThreemfError, threemf, verify_threemf_bytes};
use crate::{FINE, Skin, skin};

fn box_skin(lx: f64, ly: f64, lz: f64) -> Skin {
    let outline = Outline::polygon(&[(0.0, 0.0), (ly, 0.0), (ly, lz), (0.0, lz)]);
    let leaf = Leaf::new(
        "box",
        Shape::Extrude {
            outline,
            length: lx,
        },
        Pose::default(),
    );
    skin(&leaf, ly.hypot(lz), FINE)
}

#[test]
fn threemf_writes_valid_opc_zip_archive() {
    let parts = vec![("bracket".to_owned(), box_skin(40.0, 30.0, 20.0))];
    let bytes = threemf(&parts).unwrap();
    assert!(bytes.starts_with(b"PK\x03\x04"));
    let proof = verify_threemf_bytes(&bytes).unwrap();
    assert!(proof.passed);
    assert_eq!(proof.object_count, 1);
    assert!(proof.vertex_count >= 8);
    assert!(proof.face_count >= 12);

    let mut archive = ZipArchive::new(Cursor::new(&bytes)).unwrap();
    assert!(archive.by_name("[Content_Types].xml").is_ok());
    assert!(archive.by_name("_rels/.rels").is_ok());
    let mut model = String::new();
    archive
        .by_name("3D/3dmodel.model")
        .unwrap()
        .read_to_string(&mut model)
        .unwrap();
    assert!(model.contains("unit=\"millimeter\""));
}

#[test]
fn threemf_rejects_empty_mesh() {
    let err = threemf(&[]).unwrap_err();
    assert_eq!(err, ThreemfError::EmptyMesh);
}
