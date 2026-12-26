use super::{
    VtkCell, VtkCellKind, VtkError, VtkField, VtkMesh, VtkTensor, VtkVector, export_legacy_vtk,
    export_vtu_xml,
};

fn unit_tetra_mesh() -> VtkMesh {
    let mut mesh = VtkMesh::new("Archee bracket stress");
    mesh.add_point(0.0, 0.0, 0.0);
    mesh.add_point(1.0, 0.0, 0.0);
    mesh.add_point(0.0, 1.0, 0.0);
    mesh.add_point(0.0, 0.0, 1.0);
    mesh.add_cell(VtkCell::tetra(0, 1, 2, 3));
    let stress = VtkTensor::new(120.0, -30.0, 10.0, 25.0, 0.0, -5.0);
    mesh.add_point_field(VtkField::Scalar {
        name: "von_mises_MPa".to_owned(),
        values: vec![stress.von_mises(), 95.5, 42.25, -0.0],
    });
    mesh.add_point_field(VtkField::Scalar {
        name: "temperature_C".to_owned(),
        values: vec![22.0, 45.0, 38.5, 29.0],
    });
    mesh.add_point_field(VtkField::Vector {
        name: "displacement_mm".to_owned(),
        values: vec![
            VtkVector::new(0.0, 0.0, 0.0),
            VtkVector::new(0.012, -0.004, 0.001),
            VtkVector::new(-0.002, 0.009, 0.0),
            VtkVector::new(0.0, 0.0, 0.015),
        ],
    });
    mesh.add_point_field(VtkField::Tensor {
        name: "cauchy_stress_MPa".to_owned(),
        values: vec![stress; 4],
    });
    mesh.add_cell_field(VtkField::Scalar {
        name: "safety_factor".to_owned(),
        values: vec![2.35],
    });
    mesh
}

#[test]
fn cell_kind_codes_and_node_counts_match_kitware_spec() {
    let cases = [
        (VtkCellKind::Line, 3u8, 2usize, "VTK_LINE"),
        (VtkCellKind::Triangle, 5, 3, "VTK_TRIANGLE"),
        (VtkCellKind::Quad, 9, 4, "VTK_QUAD"),
        (VtkCellKind::Tetra, 10, 4, "VTK_TETRA"),
        (VtkCellKind::Hexahedron, 12, 8, "VTK_HEXAHEDRON"),
        (VtkCellKind::Wedge, 13, 6, "VTK_WEDGE"),
        (VtkCellKind::Pyramid, 14, 5, "VTK_PYRAMID"),
    ];
    for (kind, code, nodes, label) in cases {
        assert_eq!(kind.code(), code);
        assert_eq!(kind.expected_nodes(), nodes);
        assert_eq!(kind.label(), label);
    }
}

