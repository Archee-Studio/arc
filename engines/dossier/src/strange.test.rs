use arc_design::{Design, Library};

use super::{accented, english, strange};
use crate::piece::Piece;
use crate::proof::warns;
use crate::speech::Speech;
use crate::{Inputs, Sheets, paper};

const PLAN: &str = "arc 0.1.0

part sums {
  in pull = 4 kN given \"input.pdf page 2, option 7\"
  belt_side_force = 0.3 * pull
  check pull > 0 kN, \"the pull must be above zero\"
  check belt_side_force < 9 kN, \"too much pull for the belt\"
  LABELS
}

part drive {
  cad = { language = \"LANGUAGE\" }
  sums = sums {}
  body = block { length = 60 mm, width = 40 mm, height = 30 mm }
}
";

fn read(language: &str, labels: &str) -> Design {
    let text = PLAN.replace("LANGUAGE", language).replace("LABELS", labels);
    let library = Library::load("drive.arcl", &|_| Some(text.clone())).unwrap();
    arc_design::design(&library, None).unwrap().0
}

#[test]
fn english_left_in_a_report_of_another_language_is_named() {
    let found = strange(&read("vi", "")).join("; ");
    assert!(found.contains("the pull must be above zero"), "{found}");
    assert!(found.contains("belt_side_force"), "{found}");
    assert!(strange(&read("en", "")).is_empty());
}

#[test]
fn a_label_given_by_the_design_is_no_longer_named() {
    let found = strange(&read(
        "vi",
        "let labels = { belt_side_force = \"L\u{1ef1}c\" }",
    ));
    assert!(!found.join("; ").contains("belt_side_force"), "{found:?}");
}

#[test]
fn a_check_that_holds_is_never_worded_as_a_failure() {
    let design = read("en", "");
    let sheets = Sheets {
        made: Vec::new(),
        bought: Vec::new(),
    };
    let paper = paper(&Inputs {
        file: "drive.arcl",
        design: &design,
        bodies: &[],
        sheets: &sheets,
        studies: &[],
        open: &[],
        faults: &[],
        views: &[],
    });
    let said: Vec<&str> = paper
        .pieces
        .iter()
        .filter_map(|piece| match piece {
            Piece::Check(check) => Some(check.say.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(said, ["Guards against: Too much pull for the belt"]);
    let speech = Speech::of(&design.root);
    assert!(warns(speech, "Too thin to carry the load"));
    assert!(!warns(speech, "The pull must be above zero"));
    assert!(!warns(speech, "No play above 0.1 mm"));
}

#[test]
fn accents_left_in_an_english_report_are_named() {
    let text = PLAN
        .replace("LANGUAGE", "en")
        .replace("LABELS", "")
        .replace(
            "the pull must be above zero",
            "l\u{1ef1}c k\u{e9}o ph\u{1ea3}i l\u{1edb}n h\u{1a1}n kh\u{f4}ng",
        );
    let library = Library::load("drive.arcl", &|_| Some(text.clone())).unwrap();
    let design = arc_design::design(&library, None).unwrap().0;
    assert_eq!(strange(&design).len(), 1, "{:?}", strange(&design));
}

#[test]
fn sentences_of_other_languages_are_not_taken_for_english() {
    for text in [
        "Die Zugkraft liegt an der Kette in der Mitte an",
        "Der Motor ist in einem Kasten an der Wand",
        "Annahme: zwei Schichten am Tag, in der Aufgabe steht nichts",
        "Die Welle ist zu lang, also in zwei Lagern an beiden Enden",
        "De as is in het huis of op de vloer",
        "De riem is te kort of te slap in dit geval",
        "Het vermogen is over twee riemen verdeeld",
        "On choisit la courroie, or elle est trop courte",
        "On a pris un rendement de la courroie or le texte ne le dit pas",
        "Le moteur est sur le sol, on le voit dans le dessin",
        "El motor no es de la lista, a no ser que se pida",
        "No se da la carga en el texto, se toma la mayor",
        "La correa se cambia a las mil horas",
        "Man nimmt an, in Schicht 1 laeuft der Antrieb",
        "Een as in lagers of bussen",
        "On prend un facteur 1.2 or 1.3 suffit",
        "On note le couple en Nm",
        "Par de salida en el eje, no en el motor",
        "S\u{1ed1} v\u{f2}ng quay in tr\u{ea}n nh\u{e3}n \u{111}\u{1ed9}ng c\u{1a1}",
        "h\u{1ec7} s\u{1ed1} an to\u{e0}n c\u{1ee7}a tr\u{1ee5}c to",
        "tr\u{1ee5}c to h\u{1a1}n th\u{ec} an to\u{e0}n h\u{1a1}n",
        "L\u{1ef1}c k\u{e9}o tra theo b\u{1ea3}ng, an to\u{e0}n khi t\u{1ea3}i to",
    ] {
        assert!(!english(text), "{text}");
    }
}

#[test]
fn english_sentences_are_found_beside_other_languages() {
    for text in [
        "the motor stands a metre from the coupling",
        "belts inspected and replaced at 1500 h, below the calculated life",
        "a wheel bored and keyed for its seat on a line",
        "oil temperature must stay below 90 C",
        "the brief gives two shifts but no shift length",
        "the chain is in the middle of the drum",
        "loads are taken from the catalogue of the maker",
        "a fan on the motor",
        "the output shaft turns slowly",
        "housing wall thickness by casting practice",
        "steady load, no shocks in the brief",
    ] {
        assert!(english(text), "{text}");
    }
}

#[test]
fn a_report_in_a_language_without_a_dictionary_keeps_its_own_accents() {
    let said = "la fuerza de tracci\u{f3}n est\u{e1} m\u{e1}s all\u{e1} del l\u{ed}mite";
    let text = PLAN.replace("LABELS", "");
    let text = text.replace("the pull must be above zero", said);
    let read = |language: &str| {
        let text = text.replace("LANGUAGE", language);
        let library = Library::load("drive.arcl", &|_| Some(text.clone())).unwrap();
        strange(&arc_design::design(&library, None).unwrap().0).join("; ")
    };
    assert!(!read("es").contains(said) && read("es").contains("too much pull"));
    assert!(read("en").contains(said));
}

#[test]
fn a_name_with_accents_in_an_english_sentence_is_left_alone() {
    assert!(!accented(
        "table 2.4 on page 21 of the book by Tr\u{1ecb}nh Ch\u{1ea5}t and others"
    ));
}
