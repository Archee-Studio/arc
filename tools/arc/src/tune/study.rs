use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use arc_design::{Design, Library, Spot, moved};
use arc_solid::Body;
use arc_syntax::unit;

use crate::Form;
use crate::FsStore;
use crate::LoadedProject;
use crate::Problem;
use crate::cli;
use crate::folder::find;
use crate::help::search;
use crate::show::render;
use crate::tune::params::{self, ParamInput};
use crate::verify::{Detail, Keep, Show, single};

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct StudyError(String);

impl From<String> for StudyError {
    fn from(message: String) -> Self {
        Self(message)
    }
}

#[derive(Debug)]
pub struct Experiment {
    project: LoadedProject,
    library: Library,
    file: String,
    part: Option<String>,
    inputs: OnceLock<Result<params::Index, String>>,
}

#[derive(Debug)]
pub struct Parameter {
    pub path: String,
    pub value: f64,
    pub unit: String,
}

#[derive(Debug)]
pub struct Column {
    pub path: String,
    pub unit: String,
    pub values: Vec<f64>,
}

#[derive(Debug)]
pub struct Candidate {
    source: Arc<Experiment>,
    design: Design,
    bodies: Vec<Body>,
    pub passed: bool,
    pub unchecked: usize,
    pub problems: Vec<Problem>,
    pub json: String,
}

impl Experiment {
    pub fn open(file: String, rules: &[String], part: Option<String>) -> Result<Self, StudyError> {
        let path = Path::new(&file);
        if path.is_dir()
            || path
                .file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("Arc.toml"))
        {
            return Err(StudyError(
                "pass one .arcl file; for a project directory or Arc.toml assembly, run `arc verify design/ --fast`"
                    .into(),
            ));
        }
        if !file.ends_with(".arcl") {
            return Err(StudyError(format!(
                "pass one .arcl file, got `{file}`; for a project directory or Arc.toml assembly, run `arc verify design/ --fast`"
            )));
        }
        let project =
            LoadedProject::load(Path::new(&file), rules, &FsStore).map_err(|err| err.shown())?;
        let library = project
            .library(&file)
            .map_err(|reports| find::shown(&reports))?;
        Ok(Self {
            project,
            library,
            file,
            part,
            inputs: OnceLock::new(),
        })
    }

    pub fn with_rules(&self, rules: &[String]) -> Result<Self, StudyError> {
        let mut project = self.project.clone();
        project.rules = crate::folder::project::collect_rules(
            &project.root,
            project.manifest.as_ref(),
            rules,
            &[],
            &FsStore,
        )
        .map_err(|err| err.shown())?;
        Ok(Self {
            project,
            library: self.library.clone(),
            file: self.file.clone(),
            part: self.part.clone(),
            inputs: OnceLock::new(),
        })
    }

    pub fn solve(self: &Arc<Self>, inputs: Vec<Parameter>) -> Result<Candidate, StudyError> {
        self.evaluate(&self.bind(inputs)?, Keep::Built)
    }

    pub fn samples<'a>(
        self: &'a Arc<Self>,
        fixed: Vec<Parameter>,
        columns: &'a [Column],
    ) -> Result<impl ExactSizeIterator<Item = Result<Candidate, StudyError>> + 'a, StudyError> {
        let size = columns
            .iter()
            .map(|column| column.values.len())
            .max()
            .unwrap_or(0);
        if size == 0
            || columns
                .iter()
                .any(|column| column.values.len() != size && column.values.len() != 1)
        {
            return Err(StudyError(
                "expected nonempty columns of equal length".into(),
            ));
        }
        let (scalars, vectors): (Vec<_>, Vec<_>) =
            columns.iter().partition(|column| column.values.len() == 1);
        let mut bindings = fixed;
        for column in scalars {
            let Some(&value) = column.values.first() else {
                return Err(StudyError("missing constant".into()));
            };
            bindings.push(Parameter {
                path: column.path.clone(),
                unit: column.unit.clone(),
                value,
            });
        }
        let offset = bindings.len();
        bindings.extend(vectors.iter().map(|column| Parameter {
            path: column.path.clone(),
            unit: column.unit.clone(),
            value: 1.0,
        }));
        let mut swaps = self.bind(bindings)?;
        let factors: Vec<_> = swaps.iter().skip(offset).map(|(_, scale)| *scale).collect();
        Ok((0..size).map(move |index| {
            for (((_, value), column), factor) in
                swaps.iter_mut().skip(offset).zip(&vectors).zip(&factors)
            {
                *value = column
                    .values
                    .get(index)
                    .ok_or_else(|| StudyError("missing sample".into()))?
                    * factor;
                if !value.is_finite() {
                    return Err(StudyError(format!("non-finite value for {}", column.path)));
                }
            }
            self.evaluate(&swaps, Keep::Sample)
        }))
    }

    fn bind(&self, inputs: Vec<Parameter>) -> Result<Vec<(Spot, f64)>, StudyError> {
        let mut seen = HashSet::with_capacity(inputs.len());
        let part = self.part.as_deref();
        let mut swaps = Vec::with_capacity(inputs.len());
        for Parameter { path, value, unit } in inputs {
            let study = self
                .inputs
                .get_or_init(|| params::study(&self.library, part).map(params::Index::new))
                .as_ref()
                .map_err(Clone::clone)?;
            let (spot, dims) = study.resolve(&path)?;
            if !seen.insert(spot) {
                return Err(StudyError(format!("duplicate input for {path}")));
            }
            if unit.trim().is_empty() && dims != [0; 5] {
                return Err(StudyError(format!("give a unit for {path}")));
            }
            let base = params::parse_entry(&path, ParamInput::Typed { value, unit }, dims)?;
            if !base.is_finite() {
                return Err(StudyError(format!("non-finite value for {path}")));
            }
            swaps.push((spot, base));
        }
        Ok(swaps)
    }

    fn evaluate(
        self: &Arc<Self>,
        swaps: &[(Spot, f64)],
        keep: Keep,
    ) -> Result<Candidate, StudyError> {
        let part = self.part.as_deref();
        let show = Show {
            policy: Default::default(),
            json: true,
            only: &[],
            detail: Detail::Full,
        };
        let result = single::check(
            &self.file,
            &self.project,
            &self.library,
            part,
            swaps,
            show,
            keep,
        )
        .map_err(|err| err.shown())?;
        let (design, bodies) = result
            .built
            .ok_or_else(|| StudyError("missing design".into()))?;
        Ok(Candidate {
            source: Arc::clone(self),
            design,
            bodies,
            passed: result.pass,
            unchecked: result.unchecked,
            problems: result.failed,
            json: result.text,
        })
    }
}