#[test]
fn symmetric_tensor_matrix_and_von_mises_match_mechanics() {
    let uniaxial = VtkTensor::new(250.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    assert!((uniaxial.von_mises() - 250.0).abs() < 1e-12);
    let pure_shear = VtkTensor::new(0.0, 0.0, 0.0, 100.0, 0.0, 0.0);
    assert!((pure_shear.von_mises() - 3.0_f64.sqrt() * 100.0).abs() < 1e-12);
    let general = VtkTensor::new(10.0, 20.0, 30.0, 1.0, 2.0, 3.0);
    assert_eq!(
        general.to_matrix_9(),
        [10.0, 1.0, 3.0, 1.0, 20.0, 2.0, 3.0, 2.0, 30.0]
    );
}

#[test]
fn legacy_vtk_exports_header_fields_and_secondary_field_data() {
    let mesh = unit_tetra_mesh();
    let vtk = export_legacy_vtk(&mesh).unwrap();
    assert!(vtk.starts_with(
        "# vtk DataFile Version 3.0\nArchee bracket stress\nASCII\nDATASET UNSTRUCTURED_GRID\n"
    ));
    assert!(vtk.contains("POINTS 4 double\n"));
    assert!(vtk.contains("CELLS 1 5\n4 0 1 2 3\n"));
    assert!(vtk.contains("CELL_TYPES 1\n10\n"));
    assert!(vtk.contains("POINT_DATA 4\n"));
    assert!(vtk.contains("SCALARS von_mises_MPa double 1\nLOOKUP_TABLE default\n"));
    assert!(vtk.contains("VECTORS displacement_mm double\n"));
    assert!(vtk.contains("TENSORS cauchy_stress_MPa double\n"));
    assert!(vtk.contains("120 25 -5\n25 -30 0\n-5 0 10\n"));
    assert!(vtk.contains("FIELD FieldData 1\ntemperature_C 1 4 double\n"));
    assert!(
        vtk.contains("CELL_DATA 1\nSCALARS safety_factor double 1\nLOOKUP_TABLE default\n2.35\n")
    );
    assert!(!vtk.contains("\n-0\n"));
}

#[test]
fn vtu_xml_exports_all_cell_types_and_cumulative_offsets() {
    let mut mesh = VtkMesh::new("Mixed elements");
    for &(x, y, z) in &[
        (0.0, 0.0, 0.0),
        (1.0, 0.0, 0.0),
        (1.0, 1.0, 0.0),
        (0.0, 1.0, 0.0),
        (0.0, 0.0, 1.0),
        (1.0, 0.0, 1.0),
        (1.0, 1.0, 1.0),
        (0.0, 1.0, 1.0),
    ] {
        mesh.add_point(x, y, z);
    }
    mesh.add_cell(VtkCell::line(0, 1));
    mesh.add_cell(VtkCell::triangle(0, 1, 2));
    mesh.add_cell(VtkCell::quad(0, 1, 2, 3));
    mesh.add_cell(VtkCell::tetra(0, 1, 2, 4));
    mesh.add_cell(VtkCell::hexahedron([0, 1, 2, 3, 4, 5, 6, 7]));
    mesh.add_cell(VtkCell::wedge([0, 1, 2, 4, 5, 6]));
    mesh.add_cell(VtkCell::pyramid([0, 1, 2, 3, 4]));
    mesh.add_cell_field(VtkField::Scalar {
        name: "elem&id<1>".to_owned(),
        values: vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0],
    });
    let vtu = export_vtu_xml(&mesh).unwrap();
    assert!(vtu.starts_with("<?xml version=\"1.0\"?>\n<VTKFile type=\"UnstructuredGrid\" version=\"0.1\" byte_order=\"LittleEndian\">\n"));
    assert!(vtu.contains("<Piece NumberOfPoints=\"8\" NumberOfCells=\"7\">"));
    assert!(vtu.contains("Scalars=\"elem&amp;id&lt;1&gt;\""));
    assert!(vtu.contains("Name=\"elem&amp;id&lt;1&gt;\""));
    assert!(vtu.contains("          2\n          5\n          9\n          13\n          21\n          27\n          32\n"));
    assert!(vtu.contains("          3\n          5\n          9\n          10\n          12\n          13\n          14\n"));
}

#[test]
fn vtu_xml_exports_point_scalars_vectors_and_9_component_tensors() {
    let mesh = unit_tetra_mesh();
    let vtu = export_vtu_xml(&mesh).unwrap();
    assert!(vtu.contains(
        "Scalars=\"von_mises_MPa\" Vectors=\"displacement_mm\" Tensors=\"cauchy_stress_MPa\""
    ));
    assert!(vtu.contains("Name=\"displacement_mm\" NumberOfComponents=\"3\" format=\"ascii\""));
    assert!(vtu.contains("Name=\"cauchy_stress_MPa\" NumberOfComponents=\"9\" format=\"ascii\""));
    assert!(vtu.contains("120 25 -5 25 -30 0 -5 0 10"));
    assert!(vtu.contains("Name=\"safety_factor\" format=\"ascii\""));
}

