use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use arc_sys::fs::Fs;

use crate::back::emit::bom_emitter::BomEmitter;
use crate::back::emit::dossier_emitter::DossierEmitter;
use crate::back::emit::error::EmitError;
use crate::back::emit::ir_emitter::IrEmitter;
use crate::back::emit::types::{Artifact, ArtifactSet, EmitInput, ViewKind};
use crate::back::emit::wat_emitter::WatParametricEmitter;

pub trait ViewEmitter {
    fn kind(&self) -> ViewKind;

    fn emit(&self, input: &EmitInput<'_>) -> Result<Vec<Artifact>, EmitError>;
}

#[derive(Default)]
pub struct EmitRegistry {
    emitters: BTreeMap<ViewKind, Box<dyn ViewEmitter>>,
}

impl fmt::Debug for EmitRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kinds: Vec<ViewKind> = self.emitters.keys().copied().collect();
        f.debug_struct("EmitRegistry")
            .field("registered", &kinds)
            .finish()
    }
}

impl EmitRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self {
            emitters: BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn with_builtins() -> Self {
        let mut reg = Self::new();
        let _ = reg.emitters.insert(ViewKind::Ir, Box::new(IrEmitter::new()));
        let _ = reg
            .emitters
            .insert(ViewKind::Bom, Box::new(BomEmitter::new()));
        let _ = reg
            .emitters
            .insert(ViewKind::Doc, Box::new(DossierEmitter::new()));
        let _ = reg
            .emitters
            .insert(ViewKind::Wasm, Box::new(WatParametricEmitter::new()));
        reg
    }

    pub fn register(&mut self, emitter: Box<dyn ViewEmitter>) -> Result<(), EmitError> {
        let kind = emitter.kind();
        if self.emitters.contains_key(&kind) {
            return Err(EmitError::DuplicateEmitter(kind));
        }
        let _ = self.emitters.insert(kind, emitter);
        Ok(())
    }

    #[must_use]
    pub fn has_emitter(&self, kind: ViewKind) -> bool {
        self.emitters.contains_key(&kind)
    }

    #[must_use]
    pub fn registered_kinds(&self) -> Vec<ViewKind> {
        self.emitters.keys().copied().collect()
    }

    pub fn emit_views(
        &self,
        views: &[ViewKind],
        input: &EmitInput<'_>,
    ) -> Result<ArtifactSet, EmitError> {
        let unique: BTreeSet<ViewKind> = views.iter().copied().collect();
        let mut artifacts = Vec::new();
        for kind in unique {
            let emitter = self
                .emitters
                .get(&kind)
                .ok_or(EmitError::UnknownView(kind))?;
            let emitted = emitter.emit(input)?;
            artifacts.extend(emitted);
        }
        ArtifactSet::from_artifacts(artifacts)
    }

    pub fn emit_to_fs<F: Fs>(
        &self,
        views: &[ViewKind],
        input: &EmitInput<'_>,
        fs: &mut F,
        out_dir: &str,
    ) -> Result<ArtifactSet, EmitError> {
        let set = self.emit_views(views, input)?;
        let prefix = out_dir.trim_end_matches('/');
        for artifact in &set.artifacts {
            let dest = if prefix.is_empty() || prefix == "." {
                artifact.rel_path.clone()
            } else {
                format!("{prefix}/{}", artifact.rel_path)
            };
            fs.write_atomic(&dest, &artifact.bytes)?;
        }
        Ok(set)
    }
}
