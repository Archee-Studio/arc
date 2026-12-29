from __future__ import annotations

import json
import tempfile
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any

from arc_sdk import (
    ArcError,
    KnobDef,
    MetricRule,
    check_playground_health,
    post_playground_check,
    write_knobs_file,
)


class _StubPlaygroundServer:
    def __init__(self, *, healthy: bool = True) -> None:
        self.healthy = healthy
        self.last_path: str = ""
        self.last_body: dict[str, Any] = {}
        outer = self

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, format: str, *args: object) -> None:
                return

            def _send_json(self, code: int, payload: object) -> None:
                raw = json.dumps(payload).encode("utf-8")
                self.send_response(code)
                self.send_header("Content-Type", "application/json; charset=utf-8")
                self.send_header("Content-Length", str(len(raw)))
                self.end_headers()
                self.wfile.write(raw)

            def do_GET(self) -> None:
                if self.path == "/health":
                    if outer.healthy:
                        self._send_json(200, {"ok": True})
                    else:
                        self._send_json(503, {"ok": False})
                    return
                self._send_json(404, {"error": "not found"})

            def do_POST(self) -> None:
                length = int(self.headers.get("Content-Length", "0"))
                body = json.loads(self.rfile.read(length).decode("utf-8"))
                outer.last_path = self.path
                outer.last_body = body
                if self.path in ("/check", "/full"):
                    if body.get("id") == "missing":
                        self._send_json(400, {"error": "no such machine"})
                        return
                    if body.get("id") == "list_resp":
                        self._send_json(200, [1, 2, 3])
                        return
                    self._send_json(
                        200,
                        {
                            "ok": True,
                            "id": body.get("id"),
                            "full": self.path == "/full",
                            "values": body.get("values"),
                        },
                    )
                    return
                self._send_json(404, {"error": "not found"})

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.port = int(self.server.server_address[1])
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)

    def __enter__(self) -> _StubPlaygroundServer:
        self.thread.start()
        return self

    def __exit__(self, *args: object) -> None:
        self.server.shutdown()
        self.server.server_close()
        self.thread.join(timeout=2.0)


