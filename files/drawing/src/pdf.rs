mod cmap;
mod curve;
mod draw;
mod syntax;
mod text;

use std::collections::{BTreeMap, HashMap};
use std::io::Read as _;
use std::path::Path;

use flate2::read::ZlibDecoder;

use self::cmap::CMap;
use self::draw::{FormData, Mat, Runner};
use self::syntax::{
    Cursor, Obj, Stream, decode_ascii_hex, find_bytes, is_delim, is_ws, rfind_bytes,
    unpack_obj_stream,
};
use crate::Broken;
use crate::ink::Drawing;

const PT_TO_MM: f64 = 25.4 / 72.0;
const MAX_DECOMPRESS: u64 = 64 * 1024 * 1024;

struct Doc {
    objects: HashMap<u32, Obj>,
    trailer: BTreeMap<String, Obj>,
}

impl Doc {
    fn resolve<'a>(&'a self, mut obj: &'a Obj) -> &'a Obj {
        for _ in 0..16 {
            match obj {
                Obj::Ref(num) => match self.objects.get(num) {
                    Some(target) => obj = target,
                    None => return obj,
                },
                other => return other,
            }
        }
        obj
    }

    fn dict_of<'a>(&'a self, obj: &'a Obj) -> Option<&'a BTreeMap<String, Obj>> {
        self.resolve(obj).as_dict()
    }

    fn decode_stream(&self, stream: &Stream) -> Result<Vec<u8>, String> {
        let mut data = stream.raw.clone();
        let filters: Vec<&str> = match stream.dict.get("Filter").map(|obj| self.resolve(obj)) {
            Some(Obj::Name(name)) => vec![name.as_str()],
            Some(Obj::Array(items)) => items
                .iter()
                .filter_map(|item| self.resolve(item).as_name())
                .collect(),
            _ => Vec::new(),
        };
        for filter in filters {
            match filter {
                "FlateDecode" | "Fl" => {
                    let decoder = ZlibDecoder::new(data.as_slice());
                    let mut out = Vec::new();
                    decoder
                        .take(MAX_DECOMPRESS)
                        .read_to_end(&mut out)
                        .map_err(|err| format!("FlateDecode failed: {err}"))?;
                    data = out;
                }
                "ASCIIHexDecode" | "AHx" => {
                    data = decode_ascii_hex(&data);
                }
                other => {
                    return Err(format!("unsupported PDF stream filter: {other}"));
                }
            }
        }
        Ok(data)
    }

    fn collect_cmaps(&self, resources: Option<&BTreeMap<String, Obj>>) -> BTreeMap<String, CMap> {
        let mut out = BTreeMap::new();
        let Some(fonts) = resources
            .and_then(|res| res.get("Font"))
            .and_then(|obj| self.dict_of(obj))
        else {
            return out;
        };
        for (name, obj) in fonts {
            let Some(font) = self.dict_of(obj) else {
                continue;
            };
            let Some(stream) = font
                .get("ToUnicode")
                .and_then(|u| self.resolve(u).as_stream())
            else {
                continue;
            };
            if let Ok(raw) = self.decode_stream(stream)
                && let Some(cmap) = CMap::parse(&raw)
            {
                out.insert(name.clone(), cmap);
            }
        }
        out
    }

    fn collect_forms(
        &self,
        resources: Option<&BTreeMap<String, Obj>>,
        depth: usize,
    ) -> BTreeMap<String, FormData> {
        let mut out = BTreeMap::new();
        if depth > 6 {
            return out;
        }
        let Some(xobjs) = resources
            .and_then(|res| res.get("XObject"))
            .and_then(|obj| self.dict_of(obj))
        else {
            return out;
        };
        for (name, obj) in xobjs {
            let Some(stream) = self.resolve(obj).as_stream() else {
                continue;
            };
            let is_form = stream
                .dict
                .get("Subtype")
                .and_then(|sub| self.resolve(sub).as_name())
                == Some("Form");
            if !is_form {
                continue;
            }
            let Ok(data) = self.decode_stream(stream) else {
                continue;
            };
            let matrix = stream
                .dict
                .get("Matrix")
                .and_then(|obj| self.resolve(obj).as_array())
                .and_then(read_matrix)
                .unwrap_or_else(Mat::identity);
            let inner_res = stream
                .dict
                .get("Resources")
                .and_then(|obj| self.dict_of(obj));
            let forms = self.collect_forms(inner_res, depth + 1);
            let cmaps = self.collect_cmaps(inner_res);
            out.insert(
                name.clone(),
                FormData {
                    data,
                    matrix,
                    forms,
                    cmaps,
                },
            );
        }
        out
    }

