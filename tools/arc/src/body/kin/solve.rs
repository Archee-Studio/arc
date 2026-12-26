use super::chain::{Chain, JointKind, KinError};
use super::so3::{Mat3, Se3, add3, cross3, dot3, norm3, normalize3, scale3, sub3};

#[derive(Clone, Copy)]
pub(super) enum MotionSpec {
    Fixed,
    Revolute(Option<[f64; 3]>),
    Prismatic(Option<[f64; 3]>),
}

fn motion_spec(joint: JointKind) -> MotionSpec {
    match joint {
        JointKind::Fixed => MotionSpec::Fixed,
        JointKind::Revolute { axis, .. } => MotionSpec::Revolute(normalize3(axis)),
        JointKind::Prismatic { axis, .. } => MotionSpec::Prismatic(normalize3(axis)),
    }
}

fn apply_motion(jw: &Se3, spec: MotionSpec, qv: f64) -> Se3 {
    match spec {
        MotionSpec::Fixed | MotionSpec::Revolute(None) | MotionSpec::Prismatic(None) => *jw,
        MotionSpec::Revolute(Some(u)) => {
            let mr = Mat3::from_unit_axis_angle(u, qv);
            Se3 {
                rot: jw.rot.mul(&mr),
                pos: jw.pos,
            }
        }
        MotionSpec::Prismatic(Some(u)) => Se3 {
            rot: jw.rot,
            pos: add3(jw.pos, jw.rot.mul_vec(scale3(u, qv))),
        },
    }
}

fn joint_q(jmap: &[Option<usize>], q: &[f64], idx: usize) -> f64 {
    jmap.get(idx)
        .and_then(|slot| *slot)
        .and_then(|col| q.get(col).copied())
        .unwrap_or(0.0)
}

pub(super) fn specs_of(chain: &Chain) -> Vec<MotionSpec> {
    chain
        .links
        .iter()
        .map(|link| motion_spec(link.joint))
        .collect()
}

fn fk_with_order(
    chain: &Chain,
    order: &[usize],
    jmap: &[Option<usize>],
    specs: &[MotionSpec],
    q: &[f64],
) -> Result<(Vec<Se3>, Vec<Se3>), KinError> {
    let n = chain.links.len();
    let mut world = vec![Se3::identity(); n];
    let mut joint_world = vec![Se3::identity(); n];
    for &idx in order {
        let Some(link) = chain.links.get(idx) else {
            return Err(KinError::LinkOutOfRange {
                link: idx,
                count: n,
            });
        };
        let parent_pose = match link.parent {
            Some(p) => world.get(p).copied().unwrap_or_default(),
            None => Se3::identity(),
        };
        let jw = parent_pose.compose(&link.origin);
        let spec = specs.get(idx).copied().unwrap_or(MotionSpec::Fixed);
        let lw = apply_motion(&jw, spec, joint_q(jmap, q, idx));
        if let Some(slot) = joint_world.get_mut(idx) {
            *slot = jw;
        }
        if let Some(slot) = world.get_mut(idx) {
            *slot = lw;
        }
    }
    Ok((world, joint_world))
}

pub(super) fn fk_world_into(
    chain: &Chain,
    order: &[usize],
    jmap: &[Option<usize>],
    specs: &[MotionSpec],
    q: &[f64],
    world: &mut [Se3],
) -> Result<(), KinError> {
    let n = chain.links.len();
    for &idx in order {
        let Some(link) = chain.links.get(idx) else {
            return Err(KinError::LinkOutOfRange {
                link: idx,
                count: n,
            });
        };
        let parent_pose = match link.parent {
            Some(p) => world.get(p).copied().unwrap_or_default(),
            None => Se3::identity(),
        };
        let jw = parent_pose.compose(&link.origin);
        let spec = specs.get(idx).copied().unwrap_or(MotionSpec::Fixed);
        let lw = apply_motion(&jw, spec, joint_q(jmap, q, idx));
        if let Some(slot) = world.get_mut(idx) {
            *slot = lw;
        }
    }
    Ok(())
}

