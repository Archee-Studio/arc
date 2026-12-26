use super::{Model, parse};

fn read(end: &str, text: &str) -> Model {
    parse(end, text.as_bytes()).unwrap()
}

const OLD: &str = "$MeshFormat\n2.2 0 8\n$EndMeshFormat\n$PhysicalNames\n1\n3 1 \"block\"\n$EndPhysicalNames\n$Nodes\n4\n1 0 0 0\n2 10 0 0\n3 0 20 0\n4 0 0 30\n$EndNodes\n$Elements\n2\n1 15 2 0 1 1\n2 4 2 0 1 1 2 3 4\n$EndElements\n";

const NEW: &str = "$MeshFormat\n4.1 0 8\n$EndMeshFormat\n$Entities\n0 0 0 0\n$EndEntities\n$Nodes\n1 4 1 4\n3 1 0 4\n1\n2\n3\n4\n0 0 0\n10 0 0\n0 20 0\n0 0 30\n$EndNodes\n$Elements\n1 1 1 1\n3 1 4 1\n1 1 2 3 4\n$EndElements\n";

#[test]
fn both_versions_of_a_gmsh_mesh_give_the_same_size() {
    for text in [OLD, NEW] {
        let found = read("msh", text);
        assert_eq!(found.nodes, 4);
        assert_eq!(found.elements["4-node tetrahedron"], 1);
        assert_eq!(found.size(), Some([10.0, 20.0, 30.0]));
    }
    assert_eq!(read("msh", OLD).groups, ["block"]);
}

#[test]
fn a_mesh_arc_cannot_read_says_how_to_save_it() {
    for text in [OLD.replace("2.2 0", "4.0 0"), OLD.replace("2.2 0", "2.2 1")] {
        let said = parse("msh", text.as_bytes()).unwrap_err().to_string();
        assert!(said.contains("line 2") && said.contains("msh41"), "{said}");
    }
    let said = parse("msh", b"$MeshFormat\0").unwrap_err().to_string();
    assert!(said.contains("not text"), "{said}");
    let cut = OLD.split("$EndNodes").next().unwrap();
    assert!(parse("msh", cut.as_bytes()).is_err());
}

#[test]
fn a_nastran_deck_is_counted_in_every_field_form() {
    let text = "SOL 101 $ static\nCEND\nBEGIN BULK\nGRID    1               0.      0.      0.\nGRID,2,,10.,0.,1.+1\nGRID*   3                               2.5             -4.\n*       7.5-1\nCTRIA3  1       1       1       2       3\nMAT1    1       2.1+5           .3\nSPC1    1       123     1       2\nSPC1    1       123     3\nFORCE   1       2       0       10.     1.      0.      0.\nENDDATA\n";
    let found = read("bdf", text);
    assert_eq!(found.format, "Nastran deck, solution 101");
    assert_eq!(
        (found.nodes, found.materials, found.supports, found.loads),
        (3, 1, 1, 1)
    );
    assert_eq!(found.elements["CTRIA3"], 1);
    assert_eq!(found.size(), Some([10.0, 4.0, 10.0]));
}

#[test]
fn a_deck_that_takes_in_other_files_says_so() {
    let found = read("bdf", "SOL 144\nBEGIN BULK\nINCLUDE 'wing.blk'\nENDDATA\n");
    assert_eq!(found.others, ["wing.blk"]);
    assert!(found.told().contains("not opened: wing.blk"));
    assert!(parse("bdf", b"hello\n").is_err());
}

#[test]
fn an_ansys_archive_is_read_by_its_own_column_widths() {
    let node = |id: usize, x: f64, y: f64| format!("{id:9}{:9}{:9}{x:21.13}{y:21.13}\n", 0, 0);
    let mut text =
        "/PREP7\nET,        1,186\nNBLOCK,6,SOLID,         2,         2\n(3i9,6e21.13)\n"
            .to_owned();
    text += &node(1, -1.5, 0.0);
    text += &node(2, 1.5, 4.0);
    text += "N,R5.3,LOC,       -1,\nEBLOCK,19,SOLID,         1,         1\n(19i9)\n";
    let cells = [1, 1, 1, 1, 0, 0, 0, 0, 20, 0, 1, 1, 2, 1, 2, 1, 2, 1, 2];
    text.extend(cells.map(|value| format!("{value:9}")));
    text += "\n        1        2        1\n       -1\nMPDATA,R5.0, 1,EX  ,       1, 1, 7.0E+10,\nMPDATA,R5.0, 1,NUXY,       1, 1, 0.3,\n";
    let found = read("cdb", &text);
    assert_eq!((found.nodes, found.materials), (2, 1));
    assert_eq!(found.elements["ELEMENT186"], 1);
    assert_eq!(found.size(), Some([3.0, 4.0, 0.0]));
}