    fn merge_resources(
        &self,
        parent: Option<&BTreeMap<String, Obj>>,
        child: Option<&BTreeMap<String, Obj>>,
    ) -> Option<BTreeMap<String, Obj>> {
        match (parent, child) {
            (None, None) => None,
            (Some(p), None) => Some(p.clone()),
            (None, Some(c)) => Some(c.clone()),
            (Some(p), Some(c)) => {
                let mut merged = p.clone();
                for (key, value) in c {
                    if let (Some(prev), Some(next)) = (
                        merged.get(key).and_then(|obj| self.dict_of(obj)),
                        self.dict_of(value),
                    ) {
                        let mut sub = prev.clone();
                        for (sub_key, sub_val) in next {
                            sub.insert(sub_key.clone(), sub_val.clone());
                        }
                        merged.insert(key.clone(), Obj::Dict(sub));
                    } else {
                        merged.insert(key.clone(), value.clone());
                    }
                }
                Some(merged)
            }
        }
    }

    fn collect_pages<'a>(
        &'a self,
        node: &'a BTreeMap<String, Obj>,
        inherited: &Inherited<'a>,
        depth: usize,
        out: &mut Vec<(&'a BTreeMap<String, Obj>, Inherited<'a>)>,
    ) {
        if depth > 32 {
            return;
        }
        let own_res = node.get("Resources").and_then(|obj| self.dict_of(obj));
        let next = Inherited {
            media_box: node
                .get("MediaBox")
                .map(|obj| self.resolve(obj))
                .or(inherited.media_box),
            crop_box: node
                .get("CropBox")
                .map(|obj| self.resolve(obj))
                .or(inherited.crop_box),
            resources: self.merge_resources(inherited.resources.as_ref(), own_res),
        };
        if node.get("Type").and_then(|obj| self.resolve(obj).as_name()) == Some("Page") {
            out.push((node, next));
            return;
        }
        let Some(kids) = node
            .get("Kids")
            .and_then(|obj| self.resolve(obj).as_array())
        else {
            return;
        };
        for kid in kids {
            if let Some(kid_dict) = self.dict_of(kid) {
                self.collect_pages(kid_dict, &next, depth + 1, out);
            }
        }
    }

    fn page_contents(&self, page: &BTreeMap<String, Obj>) -> Result<Vec<u8>, String> {
        let Some(contents) = page.get("Contents").map(|obj| self.resolve(obj)) else {
            return Ok(Vec::new());
        };
        match contents {
            Obj::Stream(stream) => self.decode_stream(stream),
            Obj::Array(items) => {
                let mut combined = Vec::new();
                for item in items {
                    if let Some(stream) = self.resolve(item).as_stream() {
                        combined.extend(self.decode_stream(stream)?);
                        combined.push(b'\n');
                    }
                }
                Ok(combined)
            }
            _ => Ok(Vec::new()),
        }
    }
}

#[derive(Clone)]
struct Inherited<'a> {
    media_box: Option<&'a Obj>,
    crop_box: Option<&'a Obj>,
    resources: Option<BTreeMap<String, Obj>>,
}

fn read_matrix(items: &[Obj]) -> Option<Mat> {
    let vals: Vec<f64> = items.iter().take(6).filter_map(Obj::as_f64).collect();
    let [a, b, c, d, e, f] = *vals.as_slice() else {
        return None;
    };
    Some(Mat::new(a, b, c, d, e, f))
}

fn read_box(obj: Option<&Obj>) -> Option<[f64; 4]> {
    let items = obj?.as_array()?;
    let vals: Vec<f64> = items.iter().take(4).filter_map(Obj::as_f64).collect();
    let [x0, y0, x1, y1] = *vals.as_slice() else {
        return None;
    };
    Some([x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)])
}

fn parse_indirect_header(data: &[u8], pos: usize) -> Option<(u32, usize)> {
    let mut cursor = Cursor::new(data, pos);
    let num = cursor
        .read_word()
        .and_then(|word| std::str::from_utf8(word).ok())
        .and_then(|text| text.parse::<u32>().ok())?;
    let _gen = cursor
        .read_word()
        .and_then(|word| std::str::from_utf8(word).ok())
        .and_then(|text| text.parse::<u16>().ok())?;
    if cursor.read_word()? != b"obj" {
        return None;
    }
    Some((num, cursor.pos))
}

struct ScannedObjects {
    objects: HashMap<u32, Obj>,
    offsets: HashMap<u32, usize>,
    stream_order: Vec<(usize, u32)>,
}