fn check_q(chain: &Chain, q: &[f64]) -> Result<(usize, Vec<Option<usize>>), KinError> {
    let expected = chain.dof();
    if q.len() != expected {
        return Err(KinError::DofMismatch {
            expected,
            got: q.len(),
        });
    }
    if !q.iter().all(|v| v.is_finite()) {
        return Err(KinError::NonFiniteInput);
    }
    Ok((expected, chain.joint_index_map()))
}

pub(super) fn forward_kinematics(chain: &Chain, q: &[f64]) -> Result<Vec<Se3>, KinError> {
    let order = chain.validate()?;
    let (_, jmap) = check_q(chain, q)?;
    let specs = specs_of(chain);
    let mut world = vec![Se3::identity(); chain.links.len()];
    fk_world_into(chain, &order, &jmap, &specs, q, &mut world)?;
    Ok(world)
}

fn point_jacobian(
    chain: &Chain,
    jmap: &[Option<usize>],
    specs: &[MotionSpec],
    joint_world: &[Se3],
    target_link: usize,
    target_point: [f64; 3],
) -> Vec<[f64; 6]> {
    let mut jac = vec![[0.0; 6]; chain.dof()];
    let mut cursor = Some(target_link);
    while let Some(idx) = cursor {
        let Some(link) = chain.links.get(idx) else {
            break;
        };
        if let Some(Some(col)) = jmap.get(idx)
            && let Some(jw) = joint_world.get(idx)
            && let Some(entry) = jac.get_mut(*col)
        {
            match specs.get(idx).copied().unwrap_or(MotionSpec::Fixed) {
                MotionSpec::Fixed | MotionSpec::Revolute(None) | MotionSpec::Prismatic(None) => {}
                MotionSpec::Revolute(Some(u)) => {
                    let aw = jw.transform_vec(u);
                    let v = cross3(aw, sub3(target_point, jw.pos));
                    *entry = [v[0], v[1], v[2], aw[0], aw[1], aw[2]];
                }
                MotionSpec::Prismatic(Some(u)) => {
                    let aw = jw.transform_vec(u);
                    *entry = [aw[0], aw[1], aw[2], 0.0, 0.0, 0.0];
                }
            }
        }
        cursor = link.parent;
    }
    jac
}

pub(super) fn jacobian(
    chain: &Chain,
    target_link: usize,
    q: &[f64],
) -> Result<Vec<[f64; 6]>, KinError> {
    let order = chain.validate()?;
    let count = chain.links.len();
    if target_link >= count {
        return Err(KinError::LinkOutOfRange {
            link: target_link,
            count,
        });
    }
    let (_, jmap) = check_q(chain, q)?;
    let specs = specs_of(chain);
    let (world, joint_world) = fk_with_order(chain, &order, &jmap, &specs, q)?;
    let target_point = world.get(target_link).map_or([0.0; 3], |pose| pose.pos);
    Ok(point_jacobian(
        chain,
        &jmap,
        &specs,
        &joint_world,
        target_link,
        target_point,
    ))
}

fn joint_torque_contribution(
    spec: MotionSpec,
    jw: &Se3,
    pose: &Se3,
    f_acc: [f64; 3],
    m_acc: [f64; 3],
) -> Option<f64> {
    match spec {
        MotionSpec::Revolute(Some(u)) => {
            let aw = jw.transform_vec(u);
            let m_joint = add3(m_acc, cross3(sub3(pose.pos, jw.pos), f_acc));
            Some(dot3(aw, m_joint))
        }
        MotionSpec::Prismatic(Some(u)) => Some(dot3(jw.transform_vec(u), f_acc)),
        MotionSpec::Fixed | MotionSpec::Revolute(None) | MotionSpec::Prismatic(None) => None,
    }
}

