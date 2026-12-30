use crate::syntax::ast::{
    Contract, JoinKind, NeedsClause, Origin, Param, PartDecl, PartMember,
    Stmt,
};
use crate::syntax::fmt::{Formatter, write_origin, write_path};
use crate::syntax::fmt::expr::{fmt_expr, fmt_type, write_escaped_str};
use crate::syntax::fmt::pattern::fmt_pattern;

impl Formatter {
    pub(crate) fn fmt_part(&mut self, d: &PartDecl) {
        self.push_str("part ");
        self.push_str(&d.name);
        self.fmt_type_params(&d.type_params);
        self.fmt_params(&d.params);
        self.fmt_origin(d.origin.as_ref());
        if let Some(ref needs) = d.needs {
            self.fmt_needs(needs);
        }
        self.fmt_contracts(&d.contracts);
        self.fmt_member_block(&d.members);
    }

    pub(crate) fn fmt_params(&mut self, params: &[Param]) {
        self.push('(');
        for (i, p) in params.iter().enumerate() {
            if i > 0 {
                self.push_str(", ");
            }
            self.push_str(&p.name);
            self.push_str(": ");
            fmt_type(&mut self.out, &p.ty);
            if let Some(ref def) = p.default {
                self.push_str(" = ");
                fmt_expr(&mut self.out, def, self.indent);
            }
            if let Some(ref o) = p.origin {
                self.push(' ');
                write_origin(&mut self.out, o, self.indent);
            }
        }
        self.push(')');
    }

    pub(crate) fn fmt_origin(&mut self, origin: Option<&Origin>) {
        if let Some(from) = origin {
            self.push(' ');
            write_origin(&mut self.out, from, self.indent);
        }
    }

    pub(crate) fn fmt_needs(&mut self, needs: &NeedsClause) {
        self.push_str(" needs { ");
        for (i, path) in needs.items.iter().enumerate() {
            if i > 0 {
                self.push_str(", ");
            }
            write_path(&mut self.out, path);
        }
        self.push_str(" }");
    }

    pub(crate) fn fmt_contracts(&mut self, contracts: &[Contract]) {
        for c in contracts {
            self.push(' ');
            self.push_str("require ");
            fmt_expr(&mut self.out, &c.expr, self.indent);
            if let Some(ref o) = c.origin {
                self.push(' ');
                write_origin(&mut self.out, o, self.indent);
            }
            if let Some(ref msg) = c.message {
                self.push_str(", ");
                write_escaped_str(&mut self.out, msg);
            }
        }
    }

    fn fmt_member_block(&mut self, members: &[PartMember]) {
        self.push_str(" {\n");
        self.indent += 1;
        for m in members {
            self.fmt_part_member_indented(m);
            self.push('\n');
        }
        self.indent -= 1;
        self.write_indent();
        self.push('}');
    }

    fn fmt_part_member_indented(&mut self, m: &PartMember) {
        if let PartMember::Attributed { attrs, member, .. } = m {
            self.fmt_attrs(attrs);
            self.fmt_part_member_indented(member);
            return;
        }
        self.write_indent();
        self.fmt_part_member(m);
    }

