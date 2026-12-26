use super::{Speech, disambiguate, open};
use crate::Open;
use crate::book::Book;
use crate::graph::Graph;
use crate::head::Heads;
use crate::judge;
use crate::page::{Page, titles};
use crate::piece::{Piece, Run};
use arc_design::Library;

#[test]
fn duplicate_drawing_titles_are_disambiguated_by_id() {
    let items = vec![
        (
            "Bánh răng".to_owned(),
            "40Cr".to_owned(),
            "r.pinion.dxf".to_owned(),
            "pinion".to_owned(),
        ),
        (
            "Bánh răng".to_owned(),
            "40Cr".to_owned(),
            "r.large.dxf".to_owned(),
            "large".to_owned(),
        ),
        (
            "Thân hộp".to_owned(),
            "GG20".to_owned(),
            "r.base.dxf".to_owned(),
            "base".to_owned(),
        ),
    ];
    let labels: Vec<String> = items.iter().map(|one| one.0.clone()).collect();
    let shown = disambiguate(&labels, &items, Speech { foreign: true });
    assert_eq!(
        shown,
        vec![
            "Bánh răng (bánh răng nhỏ)".to_owned(),
            "Bánh răng (large)".to_owned(),
            "Thân hộp".to_owned(),
        ]
    );
}

#[test]
fn open_items_render_as_grouped_two_column_table_not_gap_cards() {
    let src = "arc 0.1.0\npart rig {}\n";
    let library = Library::load("rig.arcl", &|_| Some(src.to_owned())).unwrap();
    let design = arc_design::design(&library, Some("rig")).unwrap().0;
    let speech = Speech { foreign: true };
    let graph = Graph::new(&design);
    let rows = judge::rows(&design, &graph, speech);
    let heads = Heads::of(&design.root, &graph, &rows);
    let page = Page {
        design: &design,
        graph: &graph,
        speech,
        rows: &rows,
        titles: titles(&design.root, &heads, speech),
        heads: &heads,
    };
    let mut book = Book::new(&page);
    let items = vec![
        Open {
            name: "Housing".to_owned(),
            why: "no bolt check".to_owned(),
        },
        Open {
            name: "Oil".to_owned(),
            why: "volume omitted".to_owned(),
        },
        Open {
            name: "Housing".to_owned(),
            why: "lid wall equals base".to_owned(),
        },
        Open {
            name: "Housing".to_owned(),
            why: "no bolt check".to_owned(),
        },
    ];
    open(&mut book, &items);
    assert!(book.pieces.iter().all(|p| !matches!(p, Piece::Gap(_))));
    let table = book
        .pieces
        .iter()
        .find_map(|p| match p {
            Piece::Table(t) => Some(t),
            _ => None,
        })
        .expect("expected 2-column open table");
    assert_eq!(table.wide, vec![3, 7]);
    let cell_text = |runs: &[Run]| {
        runs.iter()
            .filter_map(|r| match r {
                Run::Text(s) => Some(s.as_str()),
                _ => None,
            })
            .collect::<String>()
    };
    assert_eq!(
        table.heads.iter().map(|c| cell_text(c)).collect::<Vec<_>>(),
        vec!["Chủ đề", "Phạm vi chưa tính / giả định"]
    );
    let rendered: Vec<(String, String)> = table
        .rows
        .iter()
        .map(|r| (cell_text(&r[0]), cell_text(&r[1])))
        .collect();
    assert_eq!(
        rendered,
        vec![
            ("Vỏ hộp".to_owned(), "No bolt check.".to_owned()),
            (String::new(), "Lid wall equals base.".to_owned()),
            ("Dầu".to_owned(), "Volume omitted.".to_owned()),
        ]
    );
}