pub(super) fn gravity_torques(
    chain: &Chain,
    q: &[f64],
    gravity: [f64; 3],
) -> Result<Vec<f64>, KinError> {
    if !gravity.iter().all(|v| v.is_finite()) {
        return Err(KinError::NonFiniteInput);
    }
    let order = chain.validate()?;
    let (dof, jmap) = check_q(chain, q)?;
    let specs = specs_of(chain);
    let (world, joint_world) = fk_with_order(chain, &order, &jmap, &specs, q)?;
    let n = chain.links.len();
    let mut sub_f = vec![[0.0; 3]; n];
    let mut sub_m = vec![[0.0; 3]; n];
    let mut tau = vec![0.0; dof];
    for &idx in order.iter().rev() {
        let (Some(link), Some(pose)) = (chain.links.get(idx), world.get(idx)) else {
            continue;
        };
        let mut f_acc = sub_f.get(idx).copied().unwrap_or([0.0; 3]);
        let mut m_acc = sub_m.get(idx).copied().unwrap_or([0.0; 3]);
        if link.mass_kg.is_finite() && link.mass_kg.abs() >= 1e-18 {
            let f_hold = scale3(gravity, -link.mass_kg);
            f_acc = add3(f_acc, f_hold);
            m_acc = add3(m_acc, cross3(pose.rot.mul_vec(link.com_m), f_hold));
        }
        if let Some(Some(col)) = jmap.get(idx)
            && let Some(jw) = joint_world.get(idx)
            && let Some(out) = tau.get_mut(*col)
            && let Some(val) = joint_torque_contribution(
                specs.get(idx).copied().unwrap_or(MotionSpec::Fixed),
                jw,
                pose,
                f_acc,
                m_acc,
            )
        {
            *out = val;
        }
        if let Some(p) = link.parent
            && let Some(p_pose) = world.get(p)
        {
            let shift = cross3(sub3(pose.pos, p_pose.pos), f_acc);
            if let Some(pf) = sub_f.get_mut(p) {
                *pf = add3(*pf, f_acc);
            }
            if let Some(pm) = sub_m.get_mut(p) {
                *pm = add3(*pm, add3(m_acc, shift));
            }
        }
    }
    Ok(tau)
}

struct PathNode {
    origin: Se3,
    spec: MotionSpec,
    jcol: Option<usize>,
    limits: Option<(f64, f64)>,
}

fn ancestor_path(chain: &Chain, jmap: &[Option<usize>], target_link: usize) -> Vec<PathNode> {
    let mut nodes = Vec::new();
    let mut cur = Some(target_link);
    while let Some(idx) = cur {
        let Some(link) = chain.links.get(idx) else {
            break;
        };
        nodes.push(PathNode {
            origin: link.origin,
            spec: motion_spec(link.joint),
            jcol: jmap.get(idx).copied().flatten(),
            limits: link.joint.limits(),
        });
        cur = link.parent;
    }
    nodes.reverse();
    nodes
}

fn eval_path_jw(path: &[PathNode], q: &[f64], jw: &mut [Se3]) -> [f64; 3] {
    let mut parent_pose = Se3::identity();
    for (i, node) in path.iter().enumerate() {
        let jp = parent_pose.compose(&node.origin);
        let qv = node.jcol.and_then(|col| q.get(col).copied()).unwrap_or(0.0);
        if let Some(slot) = jw.get_mut(i) {
            *slot = jp;
        }
        parent_pose = apply_motion(&jp, node.spec, qv);
    }
    parent_pose.pos
}

fn eval_path_pos(path: &[PathNode], q: &[f64]) -> [f64; 3] {
    let mut parent_pose = Se3::identity();
    for node in path {
        let jp = parent_pose.compose(&node.origin);
        let qv = node.jcol.and_then(|col| q.get(col).copied()).unwrap_or(0.0);
        parent_pose = apply_motion(&jp, node.spec, qv);
    }
    parent_pose.pos
}

fn solve_sym_3x3(sym: [f64; 6], err: [f64; 3]) -> Option<[f64; 3]> {
    let [j00, j01, j02, j11, j12, j22] = sym;
    let c00 = j11.mul_add(j22, -(j12 * j12));
    let c01 = j02.mul_add(j12, -(j01 * j22));
    let c02 = j01.mul_add(j12, -(j02 * j11));
    let det = j00.mul_add(c00, j01.mul_add(c01, j02 * c02));
    if !det.is_finite() || det.abs() < 1e-18 {
        return None;
    }
    let c11 = j00.mul_add(j22, -(j02 * j02));
    let c12 = j01.mul_add(j02, -(j00 * j12));
    let c22 = j00.mul_add(j11, -(j01 * j01));
    let inv = 1.0 / det;
    let sol = [
        dot3([c00, c01, c02], err) * inv,
        dot3([c01, c11, c12], err) * inv,
        dot3([c02, c12, c22], err) * inv,
    ];
    sol.iter().all(|v| v.is_finite()).then_some(sol)
}

