mod report;

use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;
use std::thread;

use acadrust::{DwgReader, DwgWriter, DxfReader, DxfWriter};
use arc::{Candidate, Column, Experiment, Form, Parameter};
use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3};
use pyo3::buffer::PyBuffer;
use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::*;

use report::{BatchBuffers, BatchMode};

pyo3::create_exception!(_native, ArcError, PyValueError);
pyo3::create_exception!(_native, RowFailure, ArcError);

type Input = (String, f64, String);

fn compute<T: Send>(py: Python<'_>, job: impl FnOnce() -> PyResult<T> + Send) -> PyResult<T> {
    py.detach(move || {
        thread::scope(|scope| {
            thread::Builder::new()
                .stack_size(64 << 20)
                .spawn_scoped(scope, job)?
                .join()
                .map_err(|_panic| PyRuntimeError::new_err("Arc worker failed"))?
        })
    })
}

fn parameters(inputs: Vec<Input>) -> Vec<Parameter> {
    inputs
        .into_iter()
        .map(|(path, value, unit)| Parameter { path, value, unit })
        .collect()
}

#[pyclass(frozen, module = "archee._native")]
struct Project(Arc<Experiment>);

#[pymethods]
impl Project {
    #[new]
    fn new(
        py: Python<'_>,
        file: String,
        rules: Vec<String>,
        part: Option<String>,
    ) -> PyResult<Self> {
        compute(py, move || {
            arc::init_pool();
            Experiment::open(file, &rules, part)
                .map(|it| Self(Arc::new(it)))
                .map_err(|err| ArcError::new_err(err.to_string()))
        })
    }

    fn with_rules(&self, py: Python<'_>, rules: Vec<String>) -> PyResult<Self> {
        compute(py, move || {
            self.0
                .with_rules(&rules)
                .map(|it| Self(Arc::new(it)))
                .map_err(|err| ArcError::new_err(err.to_string()))
        })
    }

    fn solve(&self, py: Python<'_>, inputs: Vec<Input>) -> PyResult<Model> {
        compute(py, move || {
            self.0
                .solve(parameters(inputs))
                .map(Model)
                .map_err(|err| ArcError::new_err(err.to_string()))
        })
    }

    #[expect(
        clippy::fn_params_excessive_bools,
        reason = "Python FFI bool parameter"
    )]
    #[pyo3(signature = (fixed, columns, outputs, strict = true))]
    fn batch(
        &self,
        py: Python<'_>,
        fixed: Vec<Input>,
        columns: Vec<(String, PyBuffer<f64>, String)>,
        outputs: Vec<(String, String)>,
        strict: bool,
    ) -> PyResult<BatchBuffers> {
        let mode = if strict {
            BatchMode::Strict
        } else {
            BatchMode::Lenient
        };
        let series = columns
            .into_iter()
            .map(|(path, buffer, unit)| {
                if buffer.dimensions() != 1 {
                    return Err(ArcError::new_err("expected one-dimensional input"));
                }
                Ok(Column {
                    path,
                    values: buffer.to_vec(py)?,
                    unit,
                })
            })
            .collect::<PyResult<Vec<_>>>()?;
        compute(py, move || {
            report::run_batch(&self.0, parameters(fixed), &series, &outputs, mode).map_err(
                |(row, msg)| match row {
                    Some(index) => RowFailure::new_err((index, msg)),
                    None => ArcError::new_err(msg),
                },
            )
        })
    }
}

#[pyclass(frozen, module = "archee._native")]
struct Model(Candidate);

#[pymethods]
impl Model {
    #[getter]
    fn passed(&self) -> bool {
        self.0.passed
    }

    #[getter]
    fn unchecked(&self) -> usize {
        self.0.unchecked
    }

    #[getter]
    fn json(&self) -> &str {
        &self.0.json
    }

    #[getter]
    fn problems(&self) -> Vec<(String, usize, String, String, String)> {
        self.0
            .problems
            .iter()
            .map(|p| {
                (
                    p.file.clone(),
                    p.line,
                    p.at.clone(),
                    p.message.clone(),
                    p.fix.clone(),
                )
            })
            .collect()
    }

    fn value(&self, path: &str, unit: &str) -> PyResult<f64> {
        self.0
            .value(path, unit)
            .map_err(|err| ArcError::new_err(err.to_string()))
    }

    fn diagnostics(&self) -> PyResult<String> {
        report::diagnostics_json(&self.0).map_err(ArcError::new_err)
    }

    fn bom(&self) -> PyResult<String> {
        report::bom_json(&self.0).map_err(ArcError::new_err)
    }

    fn mass_properties(&self) -> PyResult<String> {
        report::mass_properties_json(&self.0).map_err(ArcError::new_err)
    }

    fn clashes(&self) -> PyResult<String> {
        report::clashes_json(&self.0).map_err(ArcError::new_err)
    }

