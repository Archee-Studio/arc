import json
import math
import os
import re
import subprocess
import tempfile
from collections import Counter
from pathlib import Path

import ezdxf
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepGProp import BRepGProp
from OCP.GProp import GProp_GProps
from OCP.IFSelect import IFSelect_RetDone
from OCP.STEPControl import STEPControl_AsIs, STEPControl_Reader, STEPControl_Writer
from OCP.TopAbs import TopAbs_FACE, TopAbs_SOLID
from OCP.TopExp import TopExp_Explorer


FLANGE_TARGETS = (
    "dwg-r10 dwg-r11 dwg-r12 dwg-r13 dwg-r14 dwg-ac15 dwg-ac18 "
    "dwg-ac21 dwg-ac24 dwg-ac27 dwg-ac32 dxf dxf-binary dxf-r12"
).split()

PART_TARGETS = ["dwg-ac32", "dwg-ac27", "dxf", "dxf-r12"]

PARTS = [
    ("examples/flange.arcl", "flange", FLANGE_TARGETS),
    ("cli/arc/tests/data/split_housing.arcl", "split_housing", PART_TARGETS),
    ("pkg/paper/tests/data/stand.arcl", "stand", PART_TARGETS),
    ("pkg/paper/tests/data/clamp.arcl", "clamp", PART_TARGETS),
    ("pkg/paper/tests/data/box.arcl", "box", PART_TARGETS),
]


def require(condition, detail):
    if not condition:
        raise ValueError(detail)


def count(shape, kind):
    explorer = TopExp_Explorer(shape, kind)
    n = 0
    while explorer.More():
        n += 1
        explorer.Next()
    return n


def volume_of(shape):
    props = GProp_GProps()
    BRepGProp.VolumeProperties_s(shape, props)
    return props.Mass()


def solid(file, expected_solids=None, expected_faces=None, expected_volume=None):
    reader = STEPControl_Reader()
    require(reader.ReadFile(str(file)) == IFSelect_RetDone, file)
    require(reader.TransferRoots() >= 1, "expected at least one STEP root")
    shape = reader.OneShape()
    require(BRepCheck_Analyzer(shape).IsValid(), f"invalid solid: {file}")
    solids = count(shape, TopAbs_SOLID)
    faces = count(shape, TopAbs_FACE)
    if expected_solids is not None:
        require(solids == expected_solids, f"solids {solids} != {expected_solids}")
    if expected_faces is not None:
        require(faces == expected_faces, f"faces {faces} != {expected_faces}")
    vol = volume_of(shape)
    require(vol > 0.0, f"non-positive volume: {vol}")
    if expected_volume is not None:
        require(math.isclose(vol, expected_volume, rel_tol=1e-8), f"{vol} != {expected_volume}")
    print(file.name, f"{solids} solid(s), {faces} face(s), volume {vol:.3f} mm3")
    return shape, solids, faces, vol


def cadaver_check(file):
    audit_raw = subprocess.check_output(["cadaver", "check", file], timeout=60)
    audit = json.loads(audit_raw)
    require(audit.get("clean") and audit.get("errors", 1) == 0, f"cadaver check failed: {audit}")
    info_raw = subprocess.check_output(["cadaver", "show", file], timeout=60)
    info = json.loads(info_raw)
    require(info.get("entity_count", 0) > 0, f"cadaver show empty: {info}")
    return info


def sheet(file, is_flange=False):
    doc = ezdxf.readfile(file)
    require(doc.units == 4, f"expected millimetres in {file}")
    space = doc.modelspace()
    circles = sorted(
        (e.dxf.handle, e.dxf.layer, tuple(round(x, 6) for x in e.dxf.center), round(e.dxf.radius, 6))
        for e in space.query("CIRCLE")
    )
    dims = sorted(
        (e.dxf.handle, e.dxf.layer, round(e.get_measurement(), 6))
        for e in space.query("DIMENSION")
    )
    if is_flange:
        require(sorted(r[-1] for r in circles) == [9] * 8 + [53.5, 79, 110], circles)
        require(sorted(r[-1] for r in dims) == [2, 22, 24, 158, 220], dims)
    inventory = Counter((e.dxftype(), e.dxf.layer) for e in space)
    audit = doc.audit()
    for finding in audit.errors + audit.fixes:
        print(file.name, finding.message)
    require(not audit.errors, f"DXF audit errors in {file}")
    print(file.name, len(space), "model entities,", len(audit.fixes), "repairs")
    return (circles, dims, inventory), len(audit.fixes)


