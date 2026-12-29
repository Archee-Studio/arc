use std::collections::BTreeMap;
use std::io::{ErrorKind, Write};
use std::process::{Command, Stdio};

use arc_kernel::geom::Vec3;

use crate::error::SimError;
use crate::mujoco::{MujocoSimReport, MujocoSimSpec, evaluate_mujoco_report};

const MUJOCO_RUNNER_PY: &str = r#"
import math, sys
buf = sys.stdin.buffer
def rd():
    line = buf.readline()
    if not line:
        raise SystemExit(2)
    return line.decode("utf-8").rstrip("\n")
header = rd()
if header != "ARC_MJCF_SPEC_V1":
    sys.stderr.write("invalid header\n")
    raise SystemExit(2)
duration = float(rd().split(" ", 1)[1])
timestep = float(rd().split(" ", 1)[1])
grav = [float(x) for x in rd().split(" ", 1)[1].split()]
ctrl_raw = rd().split(" ", 1)[1]
ctrl_targets = [float(x) for x in ctrl_raw.split(",") if x]
sites_raw = rd().split(" ", 1)[1]
site_names = [x for x in sites_raw.split(",") if x]
xml_len = int(rd().split(" ", 1)[1])
xml_bytes = buf.read(xml_len)
if len(xml_bytes) != xml_len:
    sys.stderr.write("truncated mjcf payload\n")
    raise SystemExit(2)
xml_text = xml_bytes.decode("utf-8")
try:
    import mujoco
    import numpy as np
except ImportError:
    sys.stdout.write("BACKEND_UNAVAILABLE=mujoco\n")
    raise SystemExit(0)
model = mujoco.MjModel.from_xml_string(xml_text)
model.opt.timestep = timestep
model.opt.gravity[0] = grav[0]
model.opt.gravity[1] = grav[1]
model.opt.gravity[2] = grav[2]
data = mujoco.MjData(model)
for i in range(min(len(ctrl_targets), int(model.nu))):
    data.ctrl[i] = ctrl_targets[i]
steps = max(1, int(math.ceil(duration / timestep)))
stable = True
max_torque = 0.0
max_force = 0.0
max_pen = 0.0
wrench = np.zeros(6, dtype=np.float64)
for _ in range(steps):
    mujoco.mj_step(model, data)
    for v in data.qpos:
        if not math.isfinite(float(v)):
            stable = False
    for v in data.qvel:
        if not math.isfinite(float(v)):
            stable = False
    for v in data.qfrc_actuator:
        fv = float(v)
        if not math.isfinite(fv):
            stable = False
        else:
            max_torque = max(max_torque, abs(fv))
    if not stable:
        break
    for ci in range(int(data.ncon)):
        c = data.contact[ci]
        pen = max(0.0, -float(c.dist))
        max_pen = max(max_pen, pen)
        mujoco.mj_contactForce(model, data, ci, wrench)
        fn = math.hypot(wrench[0], wrench[1], wrench[2])
        if math.isfinite(fn):
            max_force = max(max_force, fn)
sys.stdout.write("ARC_MJCF_REPORT_V1\n")
sys.stdout.write(f"STEPS={steps}\n")
sys.stdout.write(f"SIM_TIME={float(data.time)!r}\n")
sys.stdout.write(f"STABLE={1 if stable else 0}\n")
sys.stdout.write(f"MAX_TORQUE={max_torque!r}\n")
sys.stdout.write(f"MAX_CONTACT_FORCE={max_force!r}\n")
sys.stdout.write(f"MAX_PENETRATION={max_pen!r}\n")
qpos_csv = ",".join(repr(float(v)) for v in data.qpos)
sys.stdout.write(f"QPOS={qpos_csv}\n")
for name in site_names:
    sid = mujoco.mj_name2id(model, mujoco.mjtObj.mjOBJ_SITE, name)
    if sid >= 0:
        p = data.site_xpos[sid]
        sys.stdout.write(f"SITE={name}\t{float(p[0])!r}\t{float(p[1])!r}\t{float(p[2])!r}\n")
"#;

fn serialize_mujoco_stdin(spec: &MujocoSimSpec) -> Vec<u8> {
    let ctrl_csv = spec
        .ctrl_targets
        .iter()
        .map(|v| format!("{v:.17e}"))
        .collect::<Vec<_>>()
        .join(",");
    let site_csv = spec
        .target_sites
        .iter()
        .map(|t| t.name.as_str())
        .collect::<Vec<_>>()
        .join(",");
    let xml_bytes = spec.mjcf_xml.as_bytes();
    let header = format!(
        "ARC_MJCF_SPEC_V1\nDURATION {:.17e}\nTIMESTEP {:.17e}\nGRAVITY {:.17e} {:.17e} {:.17e}\nCTRL {ctrl_csv}\nSITES {site_csv}\nXML_LEN {}\n",
        spec.duration_s,
        spec.timestep_s,
        spec.gravity.x,
        spec.gravity.y,
        spec.gravity.z,
        xml_bytes.len(),
    );
    let mut payload = header.into_bytes();
    payload.extend_from_slice(xml_bytes);
    payload
}

fn parse_f64_out(raw: &str, field: &str) -> Result<f64, SimError> {
    raw.trim().parse::<f64>().map_err(|err| SimError::InvalidOutput {
        backend: "mujoco",
        detail: format!("invalid float for '{field}' ('{raw}'): {err}"),
    })
}

