use std::collections::BTreeMap;
use std::fmt::Debug;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::{Arc, Barrier, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::engine::PlaygroundEngine;
use crate::error::PlaygroundError;
use crate::server::http::{is_valid_loopback_host, is_valid_origin, validate_and_decode_path};
use crate::json::parse::parse_json;
use crate::knobs::{parse_knob_spec, resolve_contained_path, validate_values};
use crate::knobs::discover::synthesize_spec_from_arcl;
use crate::server::queue::{Lane, PriorityQueue};
use crate::server::{PlaygroundOptions, start_background};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const SAMPLE_ARCL: &str = "\
use std.mcad.shape.{cylinder}

pub part DeltaArm(upper: Length = 400 mm, radius: Length = 20 mm) {
    let limit: Length = 500 mm
    arm = cylinder(2 * radius, upper)
    require upper <= limit, \"upper arm exceeds reach limit\"
    require radius >= 10 mm, \"radius too small\"
}
";

const SAMPLE_KNOBS_JSON: &str = r#"{
  "id": "delta_arm",
  "name": "Delta Arm",
  "file": "arm.arcl",
  "holds": "^base",
  "hot": { "deltaarm.inv_0": "^arm" },
  "knobs": [
    { "input": "upper", "name": "Upper arm", "unit": "mm", "from": 250, "to": 650, "at": 400, "step": 1 },
    { "input": "radius", "name": "Radius", "unit": "mm", "from": 5, "to": 40, "at": 20, "step": 1 }
  ]
}"#;

fn ensure(cond: bool, msg: &str) -> TestResult {
    if cond {
        Ok(())
    } else {
        Err(msg.into())
    }
}

fn ensure_eq<T: PartialEq + Debug>(left: &T, right: &T, label: &str) -> TestResult {
    if left == right {
        Ok(())
    } else {
        Err(format!("{label}: left={left:?}, right={right:?}").into())
    }
}

fn make_temp_dir(tag: &str) -> Result<PathBuf, std::io::Error> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0_u128, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!(
        "arc_playground_{tag}_{}_{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn send_http(
    port: u16,
    raw_request: &str,
) -> Result<(u16, String, Vec<u8>), Box<dyn std::error::Error>> {
    let mut stream = TcpStream::connect(("127.0.0.1", port))?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.write_all(raw_request.as_bytes())?;
    stream.flush()?;
    let mut response = Vec::new();
    let _bytes = stream.read_to_end(&mut response)?;
    let split = response
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or("missing HTTP header terminator")?;
    let head = std::str::from_utf8(response.get(..split).ok_or("bad head slice")?)?.to_owned();
    let body = response
        .get(split.saturating_add(4)..)
        .ok_or("bad body slice")?
        .to_vec();
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or("missing HTTP status code")?;
    Ok((status, head, body))
}

#[test]
fn host_origin_and_path_guards() {
    assert!(is_valid_loopback_host("localhost:4173"));
    assert!(is_valid_loopback_host("127.0.0.1:8080"));
    assert!(!is_valid_loopback_host("evil.test:4173"));
    assert!(!is_valid_loopback_host("127.0.0.1"));
    assert!(!is_valid_loopback_host("localhost:0"));
    assert!(!is_valid_loopback_host("127.0.0.1:abc"));

    assert!(is_valid_origin("http://localhost:4173", "localhost:4173"));
    assert!(is_valid_origin("http://127.0.0.1:4173/", "127.0.0.1:4173"));
    assert!(!is_valid_origin("http://evil.test", "127.0.0.1:4173"));
    assert!(!is_valid_origin("http://localhost:4173@evil.test", "localhost:4173"));

    assert_eq!(validate_and_decode_path("/health").as_deref(), Some("/health"));
    assert!(validate_and_decode_path("/..%2f..%2fCargo.toml").is_none());
    assert!(validate_and_decode_path("/%2e%2e/secret").is_none());
    assert!(validate_and_decode_path("/a/../b").is_none());
    assert!(validate_and_decode_path("/a%00b").is_none());
}