    fn prove(&self) -> PyResult<String> {
        report::proofs_json(&self.0).map_err(ArcError::new_err)
    }

    fn render(&self, py: Python<'_>, to: &str) -> PyResult<Vec<u8>> {
        let form = match to {
            "dxf" => Form::Dxf,
            "dwg" => Form::Dwg,
            "svg" => Form::Svg,
            "png" => Form::Png,
            "pdf" => Form::Pdf,
            "step" => Form::Step,
            "stl" => Form::Stl,
            "glb" => Form::Glb,
            "gltf" => Form::Gltf,
            "urdf" => Form::Urdf,
            "mjcf" => Form::Mjcf,
            "typ" => Form::Typ,
            _ => {
                return Err(ArcError::new_err(format!("unknown drawing format {to}")));
            }
        };
        compute(py, || {
            self.0
                .render(form)
                .map_err(|err| ArcError::new_err(err.to_string()))
        })
    }
}

fn convert_dwg_to_dxf(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if bytes.starts_with(b"%PDF") {
        return Err("expected DWG bytes, got PDF data".to_owned());
    }
    if bytes.len() < 6 || !bytes.starts_with(b"AC10") {
        return Err("expected DWG bytes (missing AC10xx header)".to_owned());
    }
    let mut doc = DwgReader::from_stream(Cursor::new(bytes.to_vec()))
        .read()
        .map_err(|err| format!("failed to read DWG: {err}"))?;
    arc_drawing::pictured(&mut doc);
    DxfWriter::new(&doc)
        .write_to_vec()
        .map_err(|err| format!("failed to write DXF: {err}"))
}

fn convert_dxf_to_dwg(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if bytes.is_empty() {
        return Err("expected DXF bytes, got empty input".to_owned());
    }
    if bytes.starts_with(b"%PDF") {
        return Err("expected DXF bytes, got PDF data".to_owned());
    }
    if bytes.starts_with(b"AC10") {
        return Err("expected DXF bytes, got DWG data".to_owned());
    }
    let doc = DxfReader::from_reader(Cursor::new(bytes.to_vec()))
        .and_then(DxfReader::read)
        .map_err(|err| format!("failed to read DXF: {err}"))?;
    DwgWriter::write_to_vec(&doc).map_err(|err| format!("failed to write DWG: {err}"))
}

fn probe_drawing_json(path: &str, kind: &str) -> Result<String, String> {
    let rows = arc_drawing::probe(Path::new(path), kind).ok_or_else(|| {
        format!("unknown probe kind `{kind}` (expected texts, dims, balloons, layers, or extents)")
    })??;
    serde_json::to_string(&rows).map_err(|err| format!("failed to serialize probe result: {err}"))
}

fn review_drawing_json(path: &str) -> Result<String, String> {
    let report = arc_drawing::review(Path::new(path)).map_err(|err| err.to_string())?;
    serde_json::to_string(&report)
        .map_err(|err| format!("failed to serialize review result: {err}"))
}

fn convert_step_to_glb(data: &[u8]) -> Result<Vec<u8>, String> {
    let step = arc_model::parse_step(data).map_err(|err| err.to_string())?;
    Ok(arc_model::step_preview_glb(&step))
}

fn convert_step_to_svg(data: &[u8]) -> Result<String, String> {
    let step = arc_model::parse_step(data).map_err(|err| err.to_string())?;
    Ok(arc_model::project_step_silhouette_svg(&step))
}

fn inspect_step_json(data: &[u8]) -> Result<String, String> {
    let step = arc_model::parse_step(data).map_err(|err| err.to_string())?;
    let mut planes = 0usize;
    let mut cylinders = Vec::new();
    for face in &step.faces {
        match face.kind {
            arc_model::StepFaceKind::Plane { .. } => planes += 1,
            arc_model::StepFaceKind::Cylinder {
                axis,
                radius,
                diameter,
            } => cylinders.push(serde_json::json!({
                "name": face.name,
                "origin": face.origin,
                "axis": axis,
                "radius": radius,
                "diameter": diameter,
            })),
        }
    }
    let body_bounds: Vec<_> = step
        .body_bounds
        .iter()
        .map(|(name, bounds)| {
            serde_json::json!({
                "name": name,
                "min": bounds.min,
                "max": bounds.max,
                "size": bounds.size(),
            })
        })
        .collect();
    let value = serde_json::json!({
        "schema": step.schema,
        "unit_scale_mm": step.unit_scale_mm,
        "products": step.products,
        "solids": step.solids,
        "bounds": {
            "min": step.bounds.min,
            "max": step.bounds.max,
            "size": step.bounds.size(),
        },
        "body_bounds": body_bounds,
        "faces": {
            "total": step.faces.len(),
            "planes": planes,
            "cylinders": cylinders.len(),
        },
        "cylinders": cylinders,
    });
    serde_json::to_string(&value).map_err(|err| format!("failed to serialize STEP summary: {err}"))
}