fn scan_objects(data: &[u8]) -> ScannedObjects {
    let mut objects = HashMap::new();
    let mut offsets = HashMap::new();
    let mut stream_order = Vec::new();
    let mut pos = 0;
    while pos < data.len() {
        let Some(rel) = find_bytes(data.get(pos..).unwrap_or(&[]), b"obj") else {
            break;
        };
        let marker = pos + rel;
        let before_ok = marker
            .checked_sub(1)
            .and_then(|idx| data.get(idx))
            .is_none_or(|byte| is_ws(*byte));
        let after_ok = data
            .get(marker + 3)
            .is_none_or(|byte| is_ws(*byte) || is_delim(*byte));
        if before_ok && after_ok {
            let line_start = data
                .get(..marker)
                .and_then(|head| head.iter().rposition(|byte| matches!(*byte, b'\n' | b'\r')))
                .map_or(0, |idx| idx + 1);
            if let Some((num, body_start)) = parse_indirect_header(data, line_start)
                && body_start == marker + 3
            {
                let mut cursor = Cursor::new(data, body_start);
                if let Some(obj) = cursor.read_obj(0) {
                    if obj
                        .as_stream()
                        .and_then(|stream| stream.dict.get("Type"))
                        .and_then(Obj::as_name)
                        == Some("ObjStm")
                    {
                        stream_order.push((line_start, num));
                    }
                    offsets.insert(num, line_start);
                    objects.insert(num, obj);
                    pos = cursor.pos.max(marker + 3);
                    continue;
                }
            }
        }
        pos = marker + 3;
    }
    ScannedObjects {
        objects,
        offsets,
        stream_order,
    }
}

fn find_trailer(data: &[u8], objects: &HashMap<u32, Obj>) -> BTreeMap<String, Obj> {
    if let Some(pos) = rfind_bytes(data, b"trailer") {
        let mut cursor = Cursor::new(data, pos + 7);
        if let Some(Obj::Dict(dict)) = cursor.read_obj(0) {
            return dict;
        }
    }
    if let Some(pos) = rfind_bytes(data, b"startxref") {
        let mut cursor = Cursor::new(data, pos + 9);
        if let Some(offset) = cursor
            .read_word()
            .and_then(|word| std::str::from_utf8(word).ok())
            .and_then(|text| text.parse::<usize>().ok())
            && let Some((_, body_start)) = parse_indirect_header(data, offset)
        {
            let mut obj_cursor = Cursor::new(data, body_start);
            if let Some(Obj::Stream(stream)) = obj_cursor.read_obj(0) {
                return stream.dict;
            }
        }
    }
    for obj in objects.values() {
        if let Some(stream) = obj.as_stream()
            && stream.dict.get("Type").and_then(Obj::as_name) == Some("XRef")
            && stream.dict.contains_key("Root")
        {
            return stream.dict.clone();
        }
    }
    BTreeMap::new()
}

fn unpack_object_streams(
    doc: &mut Doc,
    offsets: &mut HashMap<u32, usize>,
    mut stream_order: Vec<(usize, u32)>,
) {
    stream_order.sort_by_key(|&(pos, num)| (pos, num));
    let streams: Vec<(usize, usize, usize, Vec<u8>)> = stream_order
        .into_iter()
        .filter_map(|(pos, num)| {
            let stream = doc.objects.get(&num)?.as_stream()?;
            if stream.dict.get("Type").and_then(Obj::as_name) != Some("ObjStm") {
                return None;
            }
            let count = stream.dict.get("N").and_then(Obj::as_usize)?;
            let first = stream.dict.get("First").and_then(Obj::as_usize)?;
            let raw = doc.decode_stream(stream).ok()?;
            Some((pos, count, first, raw))
        })
        .collect();
    for (pos, count, first, raw) in streams {
        for (num, obj) in unpack_obj_stream(&raw, count, first) {
            let newer = offsets.get(&num).is_none_or(|&prev| pos >= prev);
            if newer {
                offsets.insert(num, pos);
                doc.objects.insert(num, obj);
            }
        }
    }
}

fn find_root_catalog(doc: &Doc) -> Option<&BTreeMap<String, Obj>> {
    if let Some(root) = doc.trailer.get("Root").and_then(|obj| doc.dict_of(obj)) {
        return Some(root);
    }
    doc.objects.values().find_map(|obj| {
        let dict = obj.as_dict()?;
        let is_catalog = dict
            .get("Type")
            .and_then(|kind| doc.resolve(kind).as_name())
            == Some("Catalog");
        is_catalog.then_some(dict)
    })
}