#[test]
fn knob_validation_and_path_containment() -> TestResult {
    let dir = make_temp_dir("contain")?;
    fs::write(dir.join("arm.arcl"), SAMPLE_ARCL)?;

    let spec = parse_knob_spec(SAMPLE_KNOBS_JSON, Some("arm.json".to_owned()))?;
    let mut vals = BTreeMap::new();
    let _ = vals.insert("upper".to_owned(), 450.0);
    let ok_vals = validate_values(&spec, &vals)?;
    ensure_eq(&ok_vals.get("upper"), &Some(&450.0), "upper value")?;
    ensure_eq(&ok_vals.get("radius"), &Some(&20.0), "default radius")?;

    let mut bad_range = BTreeMap::new();
    let _ = bad_range.insert("upper".to_owned(), 999.0);
    ensure(
        matches!(
            validate_values(&spec, &bad_range),
            Err(PlaygroundError::OutOfRange { .. })
        ),
        "out of range rejected",
    )?;

    let mut bad_nan = BTreeMap::new();
    let _ = bad_nan.insert("upper".to_owned(), f64::NAN);
    ensure(
        matches!(
            validate_values(&spec, &bad_nan),
            Err(PlaygroundError::NotFinite(_))
        ),
        "NaN rejected",
    )?;

    ensure(
        resolve_contained_path(&dir, "arm.arcl").is_ok(),
        "contained file allowed",
    )?;
    ensure(
        matches!(
            resolve_contained_path(&dir, "../Cargo.toml"),
            Err(PlaygroundError::Forbidden(_))
        ),
        "parent traversal rejected",
    )?;
    ensure(
        matches!(
            resolve_contained_path(&dir, "/etc/hosts"),
            Err(PlaygroundError::Forbidden(_))
        ),
        "absolute path rejected",
    )?;

    drop(fs::remove_dir_all(&dir));
    Ok(())
}

#[test]
fn engine_override_check_glb_and_sweep() -> TestResult {
    let dir = make_temp_dir("engine")?;
    fs::write(dir.join("arm.arcl"), SAMPLE_ARCL)?;

    let synth = synthesize_spec_from_arcl("arm", "arm.arcl", SAMPLE_ARCL);
    ensure_eq(&synth.id.as_str(), &"arm", "synth id")?;
    ensure_eq(&synth.knobs.len(), &2_usize, "synth knob count")?;

    let spec = parse_knob_spec(SAMPLE_KNOBS_JSON, None)?;
    let engine = PlaygroundEngine::new(dir.clone());

    let mut pass_vals = BTreeMap::new();
    let _ = pass_vals.insert("upper".to_owned(), 400.0);
    let pass_rep = engine.check(&spec, &pass_vals, false)?;
    ensure(pass_rep.pass, "expected passing report")?;
    ensure(pass_rep.problems.is_empty(), "expected zero problems")?;

    let mut fail_vals = BTreeMap::new();
    let _ = fail_vals.insert("upper".to_owned(), 600.0);
    let fail_rep = engine.check(&spec, &fail_vals, false)?;
    ensure(!fail_rep.pass, "expected failing report")?;
    ensure(
        fail_rep.problems.iter().any(|p| p.cause == "invariant"),
        "expected invariant failure cause",
    )?;

    let glb = engine.build_glb(&spec, &pass_vals)?;
    ensure_eq(&glb.get(..4), &Some(b"glTF".as_slice()), "glb magic")?;

    let edges = engine.sweep_edges(&spec, &pass_vals)?;
    let upper_row = edges.get("upper").ok_or("missing upper edge row")?;
    ensure_eq(&upper_row.len(), &25_usize, "edge sample count")?;
    ensure_eq(&upper_row.first(), &Some(&true), "edge start passes")?;
    ensure_eq(&upper_row.last(), &Some(&false), "edge end fails")?;

    drop(fs::remove_dir_all(&dir));
    Ok(())
}

