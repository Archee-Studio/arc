use arc_design::Library;

use super::{Job, Piece, Run, Speech, write};

fn text_of(runs: &[Run]) -> String {
    runs.iter()
        .filter_map(|run| match run {
            Run::Text(text) => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn vietnamese_job_tables_and_leads_localize_headers() {
    let src = "arc 0.1.0\npart rig {}\n";
    let library = Library::load("rig.arcl", &|_| Some(src.to_owned())).unwrap();
    let design = arc_design::design(&library, Some("rig")).unwrap().0;
    let body = "\
# Rig

| Need | Must hold | Given by | Shown by |
| --- | --- | --- | --- |
| N1 | holds | assumed | check |

| Function | Done by |
| --- | --- |
| drive | motor |

| Duty | Value |
| --- | --- |
| continuous | 24 h |

Out of scope: motor and frame.

## Duty

Duty: steady load.

## Open

- pending item
";
    let mut vi = Job::default();
    write((&design.root, Speech { foreign: true }), body, &mut vi);
    let vi_heads: Vec<Vec<String>> = vi
        .before
        .iter()
        .filter_map(|piece| match piece {
            Piece::Table(table) => Some(table.heads.iter().map(|c| text_of(c)).collect()),
            _ => None,
        })
        .collect();
    assert_eq!(
        vi_heads,
        vec![
            vec!["Yêu cầu", "Bắt buộc đạt", "Nguồn", "Kiểm chứng"],
            vec!["Chức năng", "Thực hiện bởi"],
            vec!["Chế độ làm việc", "Đại lượng"],
        ]
    );
    let vi_texts: Vec<String> = vi
        .before
        .iter()
        .filter_map(|piece| match piece {
            Piece::Text(runs) => Some(text_of(runs)),
            _ => None,
        })
        .collect();
    assert_eq!(
        vi_texts,
        vec![
            "Ngoài phạm vi: motor and frame.",
            "Chế độ làm việc: steady load.",
        ]
    );
    assert!(
        vi.before
            .iter()
            .any(|p| matches!(p, Piece::Part(t) if t == "Chế độ làm việc"))
    );
    assert!(
        vi.after
            .iter()
            .any(|p| matches!(p, Piece::Part(t) if t == "Các vấn đề chưa chốt"))
    );

    let mut en = Job::default();
    write((&design.root, Speech { foreign: false }), body, &mut en);
    let en_heads: Vec<Vec<String>> = en
        .before
        .iter()
        .filter_map(|piece| match piece {
            Piece::Table(table) => Some(table.heads.iter().map(|c| text_of(c)).collect()),
            _ => None,
        })
        .collect();
    assert_eq!(
        en_heads[0],
        vec!["Need", "Must hold", "Given by", "Shown by"]
    );
    assert!(en.before.iter().any(
        |p| matches!(p, Piece::Text(runs) if text_of(runs) == "Out of scope: motor and frame.")
    ));
}

#[test]
fn dev_paths_and_duplicate_bullets_are_scrubbed_in_job_tables() {
    let src = "arc 0.1.0\npart rig {}\n";
    let library = Library::load("rig.arcl", &|_| Some(src.to_owned())).unwrap();
    let design = arc_design::design(&library, Some("rig")).unwrap().0;
    let body = "\
# Rig

| Need | Given by | Shown by |
| --- | --- | --- |
| N1 | file: uploads/input.pdf, page 2 | spec.arql, outputs/ |
| N2 | file: uploads/brief.pdf | cad.medium, split_housing, worm_line, gear_shaft |

## Open

- N5: same item.
- N5: same item.
- N5: other item.
";
    let mut vi = Job::default();
    write((&design.root, Speech { foreign: true }), body, &mut vi);
    let table = vi
        .before
        .iter()
        .find_map(|p| match p {
            Piece::Table(t) => Some(t),
            _ => None,
        })
        .unwrap();
    assert_eq!(text_of(&table.rows[0][1]), "Tài liệu đề bài, tr. 2");
    assert_eq!(
        text_of(&table.rows[0][2]),
        "kiểm tra ràng buộc, bản vẽ xuất"
    );
    assert_eq!(text_of(&table.rows[1][1]), "Tài liệu đề bài");
    assert_eq!(
        text_of(&table.rows[1][2]),
        "bôi trơn, vỏ hộp tách đôi, đường trục vít, trục bánh răng"
    );
    let points = vi
        .after
        .iter()
        .find_map(|p| match p {
            Piece::Points(ps) => Some(ps),
            _ => None,
        })
        .unwrap();
    assert_eq!(points.len(), 2);

    let en = super::source_text(
        Speech { foreign: false },
        "file: uploads/input.pdf, page 4; split_housing",
    );
    assert_eq!(en, "Source document, p. 4; split housing");
}

#[test]
fn numbered_steps_stay_apart_under_a_known_heading() {
    let src = "arc 0.1.0\n\npart drive {\n  d = 20 mm\n}\n";
    let library = arc_design::Library::load("drive.arcl", &|path| {
        (path == "drive.arcl").then(|| src.to_owned())
    })
    .unwrap();
    let design = arc_design::design(&library, None).unwrap().0;
    let mut job = Job::default();
    let body = "# Drive\n\n## Assembly order\n\n1. Press the wheel on.\n2. Close the box.\n";
    write((&design.root, Speech { foreign: true }), body, &mut job);
    assert!(matches!(&job.before[0], Piece::Part(title) if title == "Trình tự lắp ráp"));
    assert_eq!(job.before.len(), 3, "{:?}", job.before);
}
