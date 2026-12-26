#![cfg(test)]

use std::io::Cursor;

use acadrust::{CadDocument, DxfReader};
use arc_cad::{Sheet, dxf};
use arc_design::{Design, Library, bodies, design};
use arc_solid::Body;

mod asme19;
mod drafting;
mod iso1101;
mod iso128;
mod iso129;
mod iso286;
mod iso5457;
mod iso6410;
mod iso7200;
mod iso7573;
mod profiles;

pub(crate) fn load(text: &str) -> (Design, Vec<Body>) {
    let source = format!("arc 0.1.0\n\n{text}");
    let library = Library::load("test", &|_| Some(source.clone())).unwrap();
    let (built, _) = design(&library, None).unwrap();
    let made = bodies(&built.root).unwrap();
    (built, made)
}

pub(crate) fn dxf_doc(sheet: &Sheet) -> CadDocument {
    let bytes = dxf(sheet).unwrap();
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap()
}
