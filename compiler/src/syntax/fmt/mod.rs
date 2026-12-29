pub(crate) mod expr;
pub(crate) mod part;
pub(crate) mod pattern;

use crate::syntax::ast::{
    Attribute, EnumDecl, File, FnDecl, Item, ItemKind, LayerBinding, LayerDecl,
    ManifestDecl, Origin, OriginKind, OriginMetaField, OriginTarget, Path, PortDecl, TestDecl,
    TraitDecl, TraitField, TypeDecl, TypeParam, UseDecl, UseTarget, Visibility,
};
use crate::syntax::fmt::expr::{fmt_expr, fmt_type, write_escaped_str};
use crate::syntax::fmt::part::fmt_stmt;

pub fn format_file(file: &File) -> String {
    let mut f = Formatter::new();
    for line in &file.module_docs {
        if line.is_empty() {
            f.push_str("//!\n");
        } else {
            f.push_str("//! ");
            f.push_str(line);
            f.push('\n');
        }
    }
    if !file.module_docs.is_empty() {
        f.push('\n');
    }
    for (idx, item) in file.items.iter().enumerate() {
        if idx > 0 {
            f.push('\n');
        }
        f.fmt_item(item);
        f.push('\n');
    }
    f.out
}

pub fn format_expr(expr: &crate::syntax::ast::Expr) -> String {
    let mut out = String::new();
    fmt_expr(&mut out, expr, 0);
    out
}

pub(crate) struct Formatter {
    pub(crate) out: String,
    pub(crate) indent: usize,
}

impl Formatter {
    fn new() -> Self {
        Self {
            out: String::new(),
            indent: 0,
        }
    }

    pub(crate) fn push(&mut self, ch: char) {
        self.out.push(ch);
    }

    pub(crate) fn push_str(&mut self, s: &str) {
        self.out.push_str(s);
    }

    pub(crate) fn write_indent(&mut self) {
        for _ in 0..self.indent {
            self.out.push_str("    ");
        }
    }

    pub(crate) fn fmt_attrs(&mut self, attrs: &[Attribute]) {
        for attr in attrs {
            self.write_indent();
            self.push('@');
            self.push_str(&attr.name);
            if !attr.args.is_empty() {
                self.push('(');
                for (i, arg) in attr.args.iter().enumerate() {
                    if i > 0 {
                        self.push_str(", ");
                    }
                    if let Some(ref name) = arg.name {
                        self.push_str(name);
                        self.push_str(": ");
                    }
                    fmt_expr(&mut self.out, &arg.value, self.indent);
                }
                self.push(')');
            }
            self.push('\n');
        }
    }

    pub(crate) fn fmt_type_params(&mut self, params: &[TypeParam]) {
        if params.is_empty() {
            return;
        }
        self.push('<');
        for (i, p) in params.iter().enumerate() {
            if i > 0 {
                self.push_str(", ");
            }
            self.push_str(&p.name);
            if !p.bounds.is_empty() {
                self.push_str(": ");
                for (bi, b) in p.bounds.iter().enumerate() {
                    if bi > 0 {
                        self.push_str(" + ");
                    }
                    write_path(&mut self.out, b);
                }
            }
        }
        self.push('>');
    }

    fn fmt_visibility(&mut self, vis: Visibility) {
        match vis {
            Visibility::Private => {}
            Visibility::Pkg => self.push_str("pub(pkg) "),
            Visibility::Pub => self.push_str("pub "),
        }
    }

    fn fmt_item(&mut self, item: &Item) {
        for line in &item.docs {
            if line.is_empty() {
                self.push_str("///\n");
            } else {
                self.push_str("/// ");
                self.push_str(line);
                self.push('\n');
            }
        }
        self.fmt_attrs(&item.attrs);
        if !matches!(item.kind, ItemKind::Use(_)) {
            self.fmt_visibility(item.visibility);
        }
        match &item.kind {
            ItemKind::Use(d) => self.fmt_use(d),
            ItemKind::Package(d) => self.fmt_manifest("package", d),
            ItemKind::Workspace(d) => self.fmt_manifest("workspace", d),
            ItemKind::Part(d) => self.fmt_part(d),
            ItemKind::Port(d) => self.fmt_port(d),
            ItemKind::Fn(d) => self.fmt_fn(d),
            ItemKind::Type(d) => self.fmt_type_decl(d),
            ItemKind::Enum(d) => self.fmt_enum(d),
            ItemKind::Trait(d) => self.fmt_trait(d),
            ItemKind::Layer(d) => self.fmt_layer(d),
            ItemKind::Test(d) => self.fmt_test(d),
        }
    }

