use crate::front::syntax::ast::{
    ConnectEndpoint, Contract, ContractKind, JoinKind, NeedsClause, Param, PartDecl, PartMember,
    Stmt,
};
use crate::front::syntax::fmt::{Formatter, write_origin, write_path};
use crate::front::syntax::fmt::expr::{fmt_expr, fmt_type, write_escaped_str};
use crate::front::syntax::fmt::pattern::fmt_pattern;

impl Formatter {
    pub(crate) fn fmt_part(&mut self, d: &PartDecl) {
        self.push_str("part ");
        self.push_str(&d.name);
        self.fmt_type_params(&d.type_params);
        self.fmt_params(&d.params);
        if let Some(ref needs) = d.needs {
            self.fmt_needs(needs);
        }
        self.fmt_contracts(&d.contracts);
        if let Some(ref dec) = d.decreases {
            self.push_str(" decreases ");
            fmt_expr(&mut self.out, dec, self.indent);
        }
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
            match c.kind {
                ContractKind::Requires => self.push_str("requires "),
                ContractKind::Ensures => self.push_str("ensures "),
            }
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
                is_proof,
                name,
                pattern,
                ty,
                value,
                origin,
                ..
            } => {
                if *is_proof {
                    self.push_str("proof ");
                }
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
            PartMember::Solve {
                name,
                ty,
                domain,
                guess,
                ..
            } => {
                self.push_str("solve ");
                self.push_str(name);
                self.push_str(": ");
                fmt_type(&mut self.out, ty);
                if let Some(d) = domain {
                    self.push_str(" in ");
                    fmt_expr(&mut self.out, d, self.indent);
                }
                if let Some(g) = guess {
                    self.push_str(" guess ");
                    fmt_expr(&mut self.out, g, self.indent);
                }
            }
            PartMember::Eq {
                lhs, rhs, within, ..
            } => {
                self.push_str("eq ");
                fmt_expr(&mut self.out, lhs, self.indent);
                self.push_str(" == ");
                fmt_expr(&mut self.out, rhs, self.indent);
                if let Some(w) = within {
                    self.push_str(" within ");
                    fmt_expr(&mut self.out, w, self.indent);
                }
            }
            PartMember::Rel { expr, .. } => {
                self.push_str("rel ");
                fmt_expr(&mut self.out, expr, self.indent);
            }
            PartMember::Minimize {
                expr, condition, ..
            } => {
                self.push_str("minimize ");
                fmt_expr(&mut self.out, expr, self.indent);
                if let Some(c) = condition {
                    self.push_str(" where ");
                    fmt_expr(&mut self.out, c, self.indent);
                }
            }
            PartMember::Maximize {
                expr, condition, ..
            } => {
                self.push_str("maximize ");
                fmt_expr(&mut self.out, expr, self.indent);
                if let Some(c) = condition {
                    self.push_str(" where ");
                    fmt_expr(&mut self.out, c, self.indent);
                }
            }
            PartMember::Connect { from, targets, .. } => {
                fmt_connect(&mut self.out, from, targets, self.indent);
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
            PartMember::Invariant {
                expr,
                origin,
                message,
                ..
            } => {
                self.push_str("invariant ");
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
            PartMember::Case { name, members, .. } => {
                self.push_str("case ");
                self.push_str(name);
                self.fmt_member_block(members);
            }
            PartMember::Sweep {
                var,
                range,
                step,
                members,
                ..
            } => {
                self.push_str("sweep ");
                self.push_str(var);
                self.push_str(" in ");
                fmt_expr(&mut self.out, range, self.indent);
                if let Some(s) = step {
                    self.push_str(" step ");
                    fmt_expr(&mut self.out, s, self.indent);
                }
                self.fmt_member_block(members);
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

fn fmt_connect_endpoint(out: &mut String, ep: &ConnectEndpoint, indent: usize) {
    write_path(out, &ep.path);
    if let Some(ref anchor) = ep.anchor {
        out.push('#');
        out.push_str(anchor);
    }
    if let Some(ref idx) = ep.index {
        out.push('[');
        fmt_expr(out, idx, indent);
        out.push(']');
    }
}

fn fmt_connect(
    out: &mut String,
    from: &ConnectEndpoint,
    targets: &[ConnectEndpoint],
    indent: usize,
) {
    out.push_str("connect ");
    fmt_connect_endpoint(out, from, indent);
    out.push_str(" -> ");
    if let [single] = targets {
        fmt_connect_endpoint(out, single, indent);
    } else {
        out.push('[');
        for (i, t) in targets.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            fmt_connect_endpoint(out, t, indent);
        }
        out.push(']');
    }
}

pub(crate) fn fmt_stmt(out: &mut String, stmt: &Stmt, indent: usize) {
    match stmt {
        Stmt::Let {
            is_proof,
            name,
            pattern,
            ty,
            value,
            origin,
            ..
        } => {
            if *is_proof {
                out.push_str("proof ");
            }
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
        Stmt::Eq {
            lhs, rhs, within, ..
        } => {
            out.push_str("eq ");
            fmt_expr(out, lhs, indent);
            out.push_str(" == ");
            fmt_expr(out, rhs, indent);
            if let Some(w) = within {
                out.push_str(" within ");
                fmt_expr(out, w, indent);
            }
        }
        Stmt::Rel { expr, .. } => {
            out.push_str("rel ");
            fmt_expr(out, expr, indent);
        }
        Stmt::Connect { from, targets, .. } => {
            fmt_connect(out, from, targets, indent);
        }
        Stmt::Invariant {
            expr,
            origin,
            message,
            ..
        } => {
            out.push_str("invariant ");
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
        Stmt::Solve {
            name,
            ty,
            domain,
            guess,
            ..
        } => {
            out.push_str("solve ");
            out.push_str(name);
            out.push_str(": ");
            fmt_type(out, ty);
            if let Some(d) = domain {
                out.push_str(" in ");
                fmt_expr(out, d, indent);
            }
            if let Some(g) = guess {
                out.push_str(" guess ");
                fmt_expr(out, g, indent);
            }
        }
        Stmt::Expr { expr, .. } => fmt_expr(out, expr, indent),
    }
}