fn parse_mujoco_stdout(stdout: &str) -> Result<Option<MujocoSimReport>, SimError> {
    let trimmed = stdout.trim();
    if trimmed == "BACKEND_UNAVAILABLE=mujoco" {
        return Ok(None);
    }
    let mut lines = stdout.lines();
    let first = lines.next().unwrap_or("");
    if first != "ARC_MJCF_REPORT_V1" {
        return Err(SimError::InvalidOutput {
            backend: "mujoco",
            detail: format!("unexpected report header '{first}'"),
        });
    }
    let mut steps = 0_u64;
    let mut sim_time_s = 0.0_f64;
    let mut stable = false;
    let mut max_abs_torque_nm = 0.0_f64;
    let mut max_contact_force_n = 0.0_f64;
    let mut max_penetration_m = 0.0_f64;
    let mut final_qpos = Vec::new();
    let mut site_positions = BTreeMap::new();

    for line in lines {
        if line.is_empty() {
            continue;
        }
        let (k, v) = line.split_once('=').ok_or_else(|| SimError::InvalidOutput {
            backend: "mujoco",
            detail: format!("malformed output line '{line}'"),
        })?;
        match k {
            "STEPS" => {
                steps = v.trim().parse::<u64>().map_err(|err| SimError::InvalidOutput {
                    backend: "mujoco",
                    detail: format!("invalid STEPS '{v}': {err}"),
                })?;
            }
            "SIM_TIME" => sim_time_s = parse_f64_out(v, "SIM_TIME")?,
            "STABLE" => stable = v.trim() == "1",
            "MAX_TORQUE" => max_abs_torque_nm = parse_f64_out(v, "MAX_TORQUE")?,
            "MAX_CONTACT_FORCE" => max_contact_force_n = parse_f64_out(v, "MAX_CONTACT_FORCE")?,
            "MAX_PENETRATION" => max_penetration_m = parse_f64_out(v, "MAX_PENETRATION")?,
            "QPOS" => {
                if !v.trim().is_empty() {
                    for tok in v.split(',') {
                        final_qpos.push(parse_f64_out(tok, "QPOS")?);
                    }
                }
            }
            "SITE" => {
                let parts: Vec<&str> = v.split('\t').collect();
                let name = parts.first().copied().ok_or_else(|| SimError::InvalidOutput {
                    backend: "mujoco",
                    detail: "missing site name".to_owned(),
                })?;
                let x = parse_f64_out(parts.get(1).copied().unwrap_or(""), "SITE.x")?;
                let y = parse_f64_out(parts.get(2).copied().unwrap_or(""), "SITE.y")?;
                let z = parse_f64_out(parts.get(3).copied().unwrap_or(""), "SITE.z")?;
                let _prev = site_positions.insert(name.to_owned(), Vec3::new(x, y, z));
            }
            _ => {}
        }
    }

    Ok(Some(MujocoSimReport {
        steps,
        sim_time_s,
        stable,
        max_abs_torque_nm,
        max_contact_force_n,
        max_penetration_m,
        final_qpos,
        site_positions,
        passed: false,
        violations: Vec::new(),
    }))
}

pub fn run_mujoco_python(spec: &MujocoSimSpec, python_cmd: &str) -> Result<MujocoSimReport, SimError> {
    let _preflight = spec.validate()?;
    if python_cmd.trim().is_empty() || python_cmd.contains('\0') {
        return Err(SimError::InvalidSpec {
            field: "python_cmd",
            detail: "must be a non-empty executable path without NUL bytes".to_owned(),
        });
    }
    let payload = serialize_mujoco_stdin(spec);
    let mut child = Command::new(python_cmd)
        .arg("-c")
        .arg(MUJOCO_RUNNER_PY)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| {
            if err.kind() == ErrorKind::NotFound {
                SimError::BackendUnavailable {
                    backend: "mujoco",
                    hint: format!("python interpreter '{python_cmd}' not found; install python3 and mujoco"),
                }
            } else {
                SimError::SubprocessIo {
                    backend: "mujoco",
                    detail: err.to_string(),
                }
            }
        })?;

    if let Some(mut stdin) = child.stdin.take()
        && let Err(err) = stdin.write_all(&payload)
        && err.kind() != ErrorKind::BrokenPipe
    {
        return Err(SimError::SubprocessIo {
            backend: "mujoco",
            detail: err.to_string(),
        });
    }

    let output = child.wait_with_output().map_err(|err| SimError::SubprocessIo {
        backend: "mujoco",
        detail: err.to_string(),
    })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        return Err(SimError::SubprocessFailed {
            backend: "mujoco",
            exit_code: output.status.code(),
            stderr,
        });
    }

    let stdout = String::from_utf8(output.stdout).map_err(|err| SimError::InvalidOutput {
        backend: "mujoco",
        detail: format!("non-utf8 stdout: {err}"),
    })?;

    let mut report = parse_mujoco_stdout(&stdout)?.ok_or_else(|| SimError::BackendUnavailable {
        backend: "mujoco",
        hint: "python package 'mujoco' is not installed (run `pip install mujoco`)".to_owned(),
    })?;

    evaluate_mujoco_report(spec, &mut report);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::MUJOCO_RUNNER_PY;

    #[test]
    fn runner_uses_numpy_float64_contact_wrench_buffer() {
        assert!(MUJOCO_RUNNER_PY.contains("import numpy as np"));
        assert!(MUJOCO_RUNNER_PY.contains("wrench = np.zeros(6, dtype=np.float64)"));
        assert!(!MUJOCO_RUNNER_PY.contains("wrench = [0.0] * 6"));
    }
}