    fn fmt_use(&mut self, d: &UseDecl) {
        self.fmt_visibility(d.visibility);
        self.push_str("use ");
        write_path(&mut self.out, &d.path);
        match &d.target {
            UseTarget::Plain => {}
            UseTarget::Group(items) => {
                self.push_str(".{");
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        self.push_str(", ");
                    }
                    self.push_str(&item.name);
                }
                self.push('}');
            }
        }
    }

    fn fmt_manifest(&mut self, kw: &str, d: &ManifestDecl) {
        self.push_str(kw);
        if let Some(ref name) = d.name {
            self.push(' ');
            self.push_str(name);
        }
        self.push_str(" {\n");
        self.indent += 1;
        for field in &d.fields {
            self.write_indent();
            self.push_str(&field.key);
            self.push_str(": ");
            fmt_expr(&mut self.out, &field.value, self.indent);
            self.push('\n');
        }
        if !d.standards.is_empty() {
            self.write_indent();
            self.push_str("standards {\n");
            self.indent += 1;
            for pin in &d.standards {
                self.write_indent();
                if pin.authority.contains(' ') {
                    write_escaped_str(&mut self.out, &pin.authority);
                } else {
                    self.push_str(&pin.authority);
                }
                if let Some(ref code) = pin.code {
                    self.push(' ');
                    self.push_str(code);
                }
                self.push_str(" = ");
                fmt_expr(&mut self.out, &pin.edition, self.indent);
                self.push('\n');
            }
            self.indent -= 1;
            self.write_indent();
            self.push_str("}\n");
        }
        if !d.views.is_empty() {
            self.write_indent();
            self.push_str("views {\n");
            self.indent += 1;
            for view in &d.views {
                self.write_indent();
                self.push_str(&view.name);
                self.push_str(" {\n");
                self.indent += 1;
                for f in &view.fields {
                    self.write_indent();
                    self.push_str(&f.key);
                    self.push_str(": ");
                    fmt_expr(&mut self.out, &f.value, self.indent);
                    self.push('\n');
                }
                self.indent -= 1;
                self.write_indent();
                self.push_str("}\n");
            }
            self.indent -= 1;
            self.write_indent();
            self.push_str("}\n");
        }
        self.indent -= 1;
        self.write_indent();
        self.push('}');
    }

    fn fmt_port(&mut self, d: &PortDecl) {
        self.push_str("port ");
        self.push_str(&d.name);
        self.push_str(" {\n");
        self.indent += 1;
        for f in &d.fields {
            self.write_indent();
            self.push_str(&f.name);
            self.push_str(": ");
            fmt_type(&mut self.out, &f.ty);
            if let Some(ref def) = f.default {
                self.push_str(" = ");
                fmt_expr(&mut self.out, def, self.indent);
            }
            self.push('\n');
        }
        self.indent -= 1;
        self.write_indent();
        self.push('}');
    }

    fn fmt_fn(&mut self, d: &FnDecl) {
        self.push_str("fn ");
        self.push_str(&d.name);
        self.fmt_type_params(&d.type_params);
        self.fmt_params(&d.params);
        if let Some(ref ret) = d.ret_ty {
            self.push_str(" -> ");
            fmt_type(&mut self.out, ret);
        }
        self.fmt_origin(d.origin.as_ref());
        if let Some(ref needs) = d.needs {
            self.fmt_needs(needs);
        }
        self.fmt_contracts(&d.contracts);
        self.push(' ');
        fmt_expr(&mut self.out, &d.body, self.indent);
    }

    fn fmt_type_decl(&mut self, d: &TypeDecl) {
        self.push_str("type ");
        self.push_str(&d.name);
        self.fmt_type_params(&d.type_params);
        self.push_str(" = ");
        fmt_type(&mut self.out, &d.ty);
        if let Some(ref r) = d.refinement {
            self.push_str(" require ");
            fmt_expr(&mut self.out, r, self.indent);
        }
    }

    fn fmt_enum(&mut self, d: &EnumDecl) {
        self.push_str("enum ");
        self.push_str(&d.name);
        self.push_str(" {\n");
        self.indent += 1;
        for v in &d.variants {
            self.write_indent();
            self.push_str(v);
            self.push('\n');
        }
        self.indent -= 1;
        self.write_indent();
        self.push('}');
    }

    fn fmt_trait(&mut self, d: &TraitDecl) {
        self.push_str("trait ");
        self.push_str(&d.name);
        self.fmt_type_params(&d.type_params);
        self.fmt_origin(d.origin.as_ref());
        self.push_str(" {\n");
        self.indent += 1;
        for f in &d.fields {
            self.write_indent();
            match f {
                TraitField::AssocType { name, bounds, .. } => {
                    self.push_str("type ");
                    self.push_str(name);
                    if !bounds.is_empty() {
                        self.push_str(": ");
                        for (bi, b) in bounds.iter().enumerate() {
                            if bi > 0 {
                                self.push_str(" + ");
                            }
                            write_path(&mut self.out, b);
                        }
                    }
                    self.push('\n');
                }
                TraitField::Field { name, ty, .. } => {
                    self.push_str(name);
                    self.push_str(": ");
                    fmt_type(&mut self.out, ty);
                    self.push('\n');
                }
                TraitField::Method {
                    name,
                    params,
                    ret_ty,
                    default_body,
                    ..
                } => {
                    self.push_str("fn ");
                    self.push_str(name);
                    self.fmt_params(params);
                    if let Some(r) = ret_ty {
                        self.push_str(" -> ");
                        fmt_type(&mut self.out, r);
                    }
                    if let Some(body) = default_body {
                        self.push(' ');
                        fmt_expr(&mut self.out, body, self.indent);
                    }
                    self.push('\n');
                }
            }
        }
        self.indent -= 1;
        self.write_indent();
        self.push('}');
    }

    fn fmt_layer(&mut self, d: &LayerDecl) {
        self.push_str("layer ");
        self.push_str(&d.name);
        self.push_str(": ");
        write_path(&mut self.out, &d.trait_path);
        self.fmt_origin(d.origin.as_ref());
        self.push_str(" {\n");
        self.indent += 1;
        for b in &d.bindings {
            self.write_indent();
            match b {
                LayerBinding::Value { name, value, .. } => {
                    self.push_str(name);
                    self.push_str(" = ");
                    fmt_expr(&mut self.out, value, self.indent);
                    self.push('\n');
                }
                LayerBinding::Method { decl, .. } => {
                    self.fmt_fn(decl);
                    self.push('\n');
                }
            }
        }
        self.indent -= 1;
        self.write_indent();
        self.push('}');
    }

    fn fmt_test(&mut self, d: &TestDecl) {
        self.push_str("test ");
        write_escaped_str(&mut self.out, &d.name);
        if !d.params.is_empty() {
            self.push_str(" (");
            for (i, p) in d.params.iter().enumerate() {
                if i > 0 {
                    self.push_str(", ");
                }
                self.push_str(&p.name);
                self.push_str(": ");
                fmt_type(&mut self.out, &p.ty);
                if let Some(ref dom) = p.domain {
                    self.push_str(" in ");
                    fmt_expr(&mut self.out, dom, self.indent);
                }
            }
            self.push(')');
        }
        self.fmt_origin(d.origin.as_ref());
        self.push_str(" {\n");
        self.indent += 1;
        for s in &d.body {
            self.write_indent();
            fmt_stmt(&mut self.out, s, self.indent);
            self.push('\n');
        }
        self.indent -= 1;
        self.write_indent();
        self.push('}');
    }
}