fn step_bounds_body(name: &str, bounds: arc_model::StepBounds) -> Body {
    let [dx, dy, dz] = bounds.size();
    let shape = Shape::Extrude {
        outline: Outline::polygon(&[(0.0, 0.0), (dy, 0.0), (dy, dz), (0.0, dz)]),
        length: dx,
    };
    let pose = Pose::shift(V3::new(bounds.min[0], bounds.min[1], bounds.min[2]));
    Body {
        path: name.to_owned(),
        leaves: vec![Leaf::new(name, shape, pose)],
    }
}

fn clash_step_json(a: &[u8], b: &[u8], allowance: f64) -> Result<String, String> {
    if !allowance.is_finite() || allowance < 0.0 {
        return Err("allowance must be a finite non-negative number".to_owned());
    }
    let first = arc_model::parse_step(a).map_err(|err| err.to_string())?;
    let second = arc_model::parse_step(b).map_err(|err| err.to_string())?;
    let bodies: Vec<Body> = if second.body_bounds.is_empty() {
        let name = second
            .products
            .first()
            .or_else(|| second.solids.first())
            .map_or("body", String::as_str);
        vec![step_bounds_body(name, second.bounds)]
    } else {
        second
            .body_bounds
            .iter()
            .map(|(name, bounds)| step_bounds_body(name, *bounds))
            .collect()
    };
    let clashes = arc_model::clash_step_bodies(&first, &bodies, allowance);
    serde_json::to_string(&clashes)
        .map_err(|err| format!("failed to serialize STEP clashes: {err}"))
}

#[pyfunction]
fn dwg_to_dxf(py: Python<'_>, bytes: &[u8]) -> PyResult<Vec<u8>> {
    let owned = bytes.to_vec();
    compute(py, move || {
        convert_dwg_to_dxf(&owned).map_err(ArcError::new_err)
    })
}

#[pyfunction]
fn dxf_to_dwg(py: Python<'_>, bytes: &[u8]) -> PyResult<Vec<u8>> {
    let owned = bytes.to_vec();
    compute(py, move || {
        convert_dxf_to_dwg(&owned).map_err(ArcError::new_err)
    })
}

#[pyfunction]
fn probe_drawing(py: Python<'_>, path: String, kind: String) -> PyResult<String> {
    compute(py, move || {
        probe_drawing_json(&path, &kind).map_err(ArcError::new_err)
    })
}

#[pyfunction]
fn review_drawing(py: Python<'_>, path: String) -> PyResult<String> {
    compute(py, move || {
        review_drawing_json(&path).map_err(ArcError::new_err)
    })
}

#[pyfunction]
fn step_to_glb(py: Python<'_>, data: &[u8]) -> PyResult<Vec<u8>> {
    let owned = data.to_vec();
    compute(py, move || {
        convert_step_to_glb(&owned).map_err(ArcError::new_err)
    })
}

#[pyfunction]
fn step_to_svg(py: Python<'_>, data: &[u8]) -> PyResult<String> {
    let owned = data.to_vec();
    compute(py, move || {
        convert_step_to_svg(&owned).map_err(ArcError::new_err)
    })
}

#[pyfunction]
fn inspect_step(py: Python<'_>, data: &[u8]) -> PyResult<String> {
    let owned = data.to_vec();
    compute(py, move || {
        inspect_step_json(&owned).map_err(ArcError::new_err)
    })
}

#[pyfunction]
fn clash_step(py: Python<'_>, a: &[u8], b: &[u8], allowance: f64) -> PyResult<String> {
    let first = a.to_vec();
    let second = b.to_vec();
    compute(py, move || {
        clash_step_json(&first, &second, allowance).map_err(ArcError::new_err)
    })
}

#[pyfunction]
fn search(py: Python<'_>, query: String) -> PyResult<String> {
    compute(py, move || {
        let words = query
            .split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        arc::search_json(&words).map_err(|err| ArcError::new_err(err.to_string()))
    })
}

#[pymodule]
fn _native(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add("ArcError", module.py().get_type::<ArcError>())?;
    module.add("RowFailure", module.py().get_type::<RowFailure>())?;
    module.add_class::<Project>()?;
    module.add_class::<Model>()?;
    module.add_function(wrap_pyfunction!(dwg_to_dxf, module)?)?;
    module.add_function(wrap_pyfunction!(dxf_to_dwg, module)?)?;
    module.add_function(wrap_pyfunction!(probe_drawing, module)?)?;
    module.add_function(wrap_pyfunction!(review_drawing, module)?)?;
    module.add_function(wrap_pyfunction!(step_to_glb, module)?)?;
    module.add_function(wrap_pyfunction!(step_to_svg, module)?)?;
    module.add_function(wrap_pyfunction!(inspect_step, module)?)?;
    module.add_function(wrap_pyfunction!(clash_step, module)?)?;
    module.add_function(wrap_pyfunction!(search, module)?)?;
    Ok(())
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