#[test]
fn priority_queue_foreground_before_background() -> TestResult {
    let queue = Arc::new(PriorityQueue::new(1, 1));
    let holder = queue.acquire(Lane::Fast);
    let order = Arc::new(Mutex::new(Vec::<&'static str>::new()));
    let slow_ready = Arc::new(Barrier::new(2));

    let q_slow = Arc::clone(&queue);
    let ord_slow = Arc::clone(&order);
    let b_slow = Arc::clone(&slow_ready);
    let slow_thread = thread::spawn(move || {
        let _wait = b_slow.wait();
        let _guard = q_slow.acquire(Lane::Slow);
        ord_slow
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push("slow");
    });

    let _wait = slow_ready.wait();
    thread::sleep(Duration::from_millis(30));

    let q_fast = Arc::clone(&queue);
    let ord_fast = Arc::clone(&order);
    let fast_thread = thread::spawn(move || {
        let _guard = q_fast.acquire(Lane::Fast);
        ord_fast
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push("fast");
    });

    thread::sleep(Duration::from_millis(30));
    drop(holder);

    drop(slow_thread.join());
    drop(fast_thread.join());

    let recorded = order
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    ensure_eq(&recorded, &vec!["fast", "slow"], "fast before slow")?;

    let default_q = PriorityQueue::default();
    let s1 = default_q.acquire(Lane::Slow);
    let s2 = default_q.acquire(Lane::Slow);
    let s3 = default_q.acquire(Lane::Slow);
    let f4 = default_q.acquire(Lane::Fast);
    drop((f4, s3, s2, s1));
    Ok(())
}

#[test]
fn server_refuses_non_loopback_host() -> TestResult {
    let dir = make_temp_dir("non_loopback")?;
    let mut opts = PlaygroundOptions::new(dir.clone());
    opts.host = "0.0.0.0".to_owned();
    opts.port = 0;
    ensure(
        matches!(start_background(opts), Err(PlaygroundError::Forbidden(_))),
        "non-loopback bind must be rejected",
    )?;
    drop(fs::remove_dir_all(&dir));
    Ok(())
}

#[test]
fn http_server_endpoints_and_security() -> TestResult {
    let dir = make_temp_dir("http")?;
    let knobs_dir = dir.join("knobs");
    fs::create_dir_all(&knobs_dir)?;
    fs::write(dir.join("arm.arcl"), SAMPLE_ARCL)?;
    fs::write(knobs_dir.join("arm.json"), SAMPLE_KNOBS_JSON)?;

    let opts = PlaygroundOptions {
        host: "127.0.0.1".to_owned(),
        port: 0,
        root_dir: dir.clone(),
        target_file: Some(dir.join("arm.arcl")),
        knobs_dir: Some(knobs_dir),
    };
    let mut server = start_background(opts)?;
    let port = server.port();

    let (status, _, body) = send_http(
        port,
        &format!("GET /health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
    )?;
    ensure_eq(&status, &200_u16, "health status")?;
    ensure_eq(&std::str::from_utf8(&body)?, &"{\"ok\":true}", "health body")?;

    let (status, _, body) = send_http(
        port,
        &format!("GET /knobs HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
    )?;
    ensure_eq(&status, &200_u16, "knobs status")?;
    let knobs_json = parse_json(std::str::from_utf8(&body)?)?;
    let arr = knobs_json.as_arr().ok_or("expected array from /knobs")?;
    ensure_eq(&arr.len(), &1_usize, "knobs count")?;
    ensure_eq(
        &arr.first().and_then(|v| v.get_str("id")),
        &Some("delta_arm"),
        "knobs id",
    )?;

    let (status, _, _) = send_http(
        port,
        &format!(
            "GET /health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://evil.test\r\n\r\n"
        ),
    )?;
    ensure_eq(&status, &403_u16, "evil origin rejected")?;

    let (status, _, _) = send_http(
        port,
        "GET /health HTTP/1.1\r\nHost: evil.test:80\r\n\r\n",
    )?;
    ensure_eq(&status, &403_u16, "evil host rejected")?;

    let (status, _, _) = send_http(
        port,
        &format!("GET /..%2f..%2fCargo.toml HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
    )?;
    ensure_eq(&status, &404_u16, "traversal rejected")?;

    let bad_body = r#"{"id":"delta_arm","values":{"upper":9999}}"#;
    let (status, _, _) = send_http(
        port,
        &format!(
            "POST /check HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: {}\r\n\r\n{bad_body}",
            bad_body.len()
        ),
    )?;
    ensure_eq(&status, &400_u16, "out-of-range rejected")?;

    let ok_body = r#"{"id":"delta_arm","values":{"upper":400}}"#;
    let (status, _, body) = send_http(
        port,
        &format!(
            "POST /check HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: {}\r\n\r\n{ok_body}",
            ok_body.len()
        ),
    )?;
    ensure_eq(&status, &200_u16, "check pass status")?;
    let check_json = parse_json(std::str::from_utf8(&body)?)?;
    ensure_eq(&check_json.get_bool("pass"), &Some(true), "check pass")?;

    let fail_body = r#"{"id":"delta_arm","values":{"upper":600}}"#;
    let (status, _, body) = send_http(
        port,
        &format!(
            "POST /full HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: {}\r\n\r\n{fail_body}",
            fail_body.len()
        ),
    )?;
    ensure_eq(&status, &200_u16, "full fail status")?;
    let full_json = parse_json(std::str::from_utf8(&body)?)?;
    ensure_eq(&full_json.get_bool("pass"), &Some(false), "full fail")?;

    let (status, _, body) = send_http(
        port,
        &format!(
            "POST /glb HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: {}\r\n\r\n{ok_body}",
            ok_body.len()
        ),
    )?;
    ensure_eq(&status, &200_u16, "glb status")?;
    ensure_eq(&body.get(..4), &Some(b"glTF".as_slice()), "glb header")?;

    let (status, _, body) = send_http(
        port,
        &format!(
            "POST /edges HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: {}\r\n\r\n{ok_body}",
            ok_body.len()
        ),
    )?;
    ensure_eq(&status, &200_u16, "edges status")?;
    let edges_json = parse_json(std::str::from_utf8(&body)?)?;
    ensure_eq(
        &edges_json.get_arr("upper").map(<[_]>::len),
        &Some(25_usize),
        "edges len",
    )?;

    let (status, _, body) = send_http(
        port,
        &format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
    )?;
    ensure_eq(&status, &200_u16, "index status")?;
    ensure(
        std::str::from_utf8(&body)?.contains("<html"),
        "index html served",
    )?;

    let (status, head, body) = send_http(
        port,
        &format!("GET /model HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
    )?;
    ensure_eq(&status, &200_u16, "model status")?;
    ensure(
        head.contains("X-Model-Name: arm.arcl"),
        "model header name",
    )?;
    ensure_eq(&body.get(..4), &Some(b"glTF".as_slice()), "model glb magic")?;

    server.shutdown();
    drop(fs::remove_dir_all(&dir));
    Ok(())
}

#[test]
fn seat_conflict_and_edges_sweep() -> TestResult {
    let d = make_temp_dir("s")?;
    let src = "pub part G(housing_width:Length=260 mm,ss:Length=260 mm){let h=H(housing_width)\nlet s=S(ss)\nlet b=B()\nlet c=SpanCheck{name:\"shaft II\",member_a:[\"h\",\"l\"],member_b:[\"h\",\"r\"],actual_span:ss}}\npart H(w:Length){anchored_offset=0 mm\ndatums=Datums{l:-w/2,r:w/2}}\npart S(l:Length){anchored_offset=0 mm\ndatums=Datums{l:-l/2}}\npart B(){seat_spec=Seat{kind:\"flush_on_face\",host:\"h\",face_datum:\"l\"}}";
    fs::write(d.join("g.arcl"), src)?;
    let spec = parse_knob_spec(r#"{"id":"g","name":"G","file":"g.arcl","knobs":[{"input":"housing_width","name":"W","unit":"mm","from":260,"to":308,"at":260,"step":1}]}"#, None)?;
    let e = PlaygroundEngine::new(d.clone());
    let k = "housing_width".to_owned();
    ensure(e.check_fast(&spec, &BTreeMap::from([(k.clone(), 260.0)]))?.pass, "ok")?;
    let bad = e.check_fast(&spec, &BTreeMap::from([(k, 286.0)]))?;
    let p = bad.problems.first().ok_or("none")?;
    ensure(!bad.pass && p.cause == "seat" && p.message.contains("26.0 mm too short"), &p.message)?;
    let row = e.sweep_edges(&spec, &BTreeMap::new())?.remove("housing_width").ok_or("row")?;
    ensure(row.windows(2).any(|w| w == [true, false]), "edge")?;
    drop(fs::remove_dir_all(&d));
    Ok(())
}