pub(crate) fn write_path(out: &mut String, path: &Path) {
    for (i, seg) in path.segments.iter().enumerate() {
        if i > 0 {
            out.push('.');
        }
        out.push_str(seg);
    }
}

pub(crate) fn write_origin(out: &mut String, origin: &Origin, indent: usize) {
    let said = match origin.kind {
        OriginKind::Given => "given(",
        OriginKind::Measured => "measured(",
        OriginKind::Assumed => "assumed(",
        OriginKind::Per => "",
    };
    out.push_str("per ");
    out.push_str(said);
    match &origin.target {
        OriginTarget::Text(s) => write_escaped_str(out, s),
        OriginTarget::MultiText(items) => {
            out.push('[');
            for (i, s) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write_escaped_str(out, s);
            }
            out.push(']');
        }
        OriginTarget::Expr(e) => fmt_expr(out, e, indent),
    }
    if !said.is_empty() {
        for m in &origin.meta {
            out.push_str(", ");
            write_origin_meta(out, m, indent);
        }
        out.push(')');
    }
    if let Some(ref digest) = origin.digest {
        out.push_str(" @ ");
        fmt_expr(out, digest, indent);
    }
    if said.is_empty() && !origin.meta.is_empty() {
        out.push_str(" (");
        for (i, m) in origin.meta.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            write_origin_meta(out, m, indent);
        }
        out.push(')');
    }
}

fn write_origin_meta(out: &mut String, m: &OriginMetaField, indent: usize) {
    out.push_str(&m.key);
    out.push_str(": ");
    fmt_expr(out, &m.value, indent);
}
