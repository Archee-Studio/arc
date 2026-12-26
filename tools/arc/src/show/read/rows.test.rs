use std::fs;
use std::path::PathBuf;

use super::{Wish, rows};
use crate::folder::find::Broken;
use crate::show::read::pick::{Format, Pick};
use crate::show::read::{Prose, Tell, read};

fn fixture(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("arc_read_prose_{}_{tag}", std::process::id()));
    fs::create_dir_all(&dir).expect("create fixture dir");
    let path = dir.join("unit.arcl");
    let body = "arc 0.1.0\n\npart inner {\n  about = \"inner summary prose\"\n  source = \"handbook section 1.2\"\n  let signs = { width = \"b\" }\n  in width = 10 mm\n}\n\npart unit {\n  about = \"unit summary prose\"\n  source = \"handbook section 2.3\"\n  let signs = { length = \"l\" }\n  in length = 20 mm\n  sub = inner {}\n}\n";
    fs::write(&path, body).expect("write fixture");
    path
}

#[test]
fn subtree_read_omits_prose_facts_unless_requested_or_full() {
    let path = fixture("filter");
    let file = path.to_str().expect("utf8 path");
    let fields = vec!["path".to_owned(), "name".to_owned(), "text".to_owned()];

    let base_pick = Pick {
        fields: &fields,
        names: &[],
        like: &[],
        format: Format::Plain,
    };
    let base_wish = Wish {
        deep: true,
        hidden: true,
        why: false,
        prose: Prose::Hide,
    };
    let (default_out, ok) = rows(file, &["unit".to_owned()], base_wish, base_pick, None)
        .map_err(Broken::shown)
        .expect("default rows");
    assert!(ok);
    assert!(
        default_out.contains("unit.length\tlength\t20 mm"),
        "{default_out}"
    );
    assert!(
        default_out.contains("unit.sub.width\twidth\t10 mm"),
        "{default_out}"
    );
    assert!(!default_out.contains(".about\t"), "{default_out}");
    assert!(!default_out.contains(".source\t"), "{default_out}");
    assert!(!default_out.contains(".signs\t"), "{default_out}");

    let (plain_out, plain_ok) =
        read(file, &["unit".to_owned()], Tell::Why, None, Prose::Hide).expect("plain read");
    assert!(plain_ok);
    assert!(plain_out.contains("length = 20 mm"), "{plain_out}");
    assert!(!plain_out.contains("handbook section"), "{plain_out}");
    assert!(!plain_out.contains("summary prose"), "{plain_out}");
    assert!(!plain_out.contains("signs ="), "{plain_out}");

    let (leaf_about, leaf_ok) = rows(file, &["unit.about".to_owned()], base_wish, base_pick, None)
        .map_err(Broken::shown)
        .expect("leaf about");
    assert!(leaf_ok);
    assert!(leaf_about.contains("unit summary prose"), "{leaf_about}");

    let (leaf_source, leaf_source_ok) = read(
        file,
        &["unit.source".to_owned()],
        Tell::Why,
        None,
        Prose::Hide,
    )
    .expect("leaf source");
    assert!(leaf_source_ok);
    assert!(
        leaf_source.contains("handbook section 2.3"),
        "{leaf_source}"
    );

    let like_about = vec!["about".to_owned()];
    let match_pick = Pick {
        fields: &fields,
        names: &[],
        like: &like_about,
        format: Format::Plain,
    };
    let (matched, matched_ok) = rows(file, &["unit".to_owned()], base_wish, match_pick, None)
        .map_err(Broken::shown)
        .expect("match about");
    assert!(matched_ok);
    assert!(
        matched.contains("unit.about\tabout\tunit summary prose"),
        "{matched}"
    );
    assert!(!matched.contains(".source\t"), "{matched}");
    assert!(!matched.contains(".signs\t"), "{matched}");

    let full_wish = Wish {
        prose: Prose::Show,
        ..base_wish
    };
    let (full_out, full_ok) = rows(file, &["unit".to_owned()], full_wish, base_pick, None)
        .map_err(Broken::shown)
        .expect("full rows");
    assert!(full_ok);
    assert!(
        full_out.contains("unit.about\tabout\tunit summary prose"),
        "{full_out}"
    );
    assert!(
        full_out.contains("unit.source\tsource\thandbook section 2.3"),
        "{full_out}"
    );
    assert!(full_out.contains("unit.signs\tsigns\t"), "{full_out}");
    assert!(
        full_out.contains("unit.sub.source\tsource\thandbook section 1.2"),
        "{full_out}"
    );

    fs::remove_dir_all(path.parent().expect("fixture dir")).expect("remove fixture dir");
}