type JointLimits = (f64, f64);
type ActiveJoint = (usize, Option<JointLimits>, [f64; 3]);

fn build_active_jjt(
    path: &[PathNode],
    jw: &[Se3],
    pos: [f64; 3],
    lambda: f64,
    active: &mut Vec<ActiveJoint>,
) -> [f64; 6] {
    active.clear();
    let l2 = lambda * lambda;
    let mut sym = [l2, 0.0, 0.0, l2, 0.0, l2];
    for (i, node) in path.iter().enumerate() {
        let (Some(col), Some(jp)) = (node.jcol, jw.get(i)) else {
            continue;
        };
        let jv = match node.spec {
            MotionSpec::Revolute(Some(u)) => cross3(jp.transform_vec(u), sub3(pos, jp.pos)),
            MotionSpec::Prismatic(Some(u)) => jp.transform_vec(u),
            MotionSpec::Fixed | MotionSpec::Revolute(None) | MotionSpec::Prismatic(None) => {
                continue;
            }
        };
        sym[0] = jv[0].mul_add(jv[0], sym[0]);
        sym[1] = jv[0].mul_add(jv[1], sym[1]);
        sym[2] = jv[0].mul_add(jv[2], sym[2]);
        sym[3] = jv[1].mul_add(jv[1], sym[3]);
        sym[4] = jv[1].mul_add(jv[2], sym[4]);
        sym[5] = jv[2].mul_add(jv[2], sym[5]);
        active.push((col, node.limits, jv));
    }
    sym
}

fn apply_active_step(
    q: &[f64],
    active: &[ActiveJoint],
    y: [f64; 3],
    cand: &mut [f64],
) -> Result<(), KinError> {
    cand.copy_from_slice(q);
    for &(col, limits, jv) in active {
        let raw = q.get(col).copied().unwrap_or(0.0) + dot3(jv, y);
        if !raw.is_finite() {
            return Err(KinError::NonFiniteInput);
        }
        let clamped = limits.map_or(0.0, |(lo, hi)| raw.clamp(lo, hi));
        if let Some(slot) = cand.get_mut(col) {
            *slot = clamped;
        }
    }
    Ok(())
}

pub(super) fn ik_damped_ls(
    chain: &Chain,
    target_link: usize,
    target_pos: [f64; 3],
    q0: &[f64],
    damping: f64,
    iters: usize,
) -> Result<Vec<f64>, KinError> {
    if !target_pos.iter().all(|v| v.is_finite()) || !damping.is_finite() {
        return Err(KinError::NonFiniteInput);
    }
    chain.validate()?;
    let count = chain.links.len();
    if target_link >= count {
        return Err(KinError::LinkOutOfRange {
            link: target_link,
            count,
        });
    }
    let (_, jmap) = check_q(chain, q0)?;
    let mut q = chain.clamp_q(q0)?;
    let path = ancestor_path(chain, &jmap, target_link);
    let mut jw = vec![Se3::identity(); path.len()];
    let mut active = Vec::with_capacity(path.len());
    let mut cand = q.clone();
    let mut lambda = damping.abs().max(1e-6);
    for _ in 0..iters {
        let pos = eval_path_jw(&path, &q, &mut jw);
        let err = sub3(target_pos, pos);
        let err_norm = norm3(err);
        if err_norm < 1e-8 {
            break;
        }
        let sym = build_active_jjt(&path, &jw, pos, lambda, &mut active);
        let Some(y) = solve_sym_3x3(sym, err) else {
            lambda *= 4.0;
            continue;
        };
        apply_active_step(&q, &active, y, &mut cand)?;
        let cerr_norm = norm3(sub3(target_pos, eval_path_pos(&path, &cand)));
        if cerr_norm < err_norm {
            std::mem::swap(&mut q, &mut cand);
            lambda = (lambda * 0.5).max(1e-6);
        } else {
            lambda = (lambda * 2.5).min(1e4);
        }
    }
    Ok(q)
}