fn parse_doc(data: &[u8]) -> Result<Doc, String> {
    let head = data.get(..data.len().min(1024)).unwrap_or(&[]);
    if find_bytes(head, b"%PDF-").is_none() {
        return Err("missing PDF header".to_owned());
    }
    let ScannedObjects {
        objects,
        mut offsets,
        stream_order,
    } = scan_objects(data);
    let trailer = find_trailer(data, &objects);
    if trailer.contains_key("Encrypt") {
        return Err("encrypted PDF is not supported".to_owned());
    }
    let mut doc = Doc { objects, trailer };
    unpack_object_streams(&mut doc, &mut offsets, stream_order);
    Ok(doc)
}

fn doc_pages(doc: &Doc) -> Vec<(&BTreeMap<String, Obj>, Inherited<'_>)> {
    let Some(catalog) = find_root_catalog(doc) else {
        return Vec::new();
    };
    let Some(pages_root) = catalog.get("Pages").and_then(|obj| doc.dict_of(obj)) else {
        return Vec::new();
    };
    let start = Inherited {
        media_box: None,
        crop_box: None,
        resources: None,
    };
    let mut pages = Vec::new();
    doc.collect_pages(pages_root, &start, 0, &mut pages);
    pages
}

pub(crate) struct PdfDoc {
    doc: Doc,
    page_count: usize,
}

impl PdfDoc {
    pub(crate) fn open(bytes: &[u8]) -> Result<Self, String> {
        let doc = parse_doc(bytes)?;
        let page_count = doc_pages(&doc).len();
        Ok(Self { doc, page_count })
    }

    #[must_use]
    pub(crate) const fn page_count(&self) -> usize {
        self.page_count
    }

    #[cfg(test)]
    pub(crate) fn read_page(&self, page_index: usize) -> Result<Drawing, Broken> {
        self.read_page_at(page_index, Path::new("<memory>.pdf"))
    }

    fn read_page_at(&self, page_index: usize, path: &Path) -> Result<Drawing, Broken> {
        let unread = |why: String| Broken::Unread {
            path: path.to_path_buf(),
            why,
        };
        let empty = |why: &str| Broken::Empty {
            path: path.to_path_buf(),
            why: why.to_owned(),
        };
        let pages = doc_pages(&self.doc);
        let (page, inherited) = pages
            .get(page_index)
            .ok_or_else(|| empty("PDF page index is out of range"))?;
        let user_unit = page
            .get("UserUnit")
            .map(|obj| self.doc.resolve(obj))
            .and_then(Obj::as_f64)
            .filter(|unit| *unit > 0.0)
            .unwrap_or(1.0);
        let scale = PT_TO_MM * user_unit;
        let [box_x, box_y, _, _] =
            read_box(inherited.crop_box.or(inherited.media_box)).unwrap_or([0.0; 4]);
        let base = Mat::new(scale, 0.0, 0.0, scale, -box_x * scale, -box_y * scale);
        let contents = self.doc.page_contents(page).map_err(unread)?;
        let resources = inherited.resources.as_ref();
        let forms = self.doc.collect_forms(resources, 0);
        let cmaps = self.doc.collect_cmaps(resources);
        let mut runner = Runner::new(base, &forms, &cmaps);
        runner.run(&contents, 0);
        let drawing = runner.finish();
        if drawing.strokes.is_empty() {
            return Err(empty("PDF page has no vector strokes"));
        }
        Ok(drawing)
    }
}

pub fn page_count(bytes: &[u8]) -> usize {
    PdfDoc::open(bytes).map_or(0, |pdf| pdf.page_count())
}

fn read_bytes_page(bytes: &[u8], page_index: usize, path: &Path) -> Result<Drawing, Broken> {
    let pdf = PdfDoc::open(bytes).map_err(|why| Broken::Unread {
        path: path.to_path_buf(),
        why,
    })?;
    pdf.read_page_at(page_index, path)
}

pub(crate) fn read_page(bytes: &[u8], page_index: usize) -> Result<Drawing, Broken> {
    read_bytes_page(bytes, page_index, Path::new("<memory>.pdf"))
}

pub(crate) fn read(path: &Path) -> Result<Drawing, Broken> {
    let data = std::fs::read(path).map_err(|err| Broken::Unread {
        path: path.to_path_buf(),
        why: err.to_string(),
    })?;
    read_bytes_page(&data, 0, path)
}

#[cfg(test)]
#[path = "pdf.test.rs"]
mod tests;