class TestPlaygroundSdk(unittest.TestCase):
    def test_knob_and_rule_validation(self) -> None:
        knob = KnobDef(
            input="bore",
            name="Bore diameter",
            from_val=10.0,
            to_val=40.0,
            at=20.0,
            unit="mm",
            step=0.5,
            turns=True,
        )
        self.assertEqual(
            knob.to_dict(),
            {
                "input": "bore",
                "name": "Bore diameter",
                "unit": "mm",
                "from": 10.0,
                "to": 40.0,
                "at": 20.0,
                "step": 0.5,
                "turns": True,
            },
        )
        with self.assertRaises(ValueError):
            KnobDef(input="x", name="X", from_val=10.0, to_val=5.0, at=7.0)
        with self.assertRaises(ValueError):
            KnobDef(input="x", name="X", from_val=0.0, to_val=10.0, at=12.0)
        with self.assertRaises(ValueError):
            KnobDef(input="x", name="X", from_val=0.0, to_val=10.0, at=float("nan"))
        with self.assertRaises(ValueError):
            KnobDef(input="x", name="X", from_val=0.0, to_val=float("inf"), at=1.0)
        with self.assertRaises(ValueError):
            KnobDef(input="x", name="X", from_val=0.0, to_val=10.0, at=5.0, step=0.0)
        with self.assertRaises(ValueError):
            KnobDef(input="x", name="X", from_val=True, to_val=10.0, at=5.0)
        with self.assertRaises(ValueError):
            MetricRule(input="m", name="M", at=1.0, power=float("nan"), most=10.0)

    def test_write_knobs_file_atomic_and_duplicate_rejection(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / "nested" / "rig.knobs.json"
            knobs = [
                KnobDef(input="wall", name="Wall thickness", from_val=2.0, to_val=12.0, at=5.0, unit="mm"),
                KnobDef(input="span", name="Bearing span", from_val=100.0, to_val=500.0, at=250.0, unit="mm", step=5.0),
            ]
            rules = [
                MetricRule(input="wall", name="Safety factor", at=5.0, power=2.0, most=4.0, unit="", hot="^wall")
            ]
            written = write_knobs_file(
                target,
                "rotor_rig",
                "Rotor Rig",
                knobs,
                rules,
                file="rig.arcl",
                holds="^base",
                hot={"inv_0": "^wall"},
                made={"wall": "C45"},
            )
            self.assertEqual(written, target)
            data = json.loads(target.read_text(encoding="utf-8"))
            self.assertEqual(data["id"], "rotor_rig")
            self.assertEqual(data["name"], "Rotor Rig")
            self.assertEqual(data["file"], "rig.arcl")
            self.assertEqual(data["holds"], "^base")
            self.assertEqual(data["hot"], {"inv_0": "^wall"})
            self.assertEqual(data["made"], {"wall": "C45"})
            self.assertEqual(len(data["knobs"]), 2)
            self.assertEqual(data["knobs"][0]["from"], 2.0)
            self.assertEqual(data["knobs"][0]["to"], 12.0)
            self.assertEqual(len(data["rules"]), 1)
            self.assertEqual(list(target.parent.iterdir()), [target])

            updated = write_knobs_file(
                target,
                "rotor_rig",
                "Rotor Rig v2",
                [KnobDef(input="wall", name="Wall", from_val=3.0, to_val=10.0, at=6.0)],
            )
            self.assertEqual(json.loads(updated.read_text(encoding="utf-8"))["name"], "Rotor Rig v2")

            with self.assertRaises(ValueError):
                write_knobs_file(
                    target,
                    "dup",
                    "Dup",
                    [
                        KnobDef(input="wall", name="A", from_val=1.0, to_val=2.0, at=1.5),
                        KnobDef(input="wall", name="B", from_val=1.0, to_val=2.0, at=1.5),
                    ],
                )

    def test_health_and_post_check_over_loopback(self) -> None:
        with _StubPlaygroundServer(healthy=True) as srv:
            self.assertTrue(check_playground_health(port=srv.port))
            res = post_playground_check("rotor_rig", {"wall": 6.5}, port=srv.port)
            self.assertTrue(res["ok"])
            self.assertFalse(res["full"])
            self.assertEqual(srv.last_path, "/check")
            self.assertEqual(srv.last_body, {"id": "rotor_rig", "values": {"wall": 6.5}})

            full_res = post_playground_check("rotor_rig", {"wall": 7.0}, port=srv.port, full=True)
            self.assertTrue(full_res["full"])
            self.assertEqual(srv.last_path, "/full")

            with self.assertRaises(ArcError) as ctx:
                post_playground_check("missing", {"wall": 5.0}, port=srv.port)
            self.assertIn("400", str(ctx.exception))

            with self.assertRaises(ArcError):
                post_playground_check("list_resp", {}, port=srv.port)

        with _StubPlaygroundServer(healthy=False) as unhealthy:
            self.assertFalse(check_playground_health(port=unhealthy.port))

        with _StubPlaygroundServer(healthy=True) as closed:
            dead_port = closed.port
        self.assertFalse(check_playground_health(port=dead_port, timeout_s=0.5))
        with self.assertRaises(ArcError):
            post_playground_check("rotor_rig", {"wall": 5.0}, port=dead_port, timeout_s=0.5)

        with self.assertRaises(ValueError):
            check_playground_health(port=0)
        with self.assertRaises(ValueError):
            post_playground_check("rotor_rig", {"wall": float("nan")}, port=4173)
        with self.assertRaises(ValueError):
            post_playground_check("rotor_rig", {"wall": True}, port=4173)


if __name__ == "__main__":
    unittest.main()
