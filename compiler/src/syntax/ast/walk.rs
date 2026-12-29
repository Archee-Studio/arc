use crate::syntax::ast::{Expr, JoinOption, Origin, OriginTarget, PartMember, Stmt};

type Visit<'a, 'b> = &'b mut dyn FnMut(&'a Expr);

fn each_option<'a>(options: &'a [JoinOption], see: Visit<'a, '_>) {
    for option in options {
        see(&option.value);
    }
}

pub fn each_origin_expr<'a>(origin: &'a Origin, see: Visit<'a, '_>) {
    if let OriginTarget::Expr(target) = &origin.target {
        see(target);
    }
    if let Some(digest) = &origin.digest {
        see(digest);
    }
    for field in &origin.meta {
        see(&field.value);
    }
}

pub fn each_stmt_expr<'a>(stmt: &'a Stmt, see: Visit<'a, '_>) {
    match stmt {
        Stmt::Let { value, origin, .. } | Stmt::Require { expr: value, origin, .. } => {
            see(value);
            if let Some(from) = origin {
                each_origin_expr(from, see);
            }
        }
        Stmt::Expr { expr, .. } => see(expr),
    }
}

pub fn each_member_expr<'a>(member: &'a PartMember, see: Visit<'a, '_>) {
    match member {
        PartMember::Attributed { member, .. } => each_member_expr(member, see),
        PartMember::Let { value, origin, .. }
        | PartMember::Assign { value, origin, .. }
        | PartMember::Require {
            expr: value,
            origin,
            ..
        } => {
            see(value);
            if let Some(from) = origin {
                each_origin_expr(from, see);
            }
        }
        PartMember::Port { args, .. } => args.iter().for_each(see),
        PartMember::Unknown { domain, origin, .. } => {
            domain.iter().for_each(&mut *see);
            if let Some(from) = origin {
                each_origin_expr(from, see);
            }
        }
        PartMember::Join {
            targets,
            hosts,
            options,
            entries,
            ..
        } => {
            targets.iter().chain(hosts).for_each(&mut *see);
            each_option(options, see);
            for entry in entries {
                see(&entry.target);
                each_option(&entry.options, see);
            }
        }
        PartMember::If {
            cond,
            then_members,
            else_members,
            ..
        } => {
            see(cond);
            for inner in then_members.iter().chain(else_members) {
                each_member_expr(inner, see);
            }
        }
        PartMember::Expr { expr, .. } => see(expr),
    }
}

impl Expr {
    pub fn each_child<'a>(&'a self, see: Visit<'a, '_>) {
        match self {
            Self::Fit { value: one, .. }
            | Self::Anchor { target: one, .. }
            | Self::Unary { expr: one, .. }
            | Self::Field { target: one, .. }
            | Self::Provide { body: one, .. }
            | Self::Lambda { body: one, .. }
            | Self::FactoredUnit { expr: one, .. }
            | Self::Paren { inner: one, .. } => see(one),
            Self::Tolerance { value, tol, .. } => {
                see(value);
                see(&tol.delta);
            }
            Self::AsymTolerance {
                base, upper, lower, ..
            } => {
                see(base);
                see(upper);
                see(lower);
            }
            Self::Range {
                start: a, end: b, ..
            }
            | Self::Binary { lhs: a, rhs: b, .. }
            | Self::Pipe { lhs: a, rhs: b, .. }
            | Self::Index {
                target: a,
                index: b,
                ..
            } => {
                see(a);
                see(b);
            }
            Self::Call { callee, args, .. } => {
                see(callee);
                args.iter().for_each(see);
            }
            Self::StructLit { fields, spread, .. } => {
                fields
                    .iter()
                    .filter_map(|field| field.value.as_ref())
                    .for_each(&mut *see);
                spread.iter().for_each(|rest| see(rest));
            }
            Self::List { items, .. } | Self::Tuple { items, .. } => items.iter().for_each(see),
            Self::Block { stmts, tail, .. } => {
                for stmt in stmts {
                    each_stmt_expr(stmt, see);
                }
                tail.iter().for_each(|last| see(last));
            }
            Self::If {
                cond,
                then_branch,
                else_branch,
                ..
            } => {
                see(cond);
                see(then_branch);
                else_branch.iter().for_each(|other| see(other));
            }
            Self::Match {
                scrutinee, arms, ..
            } => {
                see(scrutinee);
                for arm in arms {
                    arm.guard.iter().for_each(&mut *see);
                    see(&arm.body);
                }
            }
            Self::For {
                iter, filter, body, ..
            } => {
                see(iter);
                filter.iter().for_each(|only| see(only));
                see(body);
            }
            Self::Origin { expr, origin, .. } => {
                see(expr);
                each_origin_expr(origin, see);
            }
            Self::Placed {
                value,
                hosts,
                options,
                ..
            } => {
                see(value);
                hosts.iter().for_each(&mut *see);
                each_option(options, see);
            }
            Self::Int { .. }
            | Self::Float { .. }
            | Self::Quantity { .. }
            | Self::Bool { .. }
            | Self::Str { .. }
            | Self::RawStr { .. }
            | Self::Ident { .. }
            | Self::SelfRef { .. }
            | Self::DotVariant { .. }
            | Self::Error { .. } => {}
        }
    }
}