impl Candidate {
    pub fn value(&self, path: &str, scale: &str) -> Result<f64, StudyError> {
        let root = &self.design.root;
        let relative = path
            .strip_prefix(&root.path)
            .and_then(|s| s.strip_prefix('.'))
            .unwrap_or(path);
        let (parent, name) = relative.rsplit_once('.').unwrap_or(("", relative));
        let quantity = root
            .find(parent)
            .and_then(|node| node.fact(name))
            .and_then(arc_design::Value::number)
            .ok_or_else(|| StudyError(format!("no numeric fact at {path}")))?;
        let scale = scale.trim();
        if scale.is_empty() && quantity.dims == [0; 5] {
            return Ok(quantity.base);
        }
        if scale.is_empty() {
            return Err(StudyError(format!("give a unit for {path}")));
        }
        let target = unit(scale)
            .ok_or_else(|| StudyError(format!("give a valid unit for {path}: {scale}")))?;
        params::check_dims(path, quantity.dims, &target)?;
        let value = quantity.base / target.factor;
        if !value.is_finite() {
            return Err(StudyError(format!(
                "non-finite value for {path} in {scale}"
            )));
        }
        Ok(value)
    }

    pub fn render(&self, form: Form) -> Result<Vec<u8>, StudyError> {
        if form == Form::Typ {
            return Ok(render::report(
                &self.source.file,
                render::Dossier::Typ,
                &self.design,
                &self.bodies,
            )?);
        }
        Ok(render::draw((&self.design, &self.bodies), form, None, &|| {
            moved(&self.source.library, &self.design)
        })?
        .bytes)
    }
}

pub fn search_json(words: &[String]) -> Result<String, StudyError> {
    let (text, _) = search::search(words)?;
    Ok(cli::search::json(&text)?)
}
