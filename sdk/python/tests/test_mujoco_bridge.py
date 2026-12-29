from __future__ import annotations

import builtins
import sys
import types
import unittest
from unittest.mock import patch

from arc_sdk import ArcBackendUnavailableError, preflight_mjcf, step_mujoco

VALID_MJCF = """
<mujoco model="delta_rig">
  <option timestep="0.002"/>
  <worldbody>
    <body name="base">
      <geom type="cylinder" size="0.1 0.02"/>
      <site name="s_base" pos="0 0 0"/>
      <body name="arm1">
        <joint name="j1" type="hinge" axis="0 1 0"/>
        <site name="s_tip" pos="0.2 0 0"/>
      </body>
    </body>
  </worldbody>
  <tendon>
    <spatial name="t1">
      <site site="s_base"/>
      <site site="s_tip"/>
    </spatial>
  </tendon>
  <equality>
    <connect body1="base" body2="arm1"/>
    <weld body1="world" body2="base"/>
  </equality>
  <actuator>
    <motor name="m1" joint="j1"/>
    <motor name="m_t1" tendon="t1"/>
  </actuator>
</mujoco>
"""


class TestMujocoBridge(unittest.TestCase):
    def test_preflight_valid_mjcf(self) -> None:
        info = preflight_mjcf(VALID_MJCF)
        self.assertEqual(info["model_name"], "delta_rig")
        self.assertAlmostEqual(info["timestep_s"], 0.002)
        self.assertEqual(info["body_count"], 2)
        self.assertEqual(info["joint_count"], 1)
        self.assertEqual(info["site_count"], 2)
        self.assertEqual(info["tendon_count"], 1)
        self.assertEqual(info["actuator_count"], 2)
        self.assertEqual(info["geom_count"], 1)
        self.assertEqual(info["body_names"], ["arm1", "base"])
        self.assertEqual(info["joint_names"], ["j1"])
        self.assertEqual(info["site_names"], ["s_base", "s_tip"])
        self.assertEqual(info["tendon_names"], ["t1"])
        self.assertEqual(info["actuator_names"], ["m1", "m_t1"])

    def test_preflight_rejects_invalid_mjcf(self) -> None:
        cases = [
            "",
            "<robot name='x'/>",
            "<mujoco><body name='b'/></mujoco>",
            "<mujoco><option timestep='0.5'/><worldbody/></mujoco>",
            "<mujoco><option timestep='abc'/><worldbody/></mujoco>",
            "<mujoco><worldbody><body name='a'/><body name='a'/></worldbody></mujoco>",
            "<mujoco><worldbody/><actuator><motor name='m' joint='missing'/></actuator></mujoco>",
            "<mujoco><worldbody/><tendon><spatial name='t'><site site='missing'/></spatial></tendon></mujoco>",
            "<mujoco><worldbody><body name='a'/></worldbody><equality><connect body1='a' body2='ghost'/></equality></mujoco>",
            "<mujoco><worldbody><</mujoco>",
        ]
        for xml in cases:
            with self.assertRaises(ValueError, msg=f"expected failure for {xml!r}"):
                preflight_mjcf(xml)

    def test_step_mujoco_validates_inputs(self) -> None:
        with self.assertRaises(ValueError):
            step_mujoco(VALID_MJCF, steps=0)
        with self.assertRaises(ValueError):
            step_mujoco(VALID_MJCF, steps=5, ctrl=[1.0, 2.0, 3.0])
        with self.assertRaises(ValueError):
            step_mujoco(VALID_MJCF, steps=5, ctrl=[float("nan")])
        with self.assertRaises(ValueError):
            step_mujoco(VALID_MJCF, steps=5, max_torque_nm=-1.0)

    def test_step_mujoco_raises_when_unavailable(self) -> None:
        real_import = builtins.__import__

        def block_mujoco(name: str, *args: object, **kwargs: object) -> object:
            if name == "mujoco":
                raise ImportError("no module named mujoco")
            return real_import(name, *args, **kwargs)

        with patch.dict(sys.modules, {"mujoco": None}):
            with patch("builtins.__import__", side_effect=block_mujoco):
                with self.assertRaises(ArcBackendUnavailableError) as ctx:
                    step_mujoco(VALID_MJCF, steps=10, ctrl=[0.5, 0.0])
        self.assertIn("mujoco", str(ctx.exception))

    def test_step_mujoco_with_fake_module(self) -> None:
        fake = types.ModuleType("mujoco")

        class FakeModel:
            nu = 2

            @classmethod
            def from_xml_string(cls, xml: str) -> FakeModel:
                assert "delta_rig" in xml
                return cls()

        class FakeContact:
            dist = -0.001

        class FakeData:
            def __init__(self, model: FakeModel) -> None:
                self.ctrl = [0.0] * model.nu
                self.qpos = [0.0]
                self.qvel = [0.0]
                self.qfrc_actuator = [0.0, 0.0]
                self.time = 0.0
                self.ncon = 1
                self.contact = [FakeContact()]
                self.site_xpos = [[0.0, 0.0, 0.0], [0.2, 0.0, 0.1]]

        class FakeMjtObj:
            mjOBJ_SITE = 6

        def mj_step(model: FakeModel, data: FakeData) -> None:
            data.time += 0.002
            data.qfrc_actuator = [c * 2.0 for c in data.ctrl]
            data.qpos[0] += 0.01 * data.ctrl[0]

        def mj_contact_force(
            model: FakeModel, data: FakeData, idx: int, wrench: object
        ) -> None:
            assert not isinstance(wrench, list), "mj_contactForce requires typed float64 buffer"
            wrench[0] = 3.0  # type: ignore[index]
            wrench[1] = 4.0  # type: ignore[index]
            wrench[2] = 0.0  # type: ignore[index]

        def mj_name2id(model: FakeModel, obj_type: int, name: str) -> int:
            return {"s_base": 0, "s_tip": 1}.get(name, -1)

        fake.MjModel = FakeModel
        fake.MjData = FakeData
        fake.mjtObj = FakeMjtObj
        fake.mj_step = mj_step
        fake.mj_contactForce = mj_contact_force
        fake.mj_name2id = mj_name2id

        with patch.dict(sys.modules, {"mujoco": fake}):
            report = step_mujoco(VALID_MJCF, steps=10, ctrl=[1.5, 0.0], max_torque_nm=5.0)
            self.assertTrue(report["passed"])
            self.assertTrue(report["stable"])
            self.assertEqual(report["steps"], 10)
            self.assertAlmostEqual(report["sim_time_s"], 0.02)
            self.assertAlmostEqual(report["max_abs_torque_nm"], 3.0)
            self.assertAlmostEqual(report["max_contact_force_n"], 5.0)
            self.assertAlmostEqual(report["max_penetration_m"], 0.001)
            self.assertEqual(report["site_positions"]["s_tip"], [0.2, 0.0, 0.1])

            failed = step_mujoco(VALID_MJCF, steps=5, ctrl=[3.0, 0.0], max_torque_nm=5.0)
            self.assertFalse(failed["passed"])
            self.assertEqual(len(failed["violations"]), 1)


if __name__ == "__main__":
    unittest.main()