    fn fmt_part_member(&mut self, m: &PartMember) {
        match m {
            PartMember::Attributed { attrs, member, .. } => {
                self.fmt_attrs(attrs);
                self.write_indent();
                self.fmt_part_member(member);
            }
            PartMember::Let {
                name,
                pattern,
                ty,
                value,
                origin,
                ..
            } => {
                self.push_str("let ");
                if let Some(pat) = pattern {
                    fmt_pattern(&mut self.out, pat);
                } else {
                    self.push_str(name);
                }
                if let Some(t) = ty {
                    self.push_str(": ");
                    fmt_type(&mut self.out, t);
                }
                self.push_str(" = ");
                fmt_expr(&mut self.out, value, self.indent);
                if let Some(o) = origin {
                    self.push(' ');
                    write_origin(&mut self.out, o, self.indent);
                }
            }
            PartMember::Port {
                name, path, args, ..
            } => {
                self.push_str("port ");
                self.push_str(name);
                self.push_str(": ");
                write_path(&mut self.out, path);
                if !args.is_empty() {
                    self.push('(');
                    for (i, a) in args.iter().enumerate() {
                        if i > 0 {
                            self.push_str(", ");
                        }
                        fmt_expr(&mut self.out, a, self.indent);
                    }
                    self.push(')');
                }
            }
            PartMember::Unknown {
                name,
                ty,
                domain,
                origin,
                ..
            } => {
                self.push_str(name);
                self.push_str(": ");
                fmt_type(&mut self.out, ty);
                if let Some(d) = domain {
                    self.push_str(" in ");
                    fmt_expr(&mut self.out, d, self.indent);
                }
                self.fmt_origin(origin.as_ref());
            }
            PartMember::Join {
                targets,
                kind,
                hosts,
                options,
                entries,
                ..
            } => {
                self.push_str("join");
                if !targets.is_empty() {
                    self.push(' ');
                    for (i, t) in targets.iter().enumerate() {
                        if i > 0 {
                            self.push_str(", ");
                        }
                        fmt_expr(&mut self.out, t, self.indent);
                    }
                }
                match kind {
                    JoinKind::Chain => {}
                    JoinKind::On => {
                        self.push_str(" on ");
                        for (i, h) in hosts.iter().enumerate() {
                            if i > 0 {
                                self.push_str(", ");
                            }
                            fmt_expr(&mut self.out, h, self.indent);
                        }
                    }
                    JoinKind::In => {
                        self.push_str(" in ");
                        for (i, h) in hosts.iter().enumerate() {
                            if i > 0 {
                                self.push_str(", ");
                            }
                            fmt_expr(&mut self.out, h, self.indent);
                        }
                    }
                }
                if !entries.is_empty() {
                    self.push_str(" {\n");
                    self.indent += 1;
                    for entry in entries {
                        self.write_indent();
                        fmt_expr(&mut self.out, &entry.target, self.indent);
                        if !entry.options.is_empty() {
                            self.push_str(" { ");
                            for (i, opt) in entry.options.iter().enumerate() {
                                if i > 0 {
                                    self.push_str(", ");
                                }
                                self.push_str(&opt.name);
                                self.push_str(" = ");
                                fmt_expr(&mut self.out, &opt.value, self.indent);
                            }
                            self.push_str(" }");
                        }
                        self.push('\n');
                    }
                    self.indent -= 1;
                    self.write_indent();
                    self.push('}');
                } else if targets.is_empty() && !hosts.is_empty() {
                    self.push_str(" {}");
                } else if !options.is_empty() {
                    self.push_str(" {\n");
                    self.indent += 1;
                    for opt in options {
                        self.write_indent();
                        self.push_str(&opt.name);
                        self.push_str(" = ");
                        fmt_expr(&mut self.out, &opt.value, self.indent);
                        self.push('\n');
                    }
                    self.indent -= 1;
                    self.write_indent();
                    self.push('}');
                }
            }
            PartMember::Require {
                expr,
                origin,
                message,
                ..
            } => {
                self.push_str("require ");
                fmt_expr(&mut self.out, expr, self.indent);
                if let Some(o) = origin {
                    self.push(' ');
                    write_origin(&mut self.out, o, self.indent);
                }
                if let Some(msg) = message {
                    self.push_str(", ");
                    write_escaped_str(&mut self.out, msg);
                }
            }
            PartMember::If {
                cond,
                then_members,
                else_members,
                ..
            } => {
                self.push_str("if ");
                fmt_expr(&mut self.out, cond, self.indent);
                self.fmt_member_block(then_members);
                if !else_members.is_empty() {
                    if let [nested @ PartMember::If { .. }] = else_members.as_slice() {
                        self.push_str(" else ");
                        self.fmt_part_member(nested);
                    } else {
                        self.push_str(" else");
                        self.fmt_member_block(else_members);
                    }
                }
            }
            PartMember::Assign {
                name,
                ty,
                value,
                origin,
                ..
            } => {
                self.push_str(name);
                if let Some(t) = ty {
                    self.push_str(": ");
                    fmt_type(&mut self.out, t);
                }
                self.push_str(" = ");
                fmt_expr(&mut self.out, value, self.indent);
                if let Some(o) = origin {
                    self.push(' ');
                    write_origin(&mut self.out, o, self.indent);
                }
            }
            PartMember::Expr { expr, .. } => {
                fmt_expr(&mut self.out, expr, self.indent);
            }
        }
    }
}

pub(crate) fn fmt_stmt(out: &mut String, stmt: &Stmt, indent: usize) {
    match stmt {
        Stmt::Let {
            name,
            pattern,
            ty,
            value,
            origin,
            ..
        } => {
            out.push_str("let ");
            if let Some(pat) = pattern {
                fmt_pattern(out, pat);
            } else {
                out.push_str(name);
            }
            if let Some(t) = ty {
                out.push_str(": ");
                fmt_type(out, t);
            }
            out.push_str(" = ");
            fmt_expr(out, value, indent);
            if let Some(o) = origin {
                out.push(' ');
                write_origin(out, o, indent);
            }
        }
        Stmt::Require {
            expr,
            origin,
            message,
            ..
        } => {
            out.push_str("require ");
            fmt_expr(out, expr, indent);
            if let Some(o) = origin {
                out.push(' ');
                write_origin(out, o, indent);
            }
            if let Some(msg) = message {
                out.push_str(", ");
                write_escaped_str(out, msg);
            }
        }
        Stmt::Expr { expr, .. } => fmt_expr(out, expr, indent),
    }
}