#[test]
fn validation_rejects_malformed_meshes_and_fields() {
    assert_eq!(
        export_legacy_vtk(&VtkMesh::new("empty")),
        Err(VtkError::EmptyMesh)
    );

    let mut bad_coord = VtkMesh::new("nan");
    bad_coord.add_point(0.0, f64::NAN, 0.0);
    assert_eq!(
        bad_coord.validate(),
        Err(VtkError::InvalidCoordinate { point: 0 })
    );

    let mut bad_nodes = VtkMesh::new("nodes");
    bad_nodes.add_point(0.0, 0.0, 0.0);
    bad_nodes.add_point(1.0, 0.0, 0.0);
    bad_nodes.add_cell(VtkCell {
        kind: VtkCellKind::Triangle,
        nodes: vec![0, 1],
    });
    assert_eq!(
        bad_nodes.validate(),
        Err(VtkError::WrongNodeCount {
            cell: 0,
            kind: "VTK_TRIANGLE",
            expected: 3,
            got: 2,
        })
    );

    let mut out_of_range = VtkMesh::new("range");
    out_of_range.add_point(0.0, 0.0, 0.0);
    out_of_range.add_point(1.0, 0.0, 0.0);
    out_of_range.add_cell(VtkCell::line(0, 5));
    assert_eq!(
        out_of_range.validate(),
        Err(VtkError::NodeOutOfRange {
            cell: 0,
            node: 5,
            point_count: 2,
        })
    );

    let mut dup_node = VtkMesh::new("dup");
    dup_node.add_point(0.0, 0.0, 0.0);
    dup_node.add_point(1.0, 0.0, 0.0);
    dup_node.add_cell(VtkCell::line(0, 0));
    assert_eq!(
        dup_node.validate(),
        Err(VtkError::DuplicateNodeInCell { cell: 0, node: 0 })
    );

    let mut bad_field = unit_tetra_mesh();
    bad_field.add_point_field(VtkField::Scalar {
        name: "bad name".to_owned(),
        values: vec![1.0; 4],
    });
    assert!(matches!(
        bad_field.validate(),
        Err(VtkError::InvalidFieldName { .. })
    ));

    let mut dup_field = unit_tetra_mesh();
    dup_field.add_point_field(VtkField::Scalar {
        name: "temperature_C".to_owned(),
        values: vec![1.0; 4],
    });
    assert!(matches!(
        dup_field.validate(),
        Err(VtkError::DuplicateFieldName { .. })
    ));

    let mut bad_len = unit_tetra_mesh();
    bad_len.add_cell_field(VtkField::Scalar {
        name: "pressure".to_owned(),
        values: vec![1.0, 2.0],
    });
    assert!(matches!(
        bad_len.validate(),
        Err(VtkError::FieldLengthMismatch { .. })
    ));

    let mut bad_val = unit_tetra_mesh();
    bad_val.add_cell_field(VtkField::Scalar {
        name: "pressure".to_owned(),
        values: vec![f64::INFINITY],
    });
    assert!(matches!(
        bad_val.validate(),
        Err(VtkError::NonFiniteFieldValue { .. })
    ));
}

#[test]
fn legacy_title_is_single_line_utf8_capped_and_point_cloud_exports() {
    let long_title = format!("Line1\nLine2\t{}", "σ".repeat(200));
    let mut mesh = VtkMesh::new(long_title);
    mesh.add_point(1.5, -2.5, 3.25);
    mesh.add_point_field(VtkField::Scalar {
        name: "probe_K".to_owned(),
        values: vec![300.15],
    });
    let vtk = export_legacy_vtk(&mesh).unwrap();
    let mut lines = vtk.lines();
    assert_eq!(lines.next(), Some("# vtk DataFile Version 3.0"));
    let title = lines.next().unwrap();
    assert!(!title.contains('\n') && !title.contains('\r') && !title.contains('\t'));
    assert!(title.starts_with("Line1 Line2 "));
    assert!(title.len() <= 256);
    assert!(vtk.contains("CELLS 0 0\nCELL_TYPES 0\n"));
    let vtu = export_vtu_xml(&mesh).unwrap();
    assert!(vtu.contains("<Piece NumberOfPoints=\"1\" NumberOfCells=\"0\">"));
    assert!(vtu.contains("<CellData/>"));
}