def console(folder, stem, executable, targets, is_flange=False):
    script = folder / "audit.scr"
    script.write_text(
        '(setq selected (ssget "_X"))\n'
        '(princ (strcat "ARC_TOTAL=" (itoa (sslength selected))))\n'
        '(setq circles (ssget "_X" (list (cons 0 "CIRCLE"))))\n'
        '(princ (strcat "ARC_CIRCLES=" (itoa (if circles (sslength circles) 0))))\n'
        "_.AUDIT\n_No\n_.SAVEAS\n_2018\nsaved.dwg\n_.QUIT\n_Yes\n"
    )
    failures = []
    for target in targets:
        sub = folder / target
        sub.mkdir()
        source = sub / ("copy." + target[:3])
        log = ""
        try:
            subprocess.run(
                ["cadaver", "build", folder / f"{stem}.dxf", "--to", target, "-o", source],
                check=True,
                stdout=subprocess.PIPE,
                timeout=60,
            )
            run = subprocess.run(
                [executable, "/i", source.resolve(), "/s", script.resolve().with_suffix("")],
                cwd=sub,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT,
                timeout=90,
            )
            log = run.stdout.decode("utf-16-le" if b"\0" in run.stdout[:100] else "utf-8", "replace")
            markers = ["Total errors found 0 fixed 0"]
            if is_flange:
                total = 157 if target == "dwg-r10" else 159
                markers = [f"ARC_TOTAL={total}", "ARC_CIRCLES=13"] + markers
            for marker in markers:
                require(re.search(r"^" + marker + r"\b", log, re.M), f"missing {marker}")
            run.check_returncode()
            audit = subprocess.check_output(["cadaver", "check", sub / "saved.dwg"], timeout=60)
            require(json.loads(audit)["clean"], "check after SAVEAS failed")
            print(f"{stem} {target}: clean AutoCAD and cadaver audits")
        except (subprocess.SubprocessError, ValueError) as error:
            failures.append(f"{stem}/{target}")
            print(f"{stem} {target}", error, log[-800:])
    return failures


def verify_part(root, source_rel, stem, targets, executable):
    source = Path(source_rel)
    folder = root / stem
    folder.mkdir()
    is_flange = stem == "flange"
    print(f"=== {source_rel} ===")
    subprocess.run(
        [os.getenv("ARC", "arc"), "build", source, "--release", "--to", "step,dxf,dwg", "-o", folder],
        check=True,
    )
    expected_vol = (
        math.pi * (110**2 * 22 + 79**2 * 2 - 53.5**2 * 24 - 8 * 9**2 * 22)
        if is_flange
        else None
    )
    shape, solids, faces, vol = solid(
        folder / f"{stem}.step",
        expected_solids=1 if is_flange else None,
        expected_faces=14 if is_flange else None,
        expected_volume=expected_vol,
    )
    writer = STEPControl_Writer()
    require(writer.Transfer(shape, STEPControl_AsIs) == IFSelect_RetDone, "STEP transfer failed")
    copy = folder / "returned.step"
    require(writer.Write(str(copy)) == IFSelect_RetDone, "STEP write failed")
    solid(copy, expected_solids=solids, expected_faces=faces, expected_volume=vol)

    dxf_path = folder / f"{stem}.dxf"
    dwg_path = folder / f"{stem}.dwg"
    original, before = sheet(dxf_path, is_flange=is_flange)
    cadaver_check(dxf_path)
    cadaver_check(dwg_path)
    result = folder / "returned.dxf"
    subprocess.run(["cadaver", "build", dwg_path, "--to", "dxf", "-o", result], check=True)
    returned, after = sheet(result, is_flange=is_flange)
    require(original == returned, f"{stem}: model layers, circles or dimensions changed")
    require(before == after == 0, f"{stem}: drawing exchange needs repairs")
    if executable:
        return console(folder, stem, executable, targets, is_flange=is_flange)
    return []


def verify(out):
    executable = os.getenv("ACCORE")
    failures = []
    for source_rel, stem, targets in PARTS:
        failures.extend(verify_part(out, source_rel, stem, targets, executable))
    if not executable:
        print("AutoCAD not run. Set ACCORE to the Core Console executable.")
    require(not failures, f"AutoCAD failures: {failures}")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=".") as folder:
        verify(Path(folder).resolve().relative_to(Path.cwd()))
