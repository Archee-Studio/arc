# arc-dev gen-sig std (2589 symbols) @generated
# query: rg -i 'WORD' skills/arc/std.sig
std.bim.structure.Level(name: Text = "L1", elevation: Length = 0 m, floor_to_floor: Length = 3.6 m)
std.bim.structure.StructuralBay(span_x: Length = 6 m, span_y: Length = 6 m, dead_load: Pressure = 4.5 kPa, live_load: Pressure = 2.5 kPa, load_factor_dead: Ratio = 1.2, load_factor_live: Ratio = 1.6)
std.bim.structure.BeamMember(span: Length = 6 m, width: Length = 300 mm, depth: Length = 500 mm, youngs_modulus: Pressure = 30 GPa, max_deflection_ratio: Ratio = 360)
std.bim.structure.factored_area_load(dead: Pressure, live: Pressure, fd: Ratio, fl: Ratio) -> Pressure
std.bim.structure.simple_beam_max_moment(udl_force: Force, span: Length) -> Torque
std.bim.structure.deflection_limit(span: Length, divisor: Ratio) -> Length
std.bim.structure.column_stress(axial_force: Force, section_area: Area) -> Pressure
std.bim.structure.thermal_u_value(conductivity: ThermalConductivity, thickness: Length) -> HeatTransferCoeff
std.bim.structure.deflection_ok(actual: Length, span: Length, divisor: Ratio)
std.cam.process.ToolKind {EndMill, FaceMill, Drill, BallNose, Tap}
std.cam.process.CuttingTool(kind: ToolKind = .EndMill, diameter: Length = 10 mm, flutes: Count = 4, stickout: Length = 30 mm, youngs_modulus: Pressure = 600 GPa)
std.cam.process.MillingPass(tool: CuttingTool = CuttingTool(), surface_speed: Velocity = 180 m/min, chip_load: Length = 0.05 mm, axial_depth: Length = 2 mm, radial_width: Length = 5 mm, specific_cutting_energy: Pressure = 800 MPa)
std.cam.process.spindle_omega(surface_speed: Velocity, diameter: Length) -> AngularVelocity
std.cam.process.feed_velocity(flutes: Count, chip_load: Length, omega: AngularVelocity) -> Velocity
std.cam.process.cutting_power(axial_depth: Length, radial_width: Length, feed: Velocity, specific_energy: Pressure) -> Power
std.cam.process.tool_slenderness(stickout: Length, diameter: Length) -> Ratio
std.cam.process.tool_tip_deflection(cutting_force: Force, stickout: Length, diameter: Length, youngs_modulus: Pressure) -> Length
std.cam.process.chatter_slenderness_ok(stickout: Length, diameter: Length, max_ratio: Ratio)
std.control.feedback.nyquist_freq(sample_freq: Frequency) -> Frequency
std.control.feedback.settling_time_2pct(wn: AngularVelocity, zeta: Ratio) -> Time
std.control.feedback.damped_natural_freq(wn: AngularVelocity, zeta: Ratio) -> AngularVelocity
std.control.feedback.overshoot_ratio(zeta: Ratio) -> Ratio
std.control.feedback.spring_mass_natural_freq(force_per_disp: Force, disp: Length, mass: Mass) -> AngularVelocity
std.control.feedback.pid_clamped(error: Ratio, integral_err: Ratio, deriv_err: Ratio, kp: Ratio, ki: Ratio, kd: Ratio, u_min: Ratio, u_max: Ratio) -> Ratio
std.control.feedback.PidController(kp: Ratio = 10, ki: Ratio = 1, kd: Ratio = 0.5, sample_period: Time = 1 ms, u_min: Ratio = -100, u_max: Ratio = 100)
std.control.feedback.SecondOrderPlant(natural_freq: AngularVelocity = 20 rad/s, damping_ratio: Ratio = 0.7, dc_gain: Ratio = 1.0)
std.control.feedback.ControlLoop(bandwidth: Frequency = 20 Hz, sample_freq: Frequency = 1000 Hz, phase_margin: Angle = 45 deg, gain_margin_ratio: Ratio = 2.0)
std.control.feedback.nyquist_ok(signal_freq: Frequency, sample_freq: Frequency)
std.control.feedback.loop_stable(phase_margin: Angle, gain_margin_ratio: Ratio)
std.core.budget.margin_fraction(allocated: Ratio, limit: Ratio) -> Ratio
std.core.budget.within_budget(allocated: Ratio, limit: Ratio) -> Bool
std.core.budget.growth_allocated(base: Ratio, growth_pct: Ratio) -> Ratio
std.core.budget.MassBudget(dry_mass: Mass = 10 kg, growth_factor: Ratio = 0.15, max_mass: Mass = 12 kg)
std.core.budget.PowerBudget(nominal_power: Power = 120 W, peak_factor: Ratio = 1.5, supply_limit: Power = 250 W)
std.core.budget.budget_margin_ok(allocated: Ratio, limit: Ratio, min_margin: Ratio)
std.core.dimension.DimensionRealm {Dim0, Dim1, Dim2, Dim3, Dim4}
std.core.dimension.BridgeDirection {Lift, Project, CrossDomain}
std.core.dimension.BridgeFidelity {Exact, Enriched, LossyProjection}
std.core.dimension.dim_rank(d: DimensionRealm) -> Count
std.core.dimension.requires_3d(d: DimensionRealm) -> Bool
std.core.dimension.requires_4d(d: DimensionRealm) -> Bool
std.core.dimension.is_pure_2d_or_below(max_dim: DimensionRealm) -> Bool
std.core.dimension.bridge_is_lossless(f: BridgeFidelity) -> Bool
std.core.dimension.expected_bridge_fidelity(from_dim: DimensionRealm, to_dim: DimensionRealm) -> BridgeFidelity
std.core.dimension.expected_bridge_direction(from_dim: DimensionRealm, to_dim: DimensionRealm) -> BridgeDirection
std.core.dimension.witness_passed(residual: Ratio, tolerance: Ratio) -> Bool
std.core.dimension.WorkloadContract(primary: DimensionRealm = .Dim2, max_dim: DimensionRealm = .Dim2, allow_3d_lift: Bool = false, allow_4d_sim: Bool = false)
std.core.dimension.DimBridgeContract(from_dim: DimensionRealm = .Dim2, to_dim: DimensionRealm = .Dim3, direction: BridgeDirection = .Lift, fidelity: BridgeFidelity = .Enriched, residual: Ratio = 0, tolerance: Ratio = 1e-6)
std.core.dimension.bridge_witness_ok(residual: Ratio, tolerance: Ratio)
std.core.norm.ToleranceMode {WorstCase, Rss3Sigma}
std.core.norm.FitCategory {Clearance, Transition, Interference}
std.core.norm.MaterialMod {Rfs, Mmc, Lmc}
std.core.norm.DatumAxis {Primary, Secondary, Tertiary}
std.core.norm.GdtCharacteristic {Flatness, Straightness, Circularity, Cylindricity, ProfileSurface, Perpendicularity, Parallelism, Angularity, Position, Concentricity, CircularRunout, TotalRunout}
std.core.norm.Standard
std.core.norm.Norm
std.core.norm.StandardBridge
std.core.norm.worst_case_span(upper: Length, lower: Length) -> Length
std.core.norm.rss_stackup_2(t1: Length, t2: Length) -> Length
std.core.norm.mmc_bonus(actual_size: Length, mmc_size: Length) -> Length
std.core.norm.mmc_bonus_shaft(actual_size: Length, mmc_size: Length) -> Length
std.core.norm.effective_tol(base_tol: Length, bonus: Length) -> Length
std.core.norm.classify_fit(min_clearance: Length, max_clearance: Length) -> FitCategory
std.core.norm.effective_tol_at_least_base(base: Length in 0 mm..2 mm, bonus: Length in 0 mm..1 mm)
std.core.norm.mmc_bonus_non_negative(actual_size: Length in 1 mm..120 mm, mmc_size: Length in 1 mm..120 mm)
std.core.norm.worst_case_span_non_negative(lower: Length in 1 mm..100 mm, delta: Length in 0 mm..5 mm)
std.core.ports.PortDirection {Inlet, Outlet, Bidirectional}
std.core.ports.FluidPhase {Liquid, Gas, TwoPhase, Supercritical}
std.core.ports.PositiveLength = Length where self > 0 m
std.core.ports.PositiveArea = Area where self > 0 m2
std.core.ports.PositivePressure = Pressure where self > 0 Pa
std.core.ports.PositiveMassFlow = MassFlow where self >= 0 kg/s
std.core.ports.PositiveVoltage = Voltage where self >= 0 V
std.core.ports.PositiveCurrent = Current where self >= 0 A
std.core.ports.PositiveResistance = Resistance where self > 0 Ohm
std.core.ports.PositiveTemp = Temp where self > 0 K
std.core.ports.UnitRatio = Ratio where self >= 0 && self <= 1
std.core.ports.Rotational
std.core.ports.Frame6Dof
std.core.ports.AxialLoad
std.core.ports.Duct
std.core.ports.ThermalFace
std.core.ports.Rail
std.core.ports.SignalBus
std.core.ports.compatible_pressure_rating(p_src: Pressure, p_dst: Pressure)
std.core.ports.compatible_voltage_rail(v_src: Voltage, v_dst: Voltage, tol: Ratio)
std.core.reliability.system_availability(mtbf: Time, mttr: Time) -> Ratio
std.core.reliability.exponential_reliability(mission_time: Time, mtbf: Time) -> Ratio
std.core.reliability.weibull_reliability(t: Time, scale_eta: Time, shape_beta: Ratio) -> Ratio
std.core.reliability.series_reliability_2(r1: Ratio, r2: Ratio) -> Ratio
std.core.reliability.parallel_reliability_2(r1: Ratio, r2: Ratio) -> Ratio
std.core.reliability.miner_damage_2(n1: Count, life1: Count, n2: Count, life2: Count) -> Ratio
std.core.reliability.ReliabilityTarget(mtbf: Time = 10000 h, mttr: Time = 2 h, mission_time: Time = 1000 h, min_reliability: Ratio = 0.9)
std.core.reliability.miner_damage_ok(damage: Ratio, limit: Ratio)
std.core.solver.SolverForm {Algebraic, Elliptic, Eigen, DynamicsContact, ConservationFlow, ProofOpt}
std.core.solver.VerificationPolicy(form: SolverForm = .Elliptic, residual_tol: Ratio = 1e-6, conservation_tol: Ratio = 1e-6, min_safety_factor: Ratio = 1.5, max_iterations: Count = 2000, allow_surrogate_warmstart: Bool = true)
std.core.solver.residual_passed(residual: Ratio, conservation_err: Ratio, tol: Ratio) -> Bool
std.core.solver.safety_margin_ok(actual_sf: Ratio, required_sf: Ratio) -> Bool
std.core.solver.hybrid_accept_direct(residual: Ratio, conservation_err: Ratio, tol: Ratio) -> Bool
std.core.solver.verification_bounds_ok(residual: Ratio, conservation_err: Ratio, tol: Ratio)
std.ecad.circuit.PowerRail(name: Text = "VCC", voltage: Voltage = 24 V, max_current: Current = 5 A, ripple_ratio: Ratio = 0.02)
std.ecad.circuit.Resistor(resistance: Resistance = 1 kOhm, rated_power: Power = 0.25 W, tolerance: Ratio = 0.01)
std.ecad.circuit.Capacitor(capacitance: Capacitance = 100 nF, rated_voltage: Voltage = 50 V, esr: Resistance = 0.05 Ohm)
std.ecad.circuit.Inductor(inductance: Inductance = 10 uH, dcr: Resistance = 0.05 Ohm, sat_current: Current = 5 A)
std.ecad.circuit.ohm_current(v: Voltage, r: Resistance) -> Current
std.ecad.circuit.joule_heat(i: Current, r: Resistance) -> Power
std.ecad.circuit.voltage_divider(v_in: Voltage, r_top: Resistance, r_bot: Resistance) -> Voltage
std.ecad.circuit.rc_time_constant(r: Resistance, c: Capacitance) -> Time
std.ecad.circuit.rc_cutoff_freq(r: Resistance, c: Capacitance) -> Frequency
std.ecad.circuit.lc_resonant_freq(l: Inductance, c: Capacitance) -> Frequency
std.ecad.circuit.resistor_margin_ok(actual_power: Power, rated_power: Power, derating: Ratio) -> Bool
std.ecad.pcb.PcbStackup(layers: Count = 4, board_thick: Length = 1.6 mm, copper_thick: Length = 0.035 mm, dielectric_thick: Length = 0.2 mm, er: Ratio = 4.4)
std.ecad.pcb.CopperTrace(width: Length = 0.25 mm, length: Length = 40 mm, copper_thick: Length = 0.035 mm, current: Current = 1 A, clearance: Length = 0.2 mm, min_clearance: Length = 0.15 mm)
std.ecad.pcb.PcbVia(drill: Length = 0.3 mm, pad: Length = 0.6 mm, min_annular_ring: Length = 0.1 mm, board_thick: Length = 1.6 mm)
std.ecad.pcb.microstrip_impedance_approx(trace_w: Length, dielectric_h: Length, copper_t: Length, er: Ratio) -> Resistance
std.env.ambient.Gravity
std.env.ambient.Ambient
std.env.ambient.EarthSeaLevel: Ambient
std.env.ambient.EarthGravity: Gravity
std.env.code.NormStandard
std.env.code.DrawingCode
std.env.code.SafetyCode
std.env.code.DefaultDrawingCode: DrawingCode
std.env.code.DefaultSafetyCode: SafetyCode
std.env.fluid.FluidEnv
std.env.fluid.Water20C: FluidEnv
std.env.fluid.MineralOilIsoVg46: FluidEnv
std.env.shop.Shop
std.env.shop.Cnc5Axis: Shop
std.kits.gearbox.assembly.WormHelicalReducer(duty: Duty, choices: Choices)
std.kits.gearbox.calc.drive.Drive(duty: Duty, gears: GearChoices, losses: LossChoices)
std.kits.gearbox.calc.drive.WormPair(gears: GearChoices)
std.kits.gearbox.calc.drive.ToothPair(ratio: Ratio, gears: GearChoices)
std.kits.gearbox.calc.duty.Duty(power: Power, speed: AngularVelocity, years: Ratio, days: Count, shifts: Count, shift_hours: Ratio, shock: Ratio)
std.kits.gearbox.calc.fits.ShaftFit {H6, H7, J6, K6, M6, N6}
std.kits.gearbox.calc.fits.apply_shaft_fit(d: Length, fit: ShaftFit) -> Length
std.kits.gearbox.calc.keys.KeySeat(place: Text, shaft_d: Length, hub: Length, setback: Length, torque: Torque, limit: Stress, given_width: Length = 0 mm, given_length: Length = 0 mm, given_at: Length = -1 mm)
std.kits.gearbox.calc.line.setback() -> Length
std.kits.gearbox.calc.line.steel_hub_crush_limit() -> Stress
std.kits.gearbox.calc.line.iron_hub_crush_limit() -> Stress
std.kits.gearbox.calc.line.shaft_twist_limit() -> Stress
std.kits.gearbox.calc.line.WormLine(pair: WormPair, drive: Drive, choices: Choices)
std.kits.gearbox.calc.line.MiddleLine(tooth_pair: ToothPair, worm_pair: WormPair, drive: Drive, choices: Choices)
std.kits.gearbox.calc.line.OutputLine(pair: ToothPair, middle: MiddleLine, drive: Drive, choices: Choices)
std.kits.gearbox.calc.loads.hypot_force(a: Force, b: Force) -> Force
std.kits.gearbox.calc.loads.tooth_angle() -> Angle
std.kits.gearbox.calc.loads.AngularFactor(lean: Angle, fill: Ratio)
std.kits.gearbox.calc.loads.BearingLife(place: Text, load: Force, dynamic: Force, speed: AngularVelocity, power: Ratio, duty: Duty)
std.kits.gearbox.calc.loads.AngularPair(first: Force, second: Force, push: Force, lean: Angle, dynamic: Force, static: Force)
std.kits.gearbox.calc.loads.WormLoads(pair: WormPair, drive: Drive, line: WormLine, duty: Duty, choices: Choices)
std.kits.gearbox.calc.loads.MiddleSide(turn: Ratio, tooth_pair: ToothPair, worm_pair: WormPair, drive: Drive, line: MiddleLine, choices: Choices)
std.kits.gearbox.calc.loads.MiddleLoads(tooth_pair: ToothPair, worm_pair: WormPair, drive: Drive, line: MiddleLine, duty: Duty, choices: Choices)
std.kits.gearbox.calc.loads.OutputLoads(pair: ToothPair, drive: Drive, line: OutputLine, duty: Duty, choices: Choices)
std.kits.gearbox.choices.GearChoices(motor_speed: AngularVelocity, belt_ratio: Ratio, worm_ratio: Ratio, worm_starts: Count, worm_module: Length, worm_q: Ratio, centre: Length, module: Length, pinion_teeth: Count = 0, gear_teeth: Count = 0, helix: Angle = 0 deg, width: Length, gear_hand: Text)
std.kits.gearbox.choices.LossChoices(belt: Ratio, worm: Ratio, helical: Ratio, bearings: Ratio, coupling: Ratio)
std.kits.gearbox.choices.WormShaftChoices(end_d: Length, end_length: Length, sleeve_length: Length, seat_d: Length, step_d: Length, shoulder_d: Length, inset: Length, ring_length: Length, left_step: Length, left_shoulder: Length, right_shoulder: Length, right_step: Length, far_play: Length, tail: Length, fixed_bearing: TaperedRollerCode, fixed_code: Text, fixed_rating: Force, fixed_lean: Angle, far_bearing: DeepGrooveCode, far_code: Text, far_rating: Force, belt_pull: Force, key_length: Length = 0 mm, key_at: Length = -1 mm)
std.kits.gearbox.choices.MiddleShaftChoices(seat_d: Length, gear_seat_d: Length, collar_d: Length, collar_length: Length, left_gap: Length, right_gap: Length, bearing: AngularContactCode, bearing_code: Text, bearing_rating: Force, bearing_static: Force, bearing_lean: Angle, key_width: Length = 0 mm, pinion_key: Length = 0 mm, pinion_key_at: Length = -1 mm, wheel_key: Length = 0 mm, wheel_key_at: Length = -1 mm)
std.kits.gearbox.choices.OutputShaftChoices(end_d: Length, end_length: Length, sleeve_length: Length, seat_d: Length, gear_seat_d: Length, hub_length: Length, left_gap: Length, right_gap: Length, tail: Length, bearing: AngularContactCode, bearing_code: Text, bearing_rating: Force, bearing_static: Force, bearing_lean: Angle, coupling_pull: Force, end_key: Length = 0 mm, end_key_at: Length = -1 mm, gear_key: Length = 0 mm, gear_key_at: Length = -1 mm)
std.kits.gearbox.choices.FitChoices(bearing: ShaftFit, hub: ShaftFit, end: ShaftFit)
std.kits.gearbox.choices.MaterialChoices(worm_shaft: Text = "", shafts: Text = "", gears: Text = "", keys: Text = "", wheel_rim: Text = "", wheel_hub: Text = "")
std.kits.gearbox.choices.LayoutChoices(worm_on_top: Bool = true, input_left: Bool = true, output_front: Bool = true, pinion_first: Bool = true)
std.kits.gearbox.choices.ReportedData(power_motor: Text = "", power_i: Text = "", power_ii: Text = "", power_iii: Text = "", power_out: Text = "", torque_motor: Text = "", torque_i: Text = "", torque_ii: Text = "", torque_iii: Text = "", torque_out: Text = "")
std.kits.gearbox.choices.SheetChoices(sheet: Text = "A0", scale: Ratio = 0.5, views: List<Text> = ["front", "left", "section"], open: List<Open> = [], reported: ReportedData = ReportedData())
std.kits.gearbox.choices.Choices(gears: GearChoices, losses: LossChoices, worm_shaft: WormShaftChoices, middle_shaft: MiddleShaftChoices, output_shaft: OutputShaftChoices, fits: FitChoices, materials: MaterialChoices, layout: LayoutChoices = LayoutChoices(), housing: HousingChoices = HousingChoices(), hardware: HardwareChoices = HardwareChoices(), sheet: SheetChoices = SheetChoices())
std.kits.gearbox.common.PositiveLen = Length where self > 0 mm
std.kits.gearbox.common.OilFlinger(item_name: Text, bore: PositiveLen, outer_d: PositiveLen, flange_d: PositiveLen, total_len: PositiveLen, flange_at: Length, flange_len: PositiveLen)
std.kits.gearbox.common.PlainSleeve(item_name: Text, bore: PositiveLen, d: PositiveLen, length: PositiveLen, mat: Text = "GX15")
std.kits.gearbox.common.BomShim(item_name: Text, bore: PositiveLen, d: PositiveLen, thick: PositiveLen, pcd: PositiveLen, bolts: Count, bolt_d: PositiveLen, turn: Angle = 0 deg)
std.kits.gearbox.common.BomSeal(item_name: Text, bore: PositiveLen, outside: PositiveLen, width: PositiveLen)
std.kits.gearbox.common.BomBolt(item_name: Text, size: BoltSize, length: PositiveLen, mat: Text = "Steel CT3")
std.kits.gearbox.common.BomKey(item_name: Text, item_code: Text, width: PositiveLen, height: PositiveLen, length: PositiveLen, mat: Text = "Steel C45")
std.kits.gearbox.common.BomKeyway(width: PositiveLen, depth: PositiveLen, length: PositiveLen)
std.kits.gearbox.common.BomHubKeyway(bore: PositiveLen, width: PositiveLen, hub_depth: PositiveLen, length: PositiveLen)
std.kits.gearbox.common.BomTaperBearing(item_name: Text, size: TaperedRollerCode, bom_code: Text)
std.kits.gearbox.common.BomAngularBearing(item_name: Text, size: AngularContactCode, bom_code: Text)
std.kits.gearbox.common.BomBallBearing(item_name: Text, size: DeepGrooveCode, bom_code: Text)
std.kits.gearbox.golden.ConveyorSpec()
std.kits.gearbox.golden.Golden()
std.kits.gearbox.golden_gear.GoldenGear()
std.kits.gearbox.housing.base.HousingBase(layout: HousingLayout, hw: HousingHardware)
std.kits.gearbox.housing.fittings.InspectionGasket(opening_w: Length = 100 mm, opening_h: Length = 120 mm, margin_x: Length = 18 mm, margin_y: Length = 15 mm, thick: Length = 1.5 mm, corner_r: Length = 6 mm, bolt_hole_d: Length = 9 mm, bolt_edge_x: Length = 8 mm, bolt_edge_y: Length = 11.5 mm)
std.kits.gearbox.housing.fittings.InspectionCover(opening_w: Length = 100 mm, opening_h: Length = 120 mm, margin_x: Length = 18 mm, margin_y: Length = 15 mm, thick: Length = 5.7 mm, corner_r: Length = 6 mm, bolt_hole_d: Length = 9 mm, bolt_edge_x: Length = 8 mm, bolt_edge_y: Length = 11.5 mm)
std.kits.gearbox.housing.fittings.BreatherGasket(thread_d: Length = 27 mm per "ARC REDUCER-1:2026#breather-plug", od: Length = 38.3 mm per "ARC REDUCER-1:2026#breather-plug", thick: Length = 1.0 mm per "ARC REDUCER-1:2026#breather-plug")
std.kits.gearbox.housing.fittings.BreatherBody(thread_d: Length = 27 mm per "ARC REDUCER-1:2026#breather-plug", pitch: Length = 2 mm per "ARC REDUCER-1:2026#breather-plug", stem_len: Length = 14.5 mm per "ARC REDUCER-1:2026#breather-plug", collar_d: Length = 36.3 mm per "ARC REDUCER-1:2026#breather-plug", collar_len: Length = 5.6 mm per "ARC REDUCER-1:2026#breather-plug", neck_d: Length = 25.0 mm per "ARC REDUCER-1:2026#breather-plug", neck_len: Length = 13.0 mm per "ARC REDUCER-1:2026#breather-plug", bore_d: Length = 15.3 mm per "ARC REDUCER-1:2026#breather-plug")
std.kits.gearbox.housing.fittings.BreatherCap(collar_d: Length = 36.3 mm per "ARC REDUCER-1:2026#breather-plug", head_len: Length = 6.0 mm per "ARC REDUCER-1:2026#breather-plug", skirt_d: Length = 32.3 mm per "ARC REDUCER-1:2026#breather-plug", skirt_bore: Length = 25.1 mm per "ARC REDUCER-1:2026#breather-plug", skirt_len: Length = 15.5 mm per "ARC REDUCER-1:2026#breather-plug", vent_d: Length = 3.0 mm per "ARC REDUCER-1:2026#breather-plug")
std.kits.gearbox.housing.fittings.BreatherPlug(thread_d: Length = 27 mm per "ARC REDUCER-1:2026#breather-plug", pitch: Length = 2 mm per "ARC REDUCER-1:2026#breather-plug", lift: Length = 18.0 mm per "ARC REDUCER-1:2026#breather-plug", stem_len: Length = 14.5 mm per "ARC REDUCER-1:2026#breather-plug", collar_d: Length = 36.3 mm per "ARC REDUCER-1:2026#breather-plug", collar_len: Length = 5.6 mm per "ARC REDUCER-1:2026#breather-plug", neck_d: Length = 25.0 mm per "ARC REDUCER-1:2026#breather-plug", neck_len: Length = 13.0 mm per "ARC REDUCER-1:2026#breather-plug", bore_d: Length = 15.3 mm per "ARC REDUCER-1:2026#breather-plug", head_len: Length = 6.0 mm per "ARC REDUCER-1:2026#breather-plug", skirt_d: Length = 32.3 mm per "ARC REDUCER-1:2026#breather-plug", skirt_bore: Length = 25.1 mm per "ARC REDUCER-1:2026#breather-plug", skirt_len: Length = 15.5 mm per "ARC REDUCER-1:2026#breather-plug", vent_d: Length = 3.0 mm per "ARC REDUCER-1:2026#breather-plug")
std.kits.gearbox.housing.fittings.OilScraper(length: Length = 12.6 mm, width: Length = 6.5 mm, height: Length = 10 mm)
std.kits.gearbox.housing.fittings.DrainPlug(thread_d: Length = 20 mm per "ARC REDUCER-1:2026#drain-plug", pitch: Length = 1.5 mm per "ARC REDUCER-1:2026#drain-plug", thread_len: Length = 14.1 mm per "ARC REDUCER-1:2026#drain-plug", flange_d: Length = 30 mm per "ARC REDUCER-1:2026#drain-plug", flange_len: Length = 4.4 mm per "ARC REDUCER-1:2026#drain-plug", hex_af: Length = 21 mm per "ARC REDUCER-1:2026#drain-plug", head_len: Length = 9 mm per "ARC REDUCER-1:2026#drain-plug")
std.kits.gearbox.housing.fittings.DrainGasket(thread_d: Length = 20 mm per "ARC REDUCER-1:2026#drain-plug", od: Length = 30 mm per "ARC REDUCER-1:2026#drain-plug", thick: Length = 2.6 mm per "ARC REDUCER-1:2026#drain-plug")
std.kits.gearbox.housing.fittings.dipstick_stem_len(tip_len: Length, gauge_len: Length, top_len: Length) -> Length
std.kits.gearbox.housing.fittings.Dipstick(thread_d: Length = 12 mm per "ARC REDUCER-1:2026#oil-dipstick", pitch: Length = 1.5 mm per "ARC REDUCER-1:2026#oil-dipstick", stem_d: Length = 6 mm per "ARC REDUCER-1:2026#oil-dipstick", tip_len: Length = 15.6 mm per "ARC REDUCER-1:2026#oil-dipstick", gauge_len: Length = 22.5 mm per "ARC REDUCER-1:2026#oil-dipstick", top_len: Length = 74.8 mm per "ARC REDUCER-1:2026#oil-dipstick", neck_len: Length = 11.0 mm per "ARC REDUCER-1:2026#oil-dipstick", washer_d: Length = 18 mm per "ARC REDUCER-1:2026#oil-dipstick", washer_t: Length = 1.2 mm per "ARC REDUCER-1:2026#oil-dipstick", knob_d: Length = 18 mm per "ARC REDUCER-1:2026#oil-dipstick", knob_len: Length = 6 mm per "ARC REDUCER-1:2026#oil-dipstick")
std.kits.gearbox.housing.hardware.bolt_of_d(d: Length) -> BoltSize
std.kits.gearbox.housing.hardware.foundation_bolt_size(centre: Length) -> BoltSize
std.kits.gearbox.housing.hardware.lug_bolt_size(d1_d: Length) -> BoltSize
std.kits.gearbox.housing.hardware.flange_bolt_size(d2_d: Length) -> BoltSize
std.kits.gearbox.housing.hardware.cover_bolt_size(bearing_od: Length) -> BoltSize
std.kits.gearbox.housing.hardware.cover_bolt_count(bearing_od: Length) -> Count
std.kits.gearbox.housing.hardware.cover_bolt_pcd(bearing_od: Length) -> Length
std.kits.gearbox.housing.hardware.cover_flange_od(bearing_od: Length) -> Length
std.kits.gearbox.housing.hardware.clearance_hole_d(size: BoltSize) -> Length
std.kits.gearbox.housing.hardware.spotface_d(size: BoltSize) -> Length
std.kits.gearbox.housing.hardware.tap_depth(size: BoltSize) -> Length
std.kits.gearbox.housing.hardware.drill_depth(size: BoltSize) -> Length
std.kits.gearbox.housing.hardware.taper_pin_d(flange_bolt_d: Length) -> Length
std.kits.gearbox.housing.hardware.seal_outer_d(shaft_d: Length) -> Length
std.kits.gearbox.housing.hardware.seal_width(shaft_d: Length) -> Length
std.kits.gearbox.housing.hardware.standard_bolt_len(min_len: Length) -> Length
std.kits.gearbox.housing.hardware.bolt_stack_len(size: BoltSize, grip: Length) -> Length
std.kits.gearbox.housing.hardware.or_len(pick: Length, fallback: Length) -> Length
std.kits.gearbox.housing.hardware.jam_nut(size: BoltSize, given_height: Length = 0 mm, mat: Text = "Steel CT3")
std.kits.gearbox.housing.hardware.FastenerSpec(size: BoltSize, length: Length, given_hole_d: Length = 0 mm, given_spotface_d: Length = 0 mm, given_tap: Length = 0 mm, given_drill: Length = 0 mm)
std.kits.gearbox.housing.hardware.CoverHardware(bearing_od: Length, flange_thick: Length = 13 mm, given_d: Length = 0 mm, given_count: Count = 0, given_pcd: Length = 0 mm, given_flange_od: Length = 0 mm, given_shim_od: Length = 0 mm, given_len: Length = 0 mm, given_tap: Length = 0 mm, given_shim: Length = 0 mm)
std.kits.gearbox.housing.hardware.SealSpec(shaft_d: Length, given_od: Length = 0 mm, given_width: Length = 0 mm)
std.kits.gearbox.housing.hardware.PinSpec(flange_bolt_d: Length, grip: Length = 35 mm, given_d: Length = 0 mm, given_len: Length = 0 mm, given_hole_d: Length = 0 mm)
std.kits.gearbox.housing.hardware.HardwareChoices(foundation_d: Length = 0 mm, foot_hole_d: Length = 0 mm, foot_hole_depth: Length = 0 mm, spotface_d: Length = 0 mm, spotface_depth: Length = 0 mm, lug_d: Length = 0 mm, lug_len: Length = 0 mm, lug_hole_depth: Length = 0 mm, flange_d: Length = 0 mm, flange_len: Length = 0 mm, flange_depth_base: Length = 0 mm, flange_depth_lid: Length = 0 mm, pin_d: Length = 0 mm, pin_len: Length = 0 mm, pin_hole_d: Length = 0 mm, pin_depth_base: Length = 0 mm, pin_depth_lid: Length = 0 mm, jack_d: Length = 0 mm, jack_len: Length = 0 mm, jack_nut_h: Length = 0 mm, win_d: Length = 0 mm, win_len: Length = 0 mm, win_tap: Length = 0 mm, win_drill: Length = 0 mm, worm_d: Length = 0 mm, worm_n: Count = 0, worm_pcd: Length = 0 mm, worm_od: Length = 0 mm, worm_len: Length = 0 mm, worm_tap: Length = 0 mm, worm_shim: Length = 0 mm, worm_cart_shim: Length = 0 mm, mid_d: Length = 0 mm, mid_n: Count = 0, mid_pcd: Length = 0 mm, mid_od: Length = 0 mm, mid_len: Length = 0 mm, mid_tap: Length = 0 mm, mid_shim: Length = 0 mm, out_d: Length = 0 mm, out_n: Count = 0, out_pcd: Length = 0 mm, out_od: Length = 0 mm, out_shim_od: Length = 0 mm, out_len: Length = 0 mm, out_tap: Length = 0 mm, out_shim: Length = 0 mm, worm_seal_od: Length = 0 mm, worm_seal_w: Length = 0 mm, out_seal_od: Length = 0 mm, out_seal_w: Length = 0 mm)
std.kits.gearbox.housing.hardware.HousingHardware(centre: Length, worm_bearing_od: Length, mid_bearing_od: Length, out_bearing_od: Length, worm_seal_d: Length, out_seal_d: Length, choices: HardwareChoices, foot_grip: Length = 28 mm, lug_grip: Length = 140 mm, flange_grip: Length = 35 mm)
std.kits.gearbox.housing.layout.HousingChoices(wall: Length = 0 mm, inner_half: Length = 0 mm, base_x_left: Length = 0 mm, base_x_right: Length = 0 mm, lid_x_left: Length = 0 mm, z_bot: Length = 0 mm, z_foot_top: Length = 0 mm, z_recess: Length = 0 mm, z_top: Length = 0 mm, foot_x_left: Length = 0 mm, foot_width: Length = 0 mm, flange_width: Length = 0 mm, flange_x_left: Length = 0 mm, flange_x_right: Length = 0 mm, base_rim_h: Length = 0 mm, lid_rim_h: Length = 0 mm, boss2_od: Length = 0 mm, boss3_od: Length = 0 mm, boss_proj: Length = 0 mm, lug_z_bot: Length = 0 mm, lug_z_top: Length = 0 mm, lug_proj: Length = 0 mm, lug2_l_x: Length = 0 mm, lug2_r_x: Length = 0 mm, lug3_l_x: Length = 0 mm, lug3_r_x: Length = 0 mm, lug_bolt_x0: Length = 0 mm, lug_bolt_x1: Length = 0 mm, lug_bolt_x2: Length = 0 mm, lug_bolt_x3: Length = 0 mm, lug_bolt_back_off: Length = 0 mm, end_x_l: Length = 0 mm, end_x_r: Length = 0 mm, end_y_off: Length = 0 mm, pin_l_x: Length = 0 mm, pin_l_y_off: Length = 0 mm, pin_r_x: Length = 0 mm, pin_r_y_off: Length = 0 mm, jack_x: Length = 0 mm, foot_bolt_x0: Length = 0 mm, foot_bolt_x1: Length = 0 mm, foot_bolt_x2: Length = 0 mm, foot_bolt_y_off: Length = 0 mm, worm_y_g: Length = 0 mm, worm_bore_d: Length = 0 mm, post_bore_x_g: Length = 0 mm, post_end_bore_d: Length = 0 mm, post_end_bore_x_g: Length = 0 mm, worm_bolt_half: Length = 0 mm, boss2_bolt_xy: Length = 0 mm, boss3_bolt_x_off: Length = 0 mm, boss3_bolt_y_low: Length = 0 mm, boss3_bolt_y_high: Length = 0 mm, oil_low: Length = 0 mm, oil_high: Length = 0 mm, mid_join_off: Length = 0 mm, out_join_off: Length = 0 mm, worm_join_x: Length = 0 mm)
std.kits.gearbox.housing.layout.HousingLayout(worm_pair: WormPair, tooth_pair: ToothPair, worm_line: WormLine, middle_line: MiddleLine, output_line: OutputLine, choices: Choices, housing: HousingChoices = HousingChoices())
std.kits.gearbox.housing.lid.HousingLid(layout: HousingLayout, hw: HousingHardware)
std.kits.gearbox.second_duty.CompactReducer()
std.kits.gearbox.shafts.mid.MidShaftSolid(line: MiddleLine, choices: Choices)
std.kits.gearbox.shafts.mid.HelicalPinion(pair: ToothPair, key: KeySeat, choices: Choices)
std.kits.gearbox.shafts.mid.WormWheelRim(pair: WormPair, choices: Choices)
std.kits.gearbox.shafts.mid.WormWheelHub(pair: WormPair, key: KeySeat, choices: Choices)
std.kits.gearbox.shafts.mid.WormWheel(pair: WormPair, key: KeySeat, choices: Choices)
std.kits.gearbox.shafts.mid.MidClosedCover(item_name: Text, bearing_od: Length, flange_d: Length, across: Length, bolt_hole_d: Length, bolts: Count, turn: Angle, flange_len: Length = 13.0 mm, spigot_x: Length = 15.0 mm, spigot_len: Length = 3.5 mm)
std.kits.gearbox.shafts.mid.MidAssembly(tooth_pair: ToothPair, worm_pair: WormPair, line: MiddleLine, choices: Choices, hw: HousingHardware)
std.kits.gearbox.shafts.out.OutShaftSolid(line: OutputLine, choices: Choices)
std.kits.gearbox.shafts.out.DrivenHelicalGear(pair: ToothPair, key: KeySeat, choices: Choices)
std.kits.gearbox.shafts.out.OutOpenCover(bearing_od: Length, seal_bore: Length, seal_od: Length, seal_w: Length, flange_d: Length, across: Length, bolt_hole_d: Length, bolts: Count, turn: Angle, seal_x: Length = 4.8 mm, spigot_len: Length = 2.8 mm)
std.kits.gearbox.shafts.out.OutClosedCover(bearing_od: Length, flange_d: Length, across: Length, bolt_hole_d: Length, bolts: Count, turn: Angle, face_off: Length = 2.0 mm, flange_end: Length = 21.0 mm, spigot_x: Length = 27.0 mm, spigot_len: Length = 8.3 mm)
std.kits.gearbox.shafts.out.OutAssembly(pair: ToothPair, line: OutputLine, choices: Choices, hw: HousingHardware)
std.kits.gearbox.shafts.worm.WormShaftSolid(pair: WormPair, line: WormLine, choices: Choices)
std.kits.gearbox.shafts.worm.WormCartridge(bearing_od: Length, barrel_d: Length, flange_d: Length, across: Length, bolt_hole_d: Length, bolts: Count, turn: Angle, body_len: Length = 6.7 mm, barrel_len: Length = 61.4 mm, lip_len: Length = 13.94 mm, lip_bore_gap: Length = 7 mm)
std.kits.gearbox.shafts.worm.WormOpenCover(bearing_od: Length, seal_bore: Length, seal_od: Length, seal_w: Length, flange_d: Length, across: Length, bolt_hole_d: Length, bolts: Count, turn: Angle, flange_len: Length = 7.1 mm, body_len: Length = 14.2 mm, spigot_len: Length = 11.12 mm)
std.kits.gearbox.shafts.worm.WormAssembly(pair: WormPair, line: WormLine, choices: Choices, hw: HousingHardware)
std.kits.gearbox.sheet.gear.DrivenGear(pair: ToothPair, shift: Count = 0, rim_width: Length = 100 mm, hub_len: Length = 196 mm, bore_d: Length = 120 mm, hole_pcd: Length = 296 mm, rim_id: Length = 415 mm, web_recess: Length = 20 mm, hole_d: Length = 40 mm, hub_r: Length = 0 mm, kw_w: Length = 0 mm, kw_depth_total: Length = 131 mm, chamfer: Length = 2 mm, fillet_r: Length = 8 mm, end_fillet_r: Length = 4 mm, draft: Angle = 7 deg, accuracy: Text = "8", material_name: Text = "STEEL C45", title_project: Text = "CHAIN CONVEYOR DRIVE SYSTEM DESIGN", title_name: Text = "DRIVEN HELICAL GEAR", title_number: Text = "ARCHEE-L01-01", title_drawn: Text = "Archee", title_guided: Text = "", title_organisation: Text = "Archee Studio")
std.kits.gearbox.sheet.tables.or_text(pick: Text, fallback: Text) -> Text
std.kits.gearbox.sheet.tables.comma_num(x: Ratio, decimals: Count) -> Text
std.kits.gearbox.sheet.tables.shaft_fit_code(fit: ShaftFit) -> Text
std.kits.gearbox.sheet.tables.fit_note(fits: FitChoices) -> Text
std.kits.gearbox.sheet.tables.assembly_notes(fits: FitChoices) -> List<Text>
std.kits.gearbox.sheet.tables.TechData(duty: Duty, drive: Drive, gears: GearChoices, tooth_pair: ToothPair, reported: ReportedData = ReportedData())
std.kits.gearbox.verify_laws.duty_hours_linear_in_years(years: Ratio in 1..20)
std.kits.gearbox.verify_laws.drive_output_torque_linear_in_power(power: Power in 1 kW..25 kW)
std.math.elec.ohms_power(voltage: Voltage, resistance: Resistance) -> Power
std.math.elec.buck_duty_cycle(v_out: Voltage, v_in: Voltage) -> Ratio
std.math.elec.inductor_ripple_current(v_in: Voltage, duty: Ratio, inductance: Inductance, freq: Frequency) -> Current
std.math.elec.power_non_negative(v: Voltage in 0 V..48 V, r: Resistance in 1 Ohm..100 kOhm)
std.math.mechanics.tip_speed(diameter: Length, omega: AngularVelocity) -> Velocity
std.math.mechanics.hoop_stress(pressure: Pressure, inner_radius: Length, wall_thickness: Length) -> Stress
std.math.mechanics.shaft_shear(torque: Torque, diameter: Length) -> Stress
std.math.mechanics.slenderness_ratio(eff_length: Length, radius_of_gyration: Length) -> Ratio
std.math.mechanics.safety_factor(allowable: Stress, applied: Stress) -> Ratio
std.math.mechanics.min_wall_thin_shell(pressure: Pressure, radius: Length, allowable: Stress) -> Length
std.math.mechanics.hoop_scales_linearly(p: Pressure in 1 MPa..40 MPa, r: Length in 20 mm..200 mm, t: Length in 2 mm..20 mm)
std.math.opt.DesignObjective(weight_mass: Ratio = 0.5, weight_cost: Ratio = 0.3, weight_loss: Ratio = 0.2)
std.math.opt.clamp_ratio(x: Ratio, lo: Ratio, hi: Ratio) -> Ratio
std.math.opt.lerp_ratio(a: Ratio, b: Ratio, t: Ratio) -> Ratio
std.math.opt.inv_lerp_ratio(a: Ratio, b: Ratio, x: Ratio) -> Ratio
std.math.opt.smoothstep(edge0: Ratio, edge1: Ratio, x: Ratio) -> Ratio
std.math.opt.pareto_dominates_2d(a1: Ratio, a2: Ratio, b1: Ratio, b2: Ratio) -> Bool
std.math.opt.weighted_score_3(v1: Ratio, w1: Ratio, v2: Ratio, w2: Ratio, v3: Ratio, w3: Ratio) -> Ratio
std.math.opt.quadratic_penalty(violation: Ratio, stiffness: Ratio) -> Ratio
std.math.opt.relative_residual(error_norm: Ratio, ref_norm: Ratio) -> Ratio
std.math.opt.converged(error_norm: Ratio, ref_norm: Ratio, tol: Ratio) -> Bool
std.mcad.bearings.bearing.DeepGrooveCode {B6205, B6206, B6207, B6208, B6209, B6210, B6211, B6212, B6305, B6306, B6307, B6308, B6309, B6310}
std.mcad.bearings.bearing.AngularContactCode {B7206, B7207, B7208, B7209, B7210, B7211, B7212, B7213, B7214, B7215, B7216, B7217, B7218, B46122}
std.mcad.bearings.bearing.TaperedRollerCode {T30205, T30206, T30207, T30208, T30209, T30210, T30305, T30306, T30307, T30308, T30309, T30310}
std.mcad.bearings.bearing.CylindricalRollerCode {NU205, NU206, NU207, NU208, NU209, NU210}
std.mcad.bearings.bearing.BearingHousingSeat
std.mcad.bearings.bearing.dgb_bore_d(c: DeepGrooveCode) -> Length
std.mcad.bearings.bearing.dgb_outer_d(c: DeepGrooveCode) -> Length
std.mcad.bearings.bearing.dgb_width(c: DeepGrooveCode) -> Length
std.mcad.bearings.bearing.dgb_dyn_c(c: DeepGrooveCode) -> Force
std.mcad.bearings.bearing.dgb_stat_c0(c: DeepGrooveCode) -> Force
std.mcad.bearings.bearing.acb_bore_d(c: AngularContactCode) -> Length
std.mcad.bearings.bearing.acb_outer_d(c: AngularContactCode) -> Length
std.mcad.bearings.bearing.acb_width(c: AngularContactCode) -> Length
std.mcad.bearings.bearing.acb_contact_angle(c: AngularContactCode) -> Angle
std.mcad.bearings.bearing.acb_dyn_c(c: AngularContactCode) -> Force
std.mcad.bearings.bearing.acb_stat_c0(c: AngularContactCode) -> Force
std.mcad.bearings.bearing.trb_bore_d(c: TaperedRollerCode) -> Length
std.mcad.bearings.bearing.trb_outer_d(c: TaperedRollerCode) -> Length
std.mcad.bearings.bearing.trb_width(c: TaperedRollerCode) -> Length
std.mcad.bearings.bearing.trb_contact_angle(c: TaperedRollerCode) -> Angle
std.mcad.bearings.bearing.trb_dyn_c(c: TaperedRollerCode) -> Force
std.mcad.bearings.bearing.trb_stat_c0(c: TaperedRollerCode) -> Force
std.mcad.bearings.bearing.crb_bore_d(c: CylindricalRollerCode) -> Length
std.mcad.bearings.bearing.crb_outer_d(c: CylindricalRollerCode) -> Length
std.mcad.bearings.bearing.crb_width(c: CylindricalRollerCode) -> Length
std.mcad.bearings.bearing.crb_dyn_c(c: CylindricalRollerCode) -> Force
std.mcad.bearings.bearing.crb_stat_c0(c: CylindricalRollerCode) -> Force
std.mcad.bearings.bearing.bearing_l10h(dyn_c: Force, equiv_p: Force, omega: AngularVelocity, exp_p: Ratio) -> Time
std.mcad.bearings.bearing.bearing_thermal_growth(span: Length, delta_t: Temp, alpha_per_k: Ratio) -> Length
std.mcad.bearings.bearing.bearing_residual_float(axial_float: Length, span: Length, delta_t: Temp) -> Length
std.mcad.bearings.bearing.DeepGrooveBearing(code: DeepGrooveCode = .B6207 per "ISO 15:2017#4", torque: Torque = 120 Nm given "torque", omega: AngularVelocity = 1500 rpm given "speed", p_dyn: Force = 3.2 kN given "dynamic load", p_stat: Force = 4.0 kN given "static load", span: Length = 220 mm given "span", delta_t: Temp = 50 dK given "temp rise", float_gap: Length = 0.8 mm given "float", life_min: Time = 10000 h per "ISO 281:2007#5.2") requires p_dyn > 0 N && p_stat > 0 N, "positive loads"
std.mcad.bearings.bearing.AngularContactBearing(code: AngularContactCode = .B7210 per "ISO 15:2017#4", torque: Torque = 350 Nm given "torque", omega: AngularVelocity = 1200 rpm given "speed", p_dyn: Force = 5.5 kN given "dynamic load", p_stat: Force = 7.0 kN given "static load", span: Length = 280 mm given "span", delta_t: Temp = 55 dK given "temp rise", float_gap: Length = 1.0 mm given "float", life_min: Time = 10000 h per "ISO 281:2007#5.2") requires p_dyn > 0 N && p_stat > 0 N, "positive loads"
std.mcad.bearings.bearing.TaperedRollerBearing(code: TaperedRollerCode = .T30208 per "ISO 355:2019#4", torque: Torque = 480 Nm given "torque", omega: AngularVelocity = 900 rpm given "speed", p_dyn: Force = 9.0 kN given "dynamic load", p_stat: Force = 14.0 kN given "static load", span: Length = 320 mm given "span", delta_t: Temp = 60 dK given "temp rise", float_gap: Length = 1.2 mm given "float", life_min: Time = 15000 h per "ISO 281:2007#5.2") requires p_dyn > 0 N && p_stat > 0 N, "positive loads"
std.mcad.bearings.bearing.dgb_outer_exceeds_bore(c: DeepGrooveCode) per "ISO 15:2017#4"
std.mcad.bearings.bearing.crb_outer_exceeds_bore(c: CylindricalRollerCode) per "ISO 15:2017#4"
std.mcad.bearings.bearing.thermal_growth_monotonic(span: Length in 100 mm..600 mm, dt: Temp in 10 dK..80 dK) per "ISO 15:2017#4"
std.mcad.bearings.bearing.trb_cone_width(c: TaperedRollerCode) -> Length
std.mcad.bearings.bearing.trb_cup_width(c: TaperedRollerCode) -> Length
std.mcad.bearings.rolling.dgb_number(c: DeepGrooveCode) -> Text
std.mcad.bearings.rolling.acb_number(c: AngularContactCode) -> Text
std.mcad.bearings.rolling.trb_number(c: TaperedRollerCode) -> Text
std.mcad.bearings.rolling.bearing_size(size: DeepGrooveCode)
std.mcad.bearings.rolling.bearing(size: DeepGrooveCode, corner: Length = 1.5 mm)
std.mcad.bearings.rolling.angular_size(size: AngularContactCode)
std.mcad.bearings.rolling.angular_bearing(size: AngularContactCode, corner: Length = 1.5 mm)
std.mcad.bearings.rolling.taper_bearing_size(size: TaperedRollerCode)
std.mcad.bearings.rolling.taper_bearing(size: TaperedRollerCode, corner: Length = 1.5 mm, contact: Angle = 20 deg)
std.mcad.drives.belt.BeltProfile {VBeltSPZ, VBeltSPA, VBeltSPB, VBeltSPC, HTD5M, HTD8M, GT2_2M, GT2_3M}
std.mcad.drives.belt.BeltSpan
std.mcad.drives.belt.belt_min_pulley_dia(profile: BeltProfile) -> Length
std.mcad.drives.belt.belt_max_speed(profile: BeltProfile) -> Velocity
std.mcad.drives.belt.belt_is_synchronous(profile: BeltProfile) -> Bool
std.mcad.drives.belt.belt_tooth_pitch(profile: BeltProfile) -> Length
std.mcad.drives.belt.belt_nominal_width(profile: BeltProfile) -> Length
std.mcad.drives.belt.belt_sync_pulley_dia(profile: BeltProfile, z_teeth: Count) -> Length
std.mcad.drives.belt.belt_wrap_angle_small(d1: Length, d2: Length, center_dist: Length) -> Angle
std.mcad.drives.belt.belt_open_pitch_length(d1: Length, d2: Length, center_dist: Length) -> Length
std.mcad.drives.belt.belt_linear_velocity(d1: Length, omega1: AngularVelocity) -> Velocity
std.mcad.drives.belt.belt_effective_pull(power: Power, velocity: Velocity) -> Force
std.mcad.drives.belt.belt_arc_correction(wrap_angle: Angle) -> Ratio
std.mcad.drives.belt.belt_speed_ratio(d1: Length, d2: Length) -> Ratio
std.mcad.drives.belt.BeltDrive(profile: BeltProfile = .VBeltSPA per "ISO 4184:1992", d1: Length = 125 mm given "driver pulley pitch diameter", d2: Length = 250 mm given "driven pulley pitch diameter", center_dist: Length = 500 mm given "shaft center distance", belt_count: Count = 2 given "number of parallel belts", rated_power_per_belt: Power = 4.5 kW given "catalog rated power per belt", service_factor: Ratio = 1.2 given "drive application service factor", power_in: Power = 7.5 kW given "transmitted drive power", omega1: AngularVelocity = 1450 rpm given "driver pulley angular speed") requires d1 > 0 mm && d2 > 0 mm && center_dist > 0.5 * (d1 + d2), "pulleys must clear each other" requires belt_count >= 1 && service_factor >= 1.0 && power_in >= 0 W, "valid belt count, service factor, and power"
std.mcad.drives.belt.belt_equal_pulleys_full_wrap(d: Length, c: Length)
std.mcad.drives.belt.belt_length_grows_with_center(c: Length in 300 mm..900 mm)
std.mcad.drives.belt.belt_wrap_improves_with_center(c: Length in 300 mm..900 mm)
std.mcad.drives.bevel.BevelToothForm {Straight, Spiral, Zerol}
std.mcad.drives.bevel.BevelModule = Length where self >= 1 mm && self <= 25 mm
std.mcad.drives.bevel.BevelMesh
std.mcad.drives.bevel.bevel_pitch_dia(m: BevelModule, z: Count) -> Length
std.mcad.drives.bevel.bevel_pinion_cone_angle(z1: Count, z2: Count) -> Angle
std.mcad.drives.bevel.bevel_gear_cone_angle(z1: Count, z2: Count) -> Angle
std.mcad.drives.bevel.bevel_outer_cone_distance(m: BevelModule, z1: Count, z2: Count) -> Length
std.mcad.drives.bevel.bevel_max_face_width(cone_distance: Length) -> Length
std.mcad.drives.bevel.bevel_mean_cone_distance(cone_distance: Length, face_width: Length) -> Length
std.mcad.drives.bevel.bevel_mean_pitch_dia(m: BevelModule, z1: Count, z2: Count, face_width: Length) -> Length
std.mcad.drives.bevel.bevel_tip_dia(m: BevelModule, z: Count, pitch_cone_angle: Angle) -> Length
std.mcad.drives.bevel.bevel_speed_ratio(z1: Count, z2: Count) -> Ratio
std.mcad.drives.bevel.bevel_tangential_force(torque: Torque, pitch_d: Length) -> Force
std.mcad.drives.bevel.bevel_radial_force(ft: Force, pressure_angle: Angle, pitch_cone_angle: Angle) -> Force
std.mcad.drives.bevel.bevel_axial_force(ft: Force, pressure_angle: Angle, pitch_cone_angle: Angle) -> Force
std.mcad.drives.bevel.BevelGearPair(form: BevelToothForm = .Straight, m: BevelModule = 4 mm, z1: Count = 18, z2: Count = 36, face_width: Length = 24 mm, pressure_angle: Angle = 20 deg, pinion_torque: Torque = 120 Nm, pinion_omega: AngularVelocity = 900 rpm, pinion_bore: Length = 24 mm, gear_bore: Length = 40 mm) requires z1 >= 12 && z2 >= 12 && face_width > 0 mm && pressure_angle > 0 deg && pressure_angle <= 30 deg, "valid gear geometry" requires pinion_torque >= 0 Nm && pinion_omega >= 0 rpm && pinion_bore > 0 mm && gear_bore > 0 mm, "valid load and bores"
std.mcad.drives.bevel.bevel_cone_angles_sum_right(z1: Count in 12..30, z2: Count in 12..60)
std.mcad.drives.bevel.bevel_face_width_limit_is_third(r: Length in 30 mm..300 mm)
std.mcad.drives.bevel.bevel_gear(module: Length, teeth: Count, mate: Count, width: Length, bore: Length, bore_fit: Text = "H7", pressure_angle: Angle = 20 deg, hub_d: Length = 0 mm, hub_length: Length = 0 mm, bore_chamfer: Length = 0 mm) requires module > 0 mm && teeth >= 8 && mate >= 8 && width > 0 mm && bore > 0 mm && pressure_angle > 0 deg && pressure_angle < 45 deg && hub_d >= 0 mm && hub_length >= 0 mm && bore_chamfer >= 0 mm, "a bevel gear needs positive module, teeth >= 8, mate >= 8, width and bore"
std.mcad.drives.chain.ChainCode {C06B, C08B, C10B, C12B, C16B}
std.mcad.drives.chain.ChainStrand
std.mcad.drives.chain.chain_pitch(code: ChainCode) -> Length
std.mcad.drives.chain.chain_roller_dia(code: ChainCode) -> Length
std.mcad.drives.chain.chain_inner_width(code: ChainCode) -> Length
std.mcad.drives.chain.chain_min_tensile(code: ChainCode) -> Force
std.mcad.drives.chain.sprocket_pitch_dia(code: ChainCode, z_teeth: Count) -> Length
std.mcad.drives.chain.chain_exact_links(code: ChainCode, z1: Count, z2: Count, center_dist: Length) -> Ratio
std.mcad.drives.chain.chain_even_links(code: ChainCode, z1: Count, z2: Count, center_dist: Length) -> Count
std.mcad.drives.chain.chain_polygon_variation(z1: Count) -> Ratio
std.mcad.drives.chain.chain_linear_velocity(code: ChainCode, z1: Count, omega1: AngularVelocity) -> Velocity
std.mcad.drives.chain.chain_working_tension(power: Power, velocity: Velocity) -> Force
std.mcad.drives.chain.chain_tensile_sf(code: ChainCode, tension: Force) -> Ratio
std.mcad.drives.chain.RollerChainDrive(code: ChainCode = .C08B per "ISO 606:2015#4", z1: Count = 19 per "ISO 606:2015#4", z2: Count = 38 per "ISO 606:2015#4", center_dist: Length = 400 mm per "ISO 606:2015#4", power_in: Power = 4.0 kW given "transmitted drive power", omega1: AngularVelocity = 960 rpm given "driver sprocket speed", min_sf: Ratio = 7.0 per "ISO 606:2015#4") requires z1 >= 17 && z2 >= z1, "driver needs at least 17 teeth and ratio >= 1" requires center_dist > 0 mm && power_in > 0 W && min_sf >= 5.0, "valid center distance, power, and safety factor"
std.mcad.drives.chain.chain_roller_below_pitch(code: ChainCode) per "ISO 606:2015#4"
std.mcad.drives.chain.chain_polygon_drops_with_teeth(z: Count in 17..45) per "ISO 606:2015#4"
std.mcad.drives.chain.chain_pitch_dia_grows_with_teeth(z: Count in 17..60) per "ISO 606:2015#4"
std.mcad.drives.coupling.CouplingType {RigidFlange, ElasticJaw, ElasticPin}
std.mcad.drives.coupling.CouplingSize {S50, S65, S80, S100, S125, S160, S200}
std.mcad.drives.coupling.CouplingHub
std.mcad.drives.coupling.coupling_od(size: CouplingSize) -> Length
std.mcad.drives.coupling.coupling_min_bore(size: CouplingSize) -> Length
std.mcad.drives.coupling.coupling_max_bore(size: CouplingSize) -> Length
std.mcad.drives.coupling.coupling_rated_torque(size: CouplingSize) -> Torque
std.mcad.drives.coupling.coupling_max_rpm(size: CouplingSize) -> AngularVelocity
std.mcad.drives.coupling.coupling_bolt_count(size: CouplingSize) -> Count
std.mcad.drives.coupling.coupling_pcd(size: CouplingSize) -> Length
std.mcad.drives.coupling.coupling_bolt_dia(size: CouplingSize) -> Length
std.mcad.drives.coupling.coupling_angular_limit(kind: CouplingType) -> Angle
std.mcad.drives.coupling.coupling_radial_limit(kind: CouplingType) -> Length
std.mcad.drives.coupling.coupling_bolt_shear_stress(torque: Torque, pcd: Length, bolt_count: Count, bolt_d: Length) -> Stress
std.mcad.drives.coupling.ShaftCoupling(kind: CouplingType = .ElasticPin per "DIN 740-1:1986#4", size: CouplingSize = .S100 per "DIN 740-1:1986#4", bore_d: Length = 35 mm @ H7/k6 per "ISO 286-2:2010#Table-1", torque: Torque = 220 Nm given "nominal transmitted torque", service_factor: Ratio = 1.4 per "DIN 740-1:1986#4", omega: AngularVelocity = 1500 rpm given "nominal shaft speed", misalign_ang: Angle = 0.2 deg given "operating angular misalignment", misalign_rad: Length = 0.1 mm given "operating radial misalignment", allow_bolt_shear: Stress = 120 MPa per "DIN 740-1:1986#4") requires torque >= 0 Nm && service_factor >= 1.0 && omega >= 0 rpm, "valid load and speed inputs" requires misalign_ang >= 0 deg && misalign_rad >= 0 mm, "non-negative misalignments"
std.mcad.drives.coupling.coupling_bore_ordered(size: CouplingSize) per "DIN 740-1:1986#4"
std.mcad.drives.coupling.coupling_pcd_inside_od(size: CouplingSize) per "DIN 740-1:1986#4"
std.mcad.drives.coupling.coupling_bolt_shear_grows_with_torque(t: Torque in 50 Nm..400 Nm) per "DIN 740-1:1986#4"
std.mcad.drives.elastic_coupling.ElasticPinSize {T6_3, T16, T31_5, T63, T125, T250, T500, T1000, T2000}
std.mcad.drives.elastic_coupling.ElasticCouplingPort
std.mcad.drives.elastic_coupling.ep_rated_torque(size: ElasticPinSize) -> Torque
std.mcad.drives.elastic_coupling.ep_max_bore(size: ElasticPinSize) -> Length
std.mcad.drives.elastic_coupling.ep_max_rpm(size: ElasticPinSize) -> AngularVelocity
std.mcad.drives.elastic_coupling.ep_outside_d(size: ElasticPinSize) -> Length
std.mcad.drives.elastic_coupling.ep_pitch_circle_d(size: ElasticPinSize) -> Length
std.mcad.drives.elastic_coupling.ep_pin_count(size: ElasticPinSize) -> Count
std.mcad.drives.elastic_coupling.ep_gap(size: ElasticPinSize) -> Length
std.mcad.drives.elastic_coupling.ep_bushed_flange_len(size: ElasticPinSize) -> Length
std.mcad.drives.elastic_coupling.ep_pinned_flange_len(size: ElasticPinSize) -> Length
std.mcad.drives.elastic_coupling.ep_bush_od(size: ElasticPinSize) -> Length
std.mcad.drives.elastic_coupling.ep_bush_len(size: ElasticPinSize) -> Length
std.mcad.drives.elastic_coupling.ep_pin_d(size: ElasticPinSize) -> Length
std.mcad.drives.elastic_coupling.ep_arm_len(size: ElasticPinSize) -> Length
std.mcad.drives.elastic_coupling.ep_select_size(design_torque: Torque) -> ElasticPinSize
std.mcad.drives.elastic_coupling.ep_pin_shear_stress(torque: Torque, size: ElasticPinSize) -> Stress
std.mcad.drives.elastic_coupling.ep_bush_bearing_stress(torque: Torque, size: ElasticPinSize) -> Stress
std.mcad.drives.elastic_coupling.ElasticPinCoupling(torque: Torque = 180 Nm given "nominal transmitted torque", service_factor: Ratio = 1.25 given "driven machine service factor", bore1: Length = 32 mm @ H7/k6 per "ISO 286-2:2010#Table-1", bore2: Length = 32 mm @ H7/k6 per "ISO 286-2:2010#Table-1", omega: AngularVelocity = 1500 rpm given "nominal shaft speed", allow_pin_shear: Stress = 60 MPa given "allowable steel pin shear", allow_bush_pressure: Stress = 3.0 MPa given "allowable rubber bush bearing pressure") requires torque >= 0 Nm && service_factor >= 1.0 && omega >= 0 rpm, "valid coupling duty inputs" requires bore1 > 0 mm && bore2 > 0 mm, "positive shaft bores"
std.mcad.drives.elastic_coupling.ep_pitch_inside_outside(size: ElasticPinSize)
std.mcad.drives.elastic_coupling.ep_pin_shear_scales_with_torque(t: Torque in 20 Nm..200 Nm)
std.mcad.drives.flange.FlangeDN {DN25, DN40, DN50, DN65, DN80, DN100, DN150, DN200}
std.mcad.drives.flange.FlangePN {PN10, PN16, PN25, PN40}
std.mcad.drives.flange.FlangeFace
std.mcad.drives.flange.flange_dn_mm(dn: FlangeDN) -> Length
std.mcad.drives.flange.flange_pn_pressure(pn: FlangePN) -> Pressure
std.mcad.drives.flange.flange_raised_face_od(dn: FlangeDN) -> Length
std.mcad.drives.flange.flange_od(dn: FlangeDN, pn: FlangePN) -> Length
std.mcad.drives.flange.flange_pcd(dn: FlangeDN, pn: FlangePN) -> Length
std.mcad.drives.flange.flange_bolt_count(dn: FlangeDN, pn: FlangePN) -> Count
std.mcad.drives.flange.flange_bolt_dia(dn: FlangeDN, pn: FlangePN) -> Length
std.mcad.drives.flange.flange_gasket_area(dn: FlangeDN) -> Area
std.mcad.drives.flange.flange_hydro_thrust(dn: FlangeDN, test_pressure: Pressure) -> Force
std.mcad.drives.flange.flange_gasket_seating_stress(dn: FlangeDN, total_clamp: Force) -> Stress
std.mcad.drives.flange.flange_residual_gasket_stress(dn: FlangeDN, total_clamp: Force, test_pressure: Pressure) -> Stress
std.mcad.drives.flange.PipeFlange(dn: FlangeDN = .DN80 per "ISO 7005-1:2011#5", pn: FlangePN = .PN16 per "ISO 7005-1:2011#5", work_pressure: Pressure = 12 bar given "operating line pressure", bolt_preload_each: Force = 28 kN given "preload per flange bolt", min_seating_stress: Stress = 12 MPa per "ISO 7005-1:2011#5", hydro_factor: Ratio = 1.5 per "ISO 7005-1:2011#5") requires work_pressure > 0 bar && bolt_preload_each > 0 N && hydro_factor >= 1.5, "positive operating pressure, preload, and hydro factor"
std.mcad.drives.flange.flange_envelope_ordered(dn: FlangeDN, pn: FlangePN) per "ISO 7005-1:2011#5"
std.mcad.drives.flange.flange_gasket_area_positive(dn: FlangeDN) per "ISO 7005-1:2011#5"
std.mcad.drives.gear.GearHand {Spur, LeftHand, RightHand}
std.mcad.drives.gear.GearModule = Length where self >= 0.5 mm && self <= 25 mm
std.mcad.drives.gear.GearHelix = Angle where self >= 0 deg && self <= 45 deg
std.mcad.drives.gear.GearToothMesh
std.mcad.drives.gear.gear_normal_pressure_angle() -> Angle
std.mcad.drives.gear.gear_transverse_module(m: GearModule, beta: GearHelix) -> Length
std.mcad.drives.gear.gear_pitch_dia(m: GearModule, z: Count, beta: GearHelix) -> Length
std.mcad.drives.gear.gear_tip_dia(m: GearModule, z: Count, beta: GearHelix) -> Length
std.mcad.drives.gear.gear_root_dia(m: GearModule, z: Count, beta: GearHelix) -> Length
std.mcad.drives.gear.gear_transverse_pressure_angle(beta: GearHelix) -> Angle
std.mcad.drives.gear.gear_base_dia(m: GearModule, z: Count, beta: GearHelix) -> Length
std.mcad.drives.gear.gear_center_distance(m: GearModule, z1: Count, z2: Count, beta: GearHelix) -> Length
std.mcad.drives.gear.gear_min_teeth_undercut(beta: GearHelix) -> Ratio
std.mcad.drives.gear.gear_tangential_force(torque: Torque, pitch_d: Length) -> Force
std.mcad.drives.gear.gear_axial_force(ft: Force, beta: GearHelix) -> Force
std.mcad.drives.gear.gear_radial_force(ft: Force, beta: GearHelix) -> Force
std.mcad.drives.gear.gear_pitch_velocity(pitch_d: Length, omega: AngularVelocity) -> Velocity
std.mcad.drives.gear.gear_lewis_stress(ft: Force, b: Length, m: GearModule, y_form: Ratio) -> Stress
std.mcad.drives.gear.HelicalGear(m: GearModule = 4 mm per "ISO 53-1:1998#4", z: Count = 24 given "number of gear teeth", beta: GearHelix = 15 deg given "helix angle", hand: GearHand = .RightHand given "helix hand direction", b: Length = 48 mm given "gear face width", bore_d: Length = 35 mm @ H7/k6 per "ISO 286-2:2010#Table-1", torque: Torque = 320 Nm given "nominal transmitted torque", omega: AngularVelocity = 900 rpm given "nominal shaft speed", y_form: Ratio = 2.6 per "AGMA 2001-D04:2004", allow_bending: Stress = 240 MPa given "allowable tooth root bending stress") requires z >= 17, "ISO 53 undercut guard requires at least 17 teeth" requires b > 0 mm && bore_d > 0 mm, "positive face width and bore diameter"
std.mcad.drives.gear.gear_circles_ordered(m: GearModule, z: Count, beta: GearHelix)
std.mcad.drives.gear.gear_helical_pitch_exceeds_spur(m: GearModule in 2 mm..10 mm, z: Count in 17..80, beta: GearHelix in 5 deg..35 deg)
std.mcad.drives.gear.gear_center_distance_symmetric(m: GearModule in 2 mm..8 mm, z1: Count in 17..40, z2: Count in 20..80)
std.mcad.drives.gear.gear(module: Length, teeth: Count, width: Length, bore: Length, bore_fit: Text = "H7", helix: Angle = 0 deg, chamfer: Length = 0 mm, bore_chamfer: Length = chamfer, solid: Bool = false)
std.mcad.drives.planetary.PlanetaryMode {RingFixed, SunFixed, CarrierFixed}
std.mcad.drives.planetary.PlanetaryMesh
std.mcad.drives.planetary.planetary_willis_ring_speed(omega_s: AngularVelocity, omega_c: AngularVelocity, z_s: Count, z_r: Count) -> AngularVelocity
std.mcad.drives.planetary.planetary_carrier_ratio(z_s: Count, z_r: Count) -> Ratio
std.mcad.drives.planetary.planetary_ring_teeth(z_s: Count, z_p: Count) -> Count
std.mcad.drives.planetary.planetary_coaxial_ok(z_s: Count, z_p: Count, z_r: Count) -> Bool
std.mcad.drives.planetary.planetary_assembly_ok(z_s: Count, z_r: Count, n_p: Count) -> Bool
std.mcad.drives.planetary.planetary_planet_clearance_ok(z_s: Count, z_p: Count, n_p: Count) -> Bool
std.mcad.drives.planetary.planetary_center_distance(m: Length, z_s: Count, z_p: Count) -> Length
std.mcad.drives.planetary.planetary_ring_torque(sun_torque: Torque, z_s: Count, z_r: Count) -> Torque
std.mcad.drives.planetary.planetary_carrier_torque(sun_torque: Torque, z_s: Count, z_r: Count) -> Torque
std.mcad.drives.planetary.planetary_torque_per_planet(sun_torque: Torque, n_p: Count, share_factor: Ratio) -> Torque
std.mcad.drives.planetary.planetary_planet_load_force(sun_torque: Torque, m: Length, z_s: Count, n_p: Count, share_factor: Ratio) -> Force
std.mcad.drives.planetary.PlanetaryGearset(m: Length = 2 mm, z_s: Count = 18, z_p: Count = 18, z_r: Count = 54, n_p: Count = 3, mode: PlanetaryMode = .RingFixed, sun_torque: Torque = 30 Nm, sun_omega: AngularVelocity = 1200 rpm, bore_d: Length = 16 mm, share_factor: Ratio = 1.15) requires m > 0 mm && z_s >= 6 && z_p >= 6 && z_r > z_s && n_p >= 2, "valid tooth and planet counts" requires sun_torque >= 0 Nm && sun_omega >= 0 rpm && bore_d > 0 mm && share_factor >= 1, "valid operating inputs"
std.mcad.drives.planetary.planetary_ratio_exceeds_two(z_s: Count in 12..30, z_p: Count in 12..30)
std.mcad.drives.planetary.planetary_carrier_torque_equals_sum(z_s: Count in 12..30, z_p: Count in 12..30)
std.mcad.drives.worm.WormProfile {ZA, ZN, ZI, ZK}
std.mcad.drives.worm.WormModule = Length where self >= 1 mm && self <= 25 mm
std.mcad.drives.worm.WormMesh
std.mcad.drives.worm.worm_ref_dia(m: WormModule, q: Ratio) -> Length
std.mcad.drives.worm.worm_lead_angle(z1: Count, q: Ratio) -> Angle
std.mcad.drives.worm.worm_tip_dia(m: WormModule, q: Ratio) -> Length
std.mcad.drives.worm.worm_root_dia(m: WormModule, q: Ratio) -> Length
std.mcad.drives.worm.worm_axial_pitch(m: WormModule) -> Length
std.mcad.drives.worm.worm_lead(m: WormModule, z1: Count) -> Length
std.mcad.drives.worm.wheel_ref_dia(m: WormModule, z2: Count) -> Length
std.mcad.drives.worm.wheel_tip_dia(m: WormModule, z2: Count) -> Length
std.mcad.drives.worm.wheel_root_dia(m: WormModule, z2: Count) -> Length
std.mcad.drives.worm.wheel_throat_radius(m: WormModule, q: Ratio) -> Length
std.mcad.drives.worm.worm_center_dist(m: WormModule, q: Ratio, z2: Count) -> Length
std.mcad.drives.worm.worm_mesh_efficiency(lead_angle: Angle, friction_angle: Angle) -> Ratio
std.mcad.drives.worm.worm_sliding_velocity(d1: Length, omega: AngularVelocity, lead_angle: Angle) -> Velocity
std.mcad.drives.worm.WormShaft(m: WormModule = 6 mm per "ISO 10828:2012#5", z1: Count = 2 per "ISO 10828:2012#5", q: Ratio = 11 per "DIN 3975-1:2017#4", profile: WormProfile = .ZI per "ISO 10828:2012#5", thread_len: Length = 84 mm given "threaded worm length", shaft_d: Length = 30 mm @ H7/k6 per "ISO 286-2:2010#Table-1", torque_in: Torque = 95 Nm given "input worm torque", omega_in: AngularVelocity = 1450 rpm given "input shaft speed", z2_mate: Count = 39 per "DIN 3975-1:2017#4") requires z1 >= 1 && z1 <= 6, "standard worm start count" requires q >= 6 && q <= 25, "standard diametral quotient"
std.mcad.drives.worm.WormWheel(m: WormModule = 6 mm per "ISO 10828:2012#5", z1: Count = 2 per "ISO 10828:2012#5", q: Ratio = 11 per "DIN 3975-1:2017#4", z2: Count = 39 per "DIN 3975-1:2017#4", face_width: Length = 52 mm per "DIN 3975-1:2017#4", bore_d: Length = 65 mm @ H7/k6 per "ISO 286-2:2010#Table-1", torque_out: Torque = 1480 Nm given "output wheel torque", omega_out: AngularVelocity = 74.36 rpm given "output wheel speed", friction_angle: Angle = 3.5 deg per "DIN 3996:2019") requires z2 >= 20, "minimum worm wheel teeth" requires face_width > 0 mm, "positive face width"
std.mcad.drives.worm.worm_center_matches_radii(m: WormModule, q: Ratio, z2: Count)
std.mcad.drives.worm.worm_lead_grows_with_starts(q: Ratio in 8..18)
std.mcad.drives.worm.worm_efficiency_unit_band(q: Ratio in 8..16, rho: Angle in 2 deg..8 deg)
std.mcad.fasteners.bolt.BoltSize {M3, M4, M5, M6, M8, M10, M12, M14, M16, M18, M20, M22, M24, M27, M30, M33, M36}
std.mcad.fasteners.bolt.BoltGrade {Class4_6, Class5_8, Class8_8, Class10_9, Class12_9}
std.mcad.fasteners.bolt.BoltJoint
std.mcad.fasteners.bolt.bolt_nominal_dia(size: BoltSize) -> Length
std.mcad.fasteners.bolt.bolt_pitch(size: BoltSize) -> Length
std.mcad.fasteners.bolt.bolt_across_flats(size: BoltSize) -> Length
std.mcad.fasteners.bolt.bolt_head_height(size: BoltSize) -> Length
std.mcad.fasteners.bolt.bolt_across_corners(size: BoltSize) -> Length
std.mcad.fasteners.bolt.bolt_minor_dia(size: BoltSize) -> Length
std.mcad.fasteners.bolt.bolt_thread_length(size: BoltSize, length: Length) -> Length
std.mcad.fasteners.bolt.bolt_shank_length(size: BoltSize, length: Length, fully_threaded: Bool) -> Length
std.mcad.fasteners.bolt.bolt_tensile_stress_area(size: BoltSize) -> Area
std.mcad.fasteners.bolt.bolt_proof_stress(grade: BoltGrade) -> Stress
std.mcad.fasteners.bolt.bolt_proof_load(size: BoltSize, grade: BoltGrade) -> Force
std.mcad.fasteners.bolt.HexBolt(size: BoltSize = .M10 per "ISO 4014:2022#4", grade: BoltGrade = .Class8_8 per "ISO 898-1:2013#Table-3", length: Length = 40 mm per "ISO 4014:2022#4", fully_threaded: Bool = false per "ISO 4017:2022#4", preload: Force = 22 kN given "assembly clamp preload") requires length >= 2 * bolt_nominal_dia(size), "bolt length must be at least twice nominal diameter" requires preload >= 0 N, "preload must be non-negative"
std.mcad.fasteners.bolt.bolt_head_clears_shank(size: BoltSize) per "ISO 4014:2022#4"
std.mcad.fasteners.bolt.bolt_minor_below_nominal(size: BoltSize) per "ISO 724:1993#4"
std.mcad.fasteners.bolt.bolt_thread_bounded_by_length(len: Length in 20 mm..300 mm) per "ISO 4014:2022#4"
std.mcad.fasteners.bolt.bolt_proof_load_increases_with_grade(size: BoltSize) per "ISO 898-1:2013#Table-3"
std.mcad.fasteners.bolt.bolt_nut_size(size: BoltSize) -> NutSize
std.mcad.fasteners.bolt.bolt_washer_size(size: BoltSize) -> WasherSize
std.mcad.fasteners.bolt.bolt_clearance_hole(size: BoltSize) -> Length
std.mcad.fasteners.bolt.bolt_tap_minor_dia(size: BoltSize) -> Length
std.mcad.fasteners.bolt.thread_size(size: BoltSize)
std.mcad.fasteners.bolt.bolt(size: BoltSize, length: Length)
std.mcad.fasteners.hole.hole(d: Length, depth: Length)
std.mcad.fasteners.hole.tapped_hole(size: BoltSize, thread: Length, depth: Length = thread + bolt_nominal_dia(size) / 2)
std.mcad.fasteners.key.KeySize {K2x2, K3x3, K4x4, K5x5, K6x6, K8x7, K10x8, K12x8, K14x9, K16x10, K18x11, K20x12, K22x14, K25x14, K28x16, K32x18, K36x20, K40x22, K45x25, K50x28, K56x32, K63x32, K70x36, K80x40, K90x45, K100x50}
std.mcad.fasteners.key.key_width(key: KeySize) -> Length
std.mcad.fasteners.key.key_height(key: KeySize) -> Length
std.mcad.fasteners.key.key_shaft_depth(key: KeySize) -> Length
std.mcad.fasteners.key.key_hub_depth(key: KeySize) -> Length
std.mcad.fasteners.key.key_top_d(key: KeySize) -> Length
std.mcad.fasteners.key.key_for(d: Length) -> KeySize
std.mcad.fasteners.key.key_of_width(width: Length) -> KeySize
std.mcad.fasteners.key.key_stock(room: Length) -> Length
std.mcad.fasteners.key.key_section(size: KeySize)
std.mcad.fasteners.locknut.LocknutCode {KM00, KM01, KM02, KM03, KM04, KM05, KM06, KM07, KM08, KM09, KM10, KM11, KM12, KM13, KM14, KM15, KM16, KM17, KM18, KM19, KM20}
std.mcad.fasteners.locknut.LocknutSeat
std.mcad.fasteners.locknut.locknut_thread_dia(code: LocknutCode) -> Length
std.mcad.fasteners.locknut.locknut_pitch(code: LocknutCode) -> Length
std.mcad.fasteners.locknut.locknut_od(code: LocknutCode) -> Length
std.mcad.fasteners.locknut.locknut_thickness(code: LocknutCode) -> Length
std.mcad.fasteners.locknut.locknut_slot_count(code: LocknutCode) -> Count
std.mcad.fasteners.locknut.mb_washer_thickness(code: LocknutCode) -> Length
std.mcad.fasteners.locknut.locknut_minor_dia(code: LocknutCode) -> Length
std.mcad.fasteners.locknut.locknut_retention_capacity(code: LocknutCode, allow_shear: Stress) -> Force
std.mcad.fasteners.locknut.BearingLocknut(code: LocknutCode = .KM08 per "DIN 981:2009#4", axial_preload: Force = 28 kN given "bearing seating axial preload", allow_shear: Stress = 120 MPa per "DIN 981:2009#4") requires axial_preload >= 0 N && allow_shear > 0 MPa, "non-negative preload and positive allowable shear"
std.mcad.fasteners.locknut.TabLockWasher(code: LocknutCode = .KM08 per "DIN 5406:1970#4", axial_preload: Force = 28 kN given "clamped bearing preload") requires axial_preload >= 0 N, "non-negative preload"
std.mcad.fasteners.locknut.locknut_od_exceeds_thread(code: LocknutCode) per "DIN 981:2009#4"
std.mcad.fasteners.locknut.locknut_capacity_grows_with_shear(code: LocknutCode, tau: Stress in 80 MPa..200 MPa) per "DIN 981:2009#4"
std.mcad.fasteners.nut.NutSize {M3, M4, M5, M6, M8, M10, M12, M14, M16, M18, M20, M22, M24, M27, M30, M33, M36}
std.mcad.fasteners.nut.NutSeat
std.mcad.fasteners.nut.nut_nominal_dia(size: NutSize) -> Length
std.mcad.fasteners.nut.nut_pitch(size: NutSize) -> Length
std.mcad.fasteners.nut.nut_across_flats(size: NutSize) -> Length
std.mcad.fasteners.nut.nut_height_max(size: NutSize) -> Length
std.mcad.fasteners.nut.nut_height_jam(size: NutSize) -> Length
std.mcad.fasteners.nut.nut_across_corners(size: NutSize) -> Length
std.mcad.fasteners.nut.nut_bearing_area(size: NutSize) -> Area
std.mcad.fasteners.nut.nut_engaged_threads(height: Length, pitch: Length) -> Ratio
std.mcad.fasteners.nut.nut_bearing_stress(clamp_force: Force, size: NutSize) -> Stress
std.mcad.fasteners.nut.HexNut(size: NutSize = .M10 per "ISO 4032:2023#4", clamp_force: Force = 22 kN given "design clamp load", allow_bearing: Stress = 350 MPa per "ISO 4032:2023#4") requires clamp_force >= 0 N, "clamp force must be non-negative"
std.mcad.fasteners.nut.JamNut(size: NutSize = .M10 per "DIN 439:1987#4", lock_force: Force = 10 kN given "jam locking preload", allow_bearing: Stress = 350 MPa per "ISO 4032:2023#4") requires lock_force >= 0 N, "lock force must be non-negative"
std.mcad.fasteners.nut.nut_style1_taller_than_jam(size: NutSize) per "ISO 4032:2023#4"
std.mcad.fasteners.nut.nut_corners_exceed_flats(size: NutSize) per "ISO 4032:2023#4"
std.mcad.fasteners.nut.nut_bearing_stress_scales_with_force(f: Force in 1 kN..80 kN) per "ISO 4032:2023#4"
std.mcad.fasteners.nut.nut_bolt_size(size: NutSize) -> BoltSize
std.mcad.fasteners.nut.nut(size: NutSize)
std.mcad.fasteners.pin.PinShearJoint
std.mcad.fasteners.pin.taper_pin_ratio() -> Ratio
std.mcad.fasteners.pin.taper_pin_large_dia(d_small: Length, length: Length) -> Length
std.mcad.fasteners.pin.taper_pin_mean_dia(d_small: Length, length: Length) -> Length
std.mcad.fasteners.pin.pin_double_shear_stress(shear_force: Force, pin_dia: Length) -> Stress
std.mcad.fasteners.pin.dowel_pin_chamfer(pin_dia: Length) -> Length
std.mcad.fasteners.pin.TaperPin(d_small: Length = 8 mm per "ISO 2339:1986#4", length: Length = 50 mm per "ISO 2339:1986#4", shear_force: Force = 6 kN given "transverse locating shear load", allow_shear: Stress = 120 MPa per "ISO 2339:1986#4") requires d_small >= 2 mm && length >= 3 * d_small, "ISO 2339 taper pin proportions"
std.mcad.fasteners.pin.DowelPin(diameter: Length = 10 mm @ m6 per "ISO 8734:1997#4", length: Length = 40 mm per "ISO 8734:1997#4", shear_force: Force = 14 kN given "dowel locating shear load", allow_shear: Stress = 180 MPa per "ISO 8734:1997#4") requires diameter >= 2 mm && diameter <= 25 mm, "ISO 8734 dowel pin diameter range" requires length >= 2 * diameter, "minimum dowel pin engagement length"
std.mcad.fasteners.pin.taper_pin_1_to_50(d: Length in 3 mm..16 mm, len: Length in 20 mm..100 mm) per "ISO 2339:1986#4"
std.mcad.fasteners.pin.taper_pin(d: Length, length: Length)
std.mcad.fasteners.retaining_ring.CirclipCodeExt {S10, S12, S15, S17, S20, S25, S30, S35, S40, S45, S50, S55, S60}
std.mcad.fasteners.retaining_ring.CirclipCodeInt {B22, B26, B28, B32, B35, B40, B42, B47, B52, B62, B72, B80}
std.mcad.fasteners.retaining_ring.CirclipGroove
std.mcad.fasteners.retaining_ring.ext_circlip_shaft_d(code: CirclipCodeExt) -> Length
std.mcad.fasteners.retaining_ring.ext_circlip_groove_d(code: CirclipCodeExt) -> Length
std.mcad.fasteners.retaining_ring.ext_circlip_groove_w(code: CirclipCodeExt) -> Length
std.mcad.fasteners.retaining_ring.ext_circlip_thickness(code: CirclipCodeExt) -> Length
std.mcad.fasteners.retaining_ring.int_circlip_bore_d(code: CirclipCodeInt) -> Length
std.mcad.fasteners.retaining_ring.int_circlip_groove_d(code: CirclipCodeInt) -> Length
std.mcad.fasteners.retaining_ring.int_circlip_groove_w(code: CirclipCodeInt) -> Length
std.mcad.fasteners.retaining_ring.int_circlip_thickness(code: CirclipCodeInt) -> Length
std.mcad.fasteners.retaining_ring.groove_thrust_capacity(nominal_d: Length, groove_depth: Length, allow_bearing: Stress) -> Force
std.mcad.fasteners.retaining_ring.ring_shear_capacity(nominal_d: Length, thickness: Length, allow_shear: Stress) -> Force
std.mcad.fasteners.retaining_ring.ExternalCirclip(code: CirclipCodeExt = .S30 per "DIN 471:2011#4", axial_thrust: Force = 8 kN given "retained axial thrust load", allow_groove_bearing: Stress = 240 MPa per "DIN 471:2011#4", allow_ring_shear: Stress = 360 MPa per "DIN 471:2011#4") requires axial_thrust >= 0 N && allow_groove_bearing > 0 MPa && allow_ring_shear > 0 MPa, "valid thrust load and allowable stresses"
std.mcad.fasteners.retaining_ring.InternalCirclip(code: CirclipCodeInt = .B62 per "DIN 472:2011#4", axial_thrust: Force = 25 kN given "retained bore thrust load", allow_groove_bearing: Stress = 240 MPa per "DIN 472:2011#4", allow_ring_shear: Stress = 360 MPa per "DIN 472:2011#4") requires axial_thrust >= 0 N && allow_groove_bearing > 0 MPa && allow_ring_shear > 0 MPa, "valid thrust load and allowable stresses"
std.mcad.fasteners.retaining_ring.ext_groove_below_shaft(code: CirclipCodeExt) per "DIN 471:2011#4"
std.mcad.fasteners.retaining_ring.int_groove_above_bore(code: CirclipCodeInt) per "DIN 472:2011#4"
std.mcad.fasteners.retaining_ring.groove_capacity_grows_with_depth(t: Length in 0.2 mm..2.0 mm) per "DIN 471:2011#4"
std.mcad.fasteners.spline.SplinePressureAngle {PA30, PA37_5, PA45}
std.mcad.fasteners.spline.SplineModule = Length where self >= 0.5 mm && self <= 10 mm
std.mcad.fasteners.spline.SplineMesh
std.mcad.fasteners.spline.spline_angle_val(pa: SplinePressureAngle) -> Angle
std.mcad.fasteners.spline.spline_pitch_dia(m: SplineModule, z_teeth: Count) -> Length
std.mcad.fasteners.spline.spline_base_dia(m: SplineModule, z_teeth: Count, pa: SplinePressureAngle) -> Length
std.mcad.fasteners.spline.spline_major_dia(m: SplineModule, z_teeth: Count, pa: SplinePressureAngle) -> Length
std.mcad.fasteners.spline.spline_minor_dia(m: SplineModule, z_teeth: Count, pa: SplinePressureAngle) -> Length
std.mcad.fasteners.spline.spline_eff_tooth_height(m: SplineModule, pa: SplinePressureAngle) -> Length
std.mcad.fasteners.spline.spline_flank_pressure(torque: Torque, m: SplineModule, z_teeth: Count, pa: SplinePressureAngle, engage_len: Length, dist_factor: Ratio) -> Stress
std.mcad.fasteners.spline.spline_shaft_shear(torque: Torque, m: SplineModule, z_teeth: Count, pa: SplinePressureAngle) -> Stress
std.mcad.fasteners.spline.InvoluteSpline(m: SplineModule = 2.0 mm per "ISO 4156-1:2021#5", z_teeth: Count = 20 per "ISO 4156-1:2021#5", pa: SplinePressureAngle = .PA30 per "ISO 4156-1:2021#5", engage_len: Length = 36 mm per "ISO 4156-1:2021#5", torque: Torque = 650 Nm given "transmitted spline torque", omega: AngularVelocity = 800 rpm given "nominal shaft speed", dist_factor: Ratio = 0.75 per "ISO 4156-1:2021#5", allow_flank: Stress = 120 MPa per "ISO 4156-1:2021#5", allow_shear: Stress = 100 MPa per "ISO 4156-1:2021#5") requires z_teeth >= 6 && engage_len > 0 mm && torque >= 0 Nm, "valid spline tooth count, length, and torque" requires dist_factor > 0 && dist_factor <= 1.0, "load distribution factor in (0, 1]"
std.mcad.fasteners.spline.spline_circles_ordered(m: SplineModule, z: Count, pa: SplinePressureAngle) per "ISO 4156-1:2021#5"
std.mcad.fasteners.spline.spline_flank_drops_with_length(l: Length in 20 mm..60 mm) per "ISO 4156-1:2021#5"
std.mcad.fasteners.spline.spline_base_smaller_at_higher_angle(z: Count in 10..40) per "ISO 4156-1:2021#5"
std.mcad.fasteners.spring.SpringEndType {OpenNotGround, OpenGround, ClosedNotGround, ClosedGround}
std.mcad.fasteners.spring.SpringMaterial {MusicWire, OilTempered, ChromeVanadium, Stainless302}
std.mcad.fasteners.spring.SpringRate = 1 N / 1 mm
std.mcad.fasteners.spring.SpringIndex = Ratio where self >= 4 && self <= 16
std.mcad.fasteners.spring.SpringSeat
std.mcad.fasteners.spring.spring_shear_modulus(mat: SpringMaterial) -> Stress
std.mcad.fasteners.spring.spring_allow_shear(mat: SpringMaterial) -> Stress
std.mcad.fasteners.spring.spring_index(d_wire: Length, d_mean: Length) -> Ratio
std.mcad.fasteners.spring.spring_wahl_factor(c: SpringIndex) -> Ratio
std.mcad.fasteners.spring.spring_rate(g: Stress, d_wire: Length, d_mean: Length, n_active: Ratio) -> SpringRate
std.mcad.fasteners.spring.spring_total_coils(n_active: Ratio, end_type: SpringEndType) -> Ratio
std.mcad.fasteners.spring.spring_solid_height(d_wire: Length, n_active: Ratio, end_type: SpringEndType) -> Length
std.mcad.fasteners.spring.spring_deflection(load: Force, rate: SpringRate) -> Length
std.mcad.fasteners.spring.spring_uncorrected_shear(load: Force, d_wire: Length, d_mean: Length) -> Stress
std.mcad.fasteners.spring.spring_wahl_shear(load: Force, d_wire: Length, d_mean: Length) -> Stress
std.mcad.fasteners.spring.spring_solid_force(rate: SpringRate, free_len: Length, solid_h: Length) -> Force
std.mcad.fasteners.spring.spring_buckling_ratio(free_len: Length, d_mean: Length) -> Ratio
std.mcad.fasteners.spring.HelicalCompressionSpring(d_wire: Length = 3.0 mm per "DIN EN 13906-1:2013#5", d_mean: Length = 24.0 mm per "DIN EN 13906-1:2013#5", n_active: Ratio = 10.0 per "DIN EN 13906-1:2013#5", free_len: Length = 75.0 mm per "DIN EN 13906-1:2013#5", end_type: SpringEndType = .ClosedGround per "DIN EN 13906-1:2013#5", material: SpringMaterial = .MusicWire per "DIN EN 13906-1:2013#5", working_load: Force = 180 N given "maximum working axial load") requires d_wire > 0 mm && d_mean > d_wire, "mean diameter must exceed wire diameter" requires n_active >= 2.0 && working_load >= 0 N, "valid coil count and non-negative load"
std.mcad.fasteners.spring.spring_wahl_exceeds_unity(c: SpringIndex) per "DIN EN 13906-1:2013#5"
std.mcad.fasteners.spring.spring_rate_drops_with_coils(n: Ratio in 4.0..20.0) per "DIN EN 13906-1:2013#5"
std.mcad.fasteners.spring.spring_wahl_decreases_with_index(c: SpringIndex in 4.0..14.0) per "DIN EN 13906-1:2013#5"
std.mcad.fasteners.washer.WasherSize {M3, M4, M5, M6, M8, M10, M12, M14, M16, M18, M20, M22, M24, M27, M30, M33, M36}
std.mcad.fasteners.washer.WasherFace
std.mcad.fasteners.washer.washer_bolt_dia(size: WasherSize) -> Length
std.mcad.fasteners.washer.plain_washer_id(size: WasherSize) -> Length
std.mcad.fasteners.washer.plain_washer_od(size: WasherSize) -> Length
std.mcad.fasteners.washer.plain_washer_thick(size: WasherSize) -> Length
std.mcad.fasteners.washer.spring_washer_id(size: WasherSize) -> Length
std.mcad.fasteners.washer.spring_washer_od(size: WasherSize) -> Length
std.mcad.fasteners.washer.spring_washer_thick(size: WasherSize) -> Length
std.mcad.fasteners.washer.spring_washer_split_angle() -> Angle
std.mcad.fasteners.washer.washer_bearing_area(inner_d: Length, outer_d: Length) -> Area
std.mcad.fasteners.washer.washer_radial_width(inner_d: Length, outer_d: Length) -> Length
std.mcad.fasteners.washer.washer_bearing_pressure(clamp_force: Force, inner_d: Length, outer_d: Length) -> Stress
std.mcad.fasteners.washer.PlainWasher(size: WasherSize = .M10 per "ISO 7089:2000#4", clamp_force: Force = 22 kN given "joint clamping load", allow_bearing: Stress = 300 MPa per "ISO 7089:2000#4") requires clamp_force >= 0 N, "clamp force must be non-negative"
std.mcad.fasteners.washer.SpringWasher(size: WasherSize = .M10 per "DIN 127:1987#4", split_angle: Angle = 60 deg per "DIN 127:1987#4", clamp_force: Force = 18 kN given "joint clamping load", allow_bearing: Stress = 350 MPa per "ISO 7089:2000#4") requires clamp_force >= 0 N, "clamp force must be non-negative"
std.mcad.fasteners.washer.plain_washer_clears_bolt(size: WasherSize) per "ISO 7089:2000#4"
std.mcad.fasteners.washer.spring_washer_clears_bolt(size: WasherSize) per "DIN 127:1987#4"
std.mcad.fasteners.washer.plain_washer_exceeds_spring_od(size: WasherSize) per "ISO 7089:2000#4"
std.mcad.fasteners.washer.spring_washer(size: WasherSize, standard: Text = "DIN 127")
std.mcad.fittings.DrainPlugKind {Cylindrical, Tapered}
std.mcad.fittings.OilSightGlassKind {Flat, Dome}
std.mcad.fittings.GreaseNippleSize {M6x1, M8x1, M10x1}
std.mcad.fittings.HousingPort
std.mcad.fittings.sight_glass_od(aperture_d: Length) -> Length
std.mcad.fittings.grease_nipple_thread_d(size: GreaseNippleSize) -> Length
std.mcad.fittings.grease_nipple_hex(size: GreaseNippleSize) -> Length
std.mcad.fittings.grease_nipple_height(size: GreaseNippleSize) -> Length
std.mcad.fittings.dipstick_stem_len(tip_len: Length, gauge_len: Length, top_len: Length) -> Length
std.mcad.fittings.breather_vent_area(vent_d: Length, vent_count: Count) -> Area
std.mcad.fittings.oil_flinger_rim(outer_d: Length, shaft_d: Length) -> Length
std.mcad.fittings.BreatherPlug(thread_d: Length = 27 mm per "ARC REDUCER-1:2026#breather-plug", pitch: Length = 2 mm per "ARC REDUCER-1:2026#breather-plug", stem_len: Length = 14.5 mm per "ARC REDUCER-1:2026#breather-plug", collar_d: Length = 36.3 mm per "ARC REDUCER-1:2026#breather-plug", collar_len: Length = 5.6 mm per "ARC REDUCER-1:2026#breather-plug", neck_d: Length = 25.0 mm per "ARC REDUCER-1:2026#breather-plug", neck_len: Length = 13.0 mm per "ARC REDUCER-1:2026#breather-plug", bore_d: Length = 15.3 mm per "ARC REDUCER-1:2026#breather-plug", skirt_d: Length = 32.3 mm per "ARC REDUCER-1:2026#breather-plug", skirt_bore: Length = 25.1 mm per "ARC REDUCER-1:2026#breather-plug", vent_d: Length = 3.0 mm per "ARC REDUCER-1:2026#breather-plug", vent_count: Count = 4 per "ARC REDUCER-1:2026#breather-plug") requires thread_d > 0 mm && pitch > 0 mm && bore_d > 0 mm, "positive breather thread and bore" requires stem_len > 0 mm && collar_len > 0 mm && neck_len > 0 mm, "positive breather lengths"
std.mcad.fittings.BreatherGasket(thread_d: Length = 27 mm per "ARC REDUCER-1:2026#breather-plug", od: Length = 38.3 mm per "ARC REDUCER-1:2026#breather-plug", thick: Length = 1.0 mm per "ARC REDUCER-1:2026#breather-plug") requires thread_d > 0 mm && thick > 0 mm, "positive breather gasket size"
std.mcad.fittings.DrainPlug(kind: DrainPlugKind = .Cylindrical per "DIN 910:2001#4", thread_d: Length = 20 mm per "DIN 910:2001#4", pitch: Length = 1.5 mm per "DIN 910:2001#4", thread_len: Length = 15 mm per "DIN 910:2001#4", flange_d: Length = 30 mm per "DIN 910:2001#4", flange_len: Length = 4.4 mm per "DIN 910:2001#4", hex_af: Length = 22 mm per "DIN 910:2001#4", head_len: Length = 9 mm per "DIN 910:2001#4") requires thread_d > 0 mm && pitch > 0 mm && thread_len > 0 mm, "positive drain plug thread" requires head_len > 0 mm && hex_af > 0 mm, "positive drain plug drive head"
std.mcad.fittings.DrainGasket(thread_d: Length = 20 mm per "ARC REDUCER-1:2026#drain-plug", od: Length = 30 mm per "ARC REDUCER-1:2026#drain-plug", thick: Length = 2.6 mm per "ARC REDUCER-1:2026#drain-plug") requires thread_d > 0 mm && thick > 0 mm, "positive drain gasket size"
std.mcad.fittings.OilDipstick(thread_d: Length = 12 mm per "ARC REDUCER-1:2026#oil-dipstick", pitch: Length = 1.5 mm per "ARC REDUCER-1:2026#oil-dipstick", stem_d: Length = 6 mm per "ARC REDUCER-1:2026#oil-dipstick", tip_len: Length = 15.6 mm per "ARC REDUCER-1:2026#oil-dipstick", gauge_len: Length = 22.5 mm per "ARC REDUCER-1:2026#oil-dipstick", top_len: Length = 74.8 mm per "ARC REDUCER-1:2026#oil-dipstick", neck_len: Length = 11.0 mm per "ARC REDUCER-1:2026#oil-dipstick", washer_d: Length = 18 mm per "ARC REDUCER-1:2026#oil-dipstick", washer_t: Length = 1.2 mm per "ARC REDUCER-1:2026#oil-dipstick", knob_d: Length = 18 mm per "ARC REDUCER-1:2026#oil-dipstick", knob_len: Length = 6 mm per "ARC REDUCER-1:2026#oil-dipstick") requires stem_d > 0 mm && thread_d > stem_d && neck_len > 0 mm, "valid dipstick stem and threaded neck"
std.mcad.fittings.OilSightGlass(kind: OilSightGlassKind = .Flat per "GOST 12851:1967#4", aperture_d: Length = 32 mm per "GOST 12851:1967#4", body_t: Length = 8 mm per "GOST 12851:1967#4", flange_len: Length = 12 mm per "GOST 12851:1967#4", bolt_count: Count = 4 per "GOST 12851:1967#4") requires aperture_d >= 12 mm && aperture_d <= 80 mm && body_t > 0 mm && flange_len > 0 mm, "valid sight glass envelope"
std.mcad.fittings.InspectionCover(opening_w: Length = 100 mm per "ARC REDUCER-1:2026#inspection-cover", opening_h: Length = 120 mm per "ARC REDUCER-1:2026#inspection-cover", margin_x: Length = 18 mm per "ARC REDUCER-1:2026#inspection-cover", margin_y: Length = 15 mm per "ARC REDUCER-1:2026#inspection-cover", thick: Length = 5.7 mm per "ARC REDUCER-1:2026#inspection-cover", corner_r: Length = 6 mm per "ARC REDUCER-1:2026#inspection-cover", bolt_hole_d: Length = 9 mm per "ISO 273:1979#4", bolt_edge_x: Length = 8 mm per "ARC REDUCER-1:2026#inspection-cover", bolt_edge_y: Length = 11.5 mm per "ARC REDUCER-1:2026#inspection-cover") requires opening_w > 0 mm && opening_h > 0 mm && thick > 0 mm, "positive inspection cover dimensions" requires margin_x > 0 mm && margin_y > 0 mm && corner_r >= 0 mm, "positive inspection cover margins"
std.mcad.fittings.InspectionGasket(opening_w: Length = 100 mm per "ARC REDUCER-1:2026#inspection-cover", opening_h: Length = 120 mm per "ARC REDUCER-1:2026#inspection-cover", margin_x: Length = 18 mm per "ARC REDUCER-1:2026#inspection-cover", margin_y: Length = 15 mm per "ARC REDUCER-1:2026#inspection-cover", thick: Length = 1.5 mm per "ARC REDUCER-1:2026#inspection-cover", bolt_hole_d: Length = 9 mm per "ISO 273:1979#4", bolt_edge_x: Length = 8 mm per "ARC REDUCER-1:2026#inspection-cover", bolt_edge_y: Length = 11.5 mm per "ARC REDUCER-1:2026#inspection-cover") requires opening_w > 0 mm && opening_h > 0 mm && thick > 0 mm, "positive inspection gasket dimensions"
std.mcad.fittings.GreaseNipple(size: GreaseNippleSize = .M10x1 per "DIN 71412:2005#4", head_d: Length = 6.7 mm per "DIN 71412:2005#4", check_ball_d: Length = 2.5 mm per "DIN 71412:2005#4") requires head_d > 0 mm && check_ball_d > 0 mm, "positive grease nipple ball and head"
std.mcad.fittings.OilFlingerRing(shaft_d: Length = 40 mm @ H7/k6 per "ISO 286-2:2010#Table-1", outer_d: Length = 64 mm given "splash ring outer diameter", width: Length = 6 mm given "flinger axial width", wall_t: Length = 3 mm given "radial ring thickness", omega: AngularVelocity = 1500 rpm given "shaft speed") requires shaft_d > 0 mm && outer_d > shaft_d && width > 0 mm && wall_t > 0 mm, "valid oil flinger dimensions"
std.mcad.fittings.sight_glass_od_exceeds_aperture(d: Length in 12 mm..80 mm) per "GOST 12851:1967#4"
std.mcad.fittings.dipstick_stem_positive_sum(tip: Length in 10 mm..30 mm, gauge: Length in 15 mm..40 mm, top: Length in 40 mm..100 mm)
std.mcad.hardware.EyeboltSize {M8, M10, M12, M16, M20, M24, M30, M36}
std.mcad.hardware.BearingCoverKind {Closed, Open}
std.mcad.hardware.ShaftEndPlateKind {SingleScrew, DoubleScrew, LockWire}
std.mcad.hardware.BearingCapSeat
std.mcad.hardware.eyebolt_thread_d(size: EyeboltSize) -> Length
std.mcad.hardware.eyebolt_ring_od(size: EyeboltSize) -> Length
std.mcad.hardware.eyebolt_ring_id(size: EyeboltSize) -> Length
std.mcad.hardware.eyebolt_wll_axial(size: EyeboltSize) -> Force
std.mcad.hardware.eyebolt_collar_d(size: EyeboltSize) -> Length
std.mcad.hardware.cap_bolt_d(bearing_od: Length) -> Length
std.mcad.hardware.cap_bolt_count(bearing_od: Length) -> Count
std.mcad.hardware.cap_bolt_pcd(bearing_od: Length) -> Length
std.mcad.hardware.cap_flange_od(bearing_od: Length) -> Length
std.mcad.hardware.LiftingEyebolt(size: EyeboltSize = .M12 per "DIN 580:2010#4", thread_len: Length = 20.5 mm per "DIN 580:2010#4", load_force: Force = 2.5 kN given "axial hoist load", safety_factor: Ratio = 1.0 given "additional rigging factor", sling_angle: Angle = 0 deg given "angle from vertical axis") requires thread_len > 0 mm && load_force >= 0 kN && safety_factor >= 1.0, "valid eyebolt load inputs" requires sling_angle >= 0 deg && sling_angle <= 45 deg, "DIN 580 limits sling angle to 45 degrees"
std.mcad.hardware.BearingCap(kind: BearingCoverKind = .Open per "ARC REDUCER-1:2026#cover-fasteners", bearing_od: Length = 80 mm @ H7 per "ISO 286-2:2010#Table-1", shaft_d: Length = 35 mm given "shaft diameter passing through open cap", flange_t: Length = 10 mm per "ARC REDUCER-1:2026#cover-fasteners", pilot_len: Length = 8 mm per "ARC REDUCER-1:2026#cover-fasteners", wall_t: Length = 7 mm per "ARC REDUCER-1:2026#cover-fasteners", seal_od: Length = 55 mm per "DIN 3760:1976#4") requires bearing_od >= 30 mm && flange_t > 0 mm && pilot_len > 0 mm && wall_t > 0 mm, "positive bearing cap dimensions"
std.mcad.hardware.BearingSleeve(bearing_od: Length = 80 mm @ H7 per "ISO 286-2:2010#Table-1", sleeve_od: Length = 100 mm @ h6 per "ISO 286-2:2010#Table-1", flange_od: Length = 136 mm per "ARC REDUCER-1:2026#bearing-sleeve", sleeve_len: Length = 52 mm given "bearing cartridge axial length", flange_t: Length = 12 mm per "ARC REDUCER-1:2026#bearing-sleeve", bolt_count: Count = 6 per "ARC REDUCER-1:2026#bearing-sleeve") requires bearing_od > 0 mm && sleeve_len > flange_t && flange_t > 0 mm && bolt_count >= 4, "valid bearing sleeve envelope"
std.mcad.hardware.ShaftEndPlate(kind: ShaftEndPlateKind = .DoubleScrew per "TCVN 1890:1976#4", shaft_d: Length = 40 mm @ h6 per "ISO 286-2:2010#Table-1", plate_od: Length = 54 mm per "TCVN 1890:1976#4", plate_t: Length = 6 mm per "TCVN 1890:1976#4", screw_d: Length = 8 mm per "ISO 4017:2022#4", axial_load: Force = 2.0 kN given "axial retention load", allow_bearing: Stress = 120 MPa given "plate bearing stress limit") requires shaft_d >= 12 mm && plate_od > shaft_d && plate_t > 0 mm && screw_d > 0 mm && axial_load >= 0 kN, "valid shaft end plate geometry"
std.mcad.hardware.eyebolt_wll_monotonic_m12_m24() per "DIN 580:2010#4"
std.mcad.hardware.bearing_cap_pcd_inside_flange(d: Length in 30 mm..250 mm)
std.mcad.material.EngineeringMaterial(name: Text, youngs_modulus: Pressure, poisson: Ratio, yield_strength: Pressure, density: Density, friction: Ratio = 0.2)
std.mcad.material.shear_modulus(e: Pressure, nu: Ratio) -> Pressure
std.mcad.material.bulk_modulus(e: Pressure, nu: Ratio) -> Pressure
std.mcad.material.yield_allowable(yield_strength: Pressure, factor: Ratio) -> Pressure
std.mcad.material.al_7075_t6() -> EngineeringMaterial
std.mcad.material.steel_c45() -> EngineeringMaterial
std.mcad.material.stainless_316l() -> EngineeringMaterial
std.mcad.material.cast_iron_gx15() -> EngineeringMaterial
std.mcad.material.bronze_cusn10p() -> EngineeringMaterial
std.mcad.material.ti_6al_4v() -> EngineeringMaterial
std.mcad.material.mjf_pa12() -> EngineeringMaterial
std.mcad.material.tpu_95a() -> EngineeringMaterial
std.mcad.material.rubber_nbr() -> EngineeringMaterial
std.mcad.mechanisms.GrashofClass {CrankRocker, DoubleCrank, DoubleRocker, ChangePoint, NonGrashof}
std.mcad.mechanisms.FrictionPadModel {UniformWear, UniformPressure}
std.mcad.mechanisms.CamMotionProfile {Harmonic, Cycloidal, Parabolic}
std.mcad.mechanisms.linkage_closes(g: Length, a: Length, b: Length, c: Length) -> Bool
std.mcad.mechanisms.is_grashof(g: Length, a: Length, b: Length, c: Length) -> Bool
std.mcad.mechanisms.classify_four_bar(ground: Length, crank: Length, coupler: Length, rocker: Length) -> GrashofClass
std.mcad.mechanisms.FourBarLinkage(ground: Length = 120 mm, crank: Length = 40 mm, coupler: Length = 100 mm, rocker: Length = 80 mm)
std.mcad.mechanisms.brake_effective_radius(r_in: Length, r_out: Length, model: FrictionPadModel) -> Length
std.mcad.mechanisms.disk_brake_torque(mu: Ratio, f_n: Force, r_eff: Length) -> Torque
std.mcad.mechanisms.rotational_stopping_energy(inertia: Inertia, omega: AngularVelocity) -> Energy
std.mcad.mechanisms.disk_brake_stopping_time(inertia: Inertia, omega: AngularVelocity, torque: Torque) -> Time
std.mcad.mechanisms.DiskBrake(model: FrictionPadModel = .UniformWear, r_inner: Length = 100 mm, r_outer: Length = 150 mm, clamp_force: Force = 5000 N, mu: Ratio = 0.4, inertia: Inertia = 0.5 kg * m2, omega_init: AngularVelocity = 100 rad/s, max_stop_energy: Energy = 5000 J, max_stop_time: Time = 0.5 s) requires r_inner > 0 mm && r_outer > r_inner && clamp_force >= 0 N && mu > 0 && mu <= 1 && inertia > 0 kg * m2 && omega_init >= 0 rad/s && max_stop_energy > 0 J && max_stop_time > 0 s, "valid brake"
std.mcad.mechanisms.cam_max_pressure_angle(profile: CamMotionProfile, lift: Length, base_r: Length, roller_r: Length, rise_ang: Angle) -> Angle
std.mcad.mechanisms.cam_pressure_angle_ok(alpha: Angle) -> Bool
std.mcad.mechanisms.cam_peak_follower_velocity(profile: CamMotionProfile, lift: Length, rise_ang: Angle, omega: AngularVelocity) -> Velocity
std.mcad.mechanisms.CamFollower(profile: CamMotionProfile = .Harmonic, lift: Length = 20 mm, base_radius: Length = 45 mm, roller_radius: Length = 10 mm, rise_angle: Angle = 90 deg, omega: AngularVelocity = 600 rpm) requires lift > 0 mm && base_radius > 0 mm && roller_radius >= 0 mm && rise_angle > 0 deg && rise_angle < 360 deg && omega >= 0 rpm, "valid cam"
std.mcad.mesh.MeshTopology {SurfaceTri, VolumeTet, VolumeHex}
std.mcad.mesh.MeshPolicy(topology: MeshTopology = .SurfaceTri, max_aspect: Ratio = 10, min_jacobian: Ratio = 0.05, require_watertight: Bool = true, require_manifold: Bool = true, alternating_diagonals: Bool = true)
std.mcad.mesh.euler_characteristic(verts: Count, edges: Count, faces: Count) -> Ratio
std.mcad.mesh.closed_manifold_ok(boundary_edges: Count, non_manifold_edges: Count, inverted_elements: Count) -> Bool
std.mcad.mesh.grid_triangle_count(nx: Count, ny: Count) -> Count
std.mcad.mesh.grid_vertex_count(nx: Count, ny: Count) -> Count
std.mcad.seals.seal.SealElastomer {NBR, FKM, HNBR, PTFE}
std.mcad.seals.seal.ORingSection {CS1_78, CS2_62, CS3_53, CS5_33, CS6_99}
std.mcad.seals.seal.ORingService {Static, Dynamic}
std.mcad.seals.seal.SealInterface
std.mcad.seals.seal.ORingGland
std.mcad.seals.seal.lip_seal_max_velocity(mat: SealElastomer) -> Velocity
std.mcad.seals.seal.lip_seal_min_temp(mat: SealElastomer) -> Temperature
std.mcad.seals.seal.lip_seal_max_temp(mat: SealElastomer) -> Temperature
std.mcad.seals.seal.lip_seal_rubbing_velocity(shaft_d: Length, omega: AngularVelocity) -> Velocity
std.mcad.seals.seal.lip_seal_radial_section(shaft_d: Length, housing_d: Length) -> Length
std.mcad.seals.seal.lip_seal_garter_spring_radius(shaft_d: Length, housing_d: Length) -> Length
std.mcad.seals.seal.lip_seal_standard_width(shaft_d: Length) -> Length
std.mcad.seals.seal.oring_section_dia(cs: ORingSection) -> Length
std.mcad.seals.seal.oring_squeeze(cs_dia: Length, gland_depth: Length) -> Ratio
std.mcad.seals.seal.oring_gland_fill(cs_dia: Length, gland_depth: Length, gland_width: Length) -> Ratio
std.mcad.seals.seal.oring_stretch(ring_id: Length, groove_dia: Length) -> Ratio
std.mcad.seals.seal.LipSeal(material: SealElastomer = .NBR given "lip elastomer compound", shaft_d: Length = 45 mm @ h11 per "ISO 6194-1:2007#5", housing_d: Length = 65 mm @ H8 per "ISO 6194-1:2007#5", width: Length = 8 mm per "DIN 3760:1976#4", omega: AngularVelocity = 1500 rpm given "shaft operating speed", oil_temp: Temperature = 80 degC given "sump oil operating temperature", shaft_ra: Length = 0.4 um per "ISO 6194-1:2007#6") requires shaft_d >= 6 mm && housing_d > shaft_d, "valid rotary seal diameters" requires width >= 5 mm, "minimum axial lip seal width"
std.mcad.seals.seal.ORing(cs: ORingSection = .CS3_53 per "ISO 3601-1:2012#4", service: ORingService = .Static per "ISO 3601-2:2012#6", ring_id: Length = 40.87 mm per "ISO 3601-1:2012#4", groove_dia: Length = 42.0 mm given "piston or gland root diameter", gland_depth: Length = 2.8 mm per "ISO 3601-2:2012#6", gland_width: Length = 4.6 mm per "ISO 3601-2:2012#6") requires ring_id > 0 mm && groove_dia >= ring_id, "groove diameter must seat O-ring without buckling"
std.mcad.seals.seal.fkm_velocity_exceeds_nbr()
std.mcad.seals.seal.lip_velocity_scales_with_speed(d: Length in 20 mm..120 mm, w: AngularVelocity in 100 rpm..2000 rpm)
std.mcad.seals.seal.oring_squeeze_increases_as_gland_shallows(depth: Length in 2.5 mm..3.2 mm)
std.mcad.shape.Outline = List<List<Length>>
std.mcad.shape.hex(across: Length) -> Outline
std.mcad.shape.cylinder(d: Length, length: Length, start_chamfer: Length = 0 mm, end_chamfer: Length = 0 mm, start_round: Length = 0 mm, end_round: Length = 0 mm, start_fillet: Length = 0 mm, end_fillet: Length = 0 mm, view: Text = "", cad: Cad = Cad {}) requires d > 0 mm && length > 0 mm, "a cylinder needs a size"
std.mcad.shape.tube(d: Length, bore: Length, length: Length, start_chamfer: Length = 0 mm, end_chamfer: Length = 0 mm, start_mouth: Length = 0 mm, end_mouth: Length = 0 mm, start_round: Length = 0 mm, end_round: Length = 0 mm, view: Text = "", cad: Cad = Cad {}, mesh: Teeth = Teeth {}) requires d > bore && bore > 0 mm && length > 0 mm, "a tube needs a wall and a length"
std.mcad.shape.cone(d: Length, d_end: Length, length: Length, view: Text = "", cad: Cad = Cad {}) requires d >= 0 mm && d_end >= 0 mm && length > 0 mm, "a cone needs a size"
std.mcad.shape.block(length: Length, width: Length, height: Length, round: Length = 0 mm, chamfer: Length = 0 mm, corners: List<Text> = [], start_round: Length = 0 mm, end_round: Length = 0 mm, start_chamfer: Length = 0 mm, end_chamfer: Length = 0 mm, draft: Angle = 0 deg, pull: Text = "", cad: Cad = Cad {}) requires length > 0 mm && width > 0 mm && height > 0 mm, "a block needs a size"
std.mcad.shape.extrude(outline: Outline, length: Length, start_round: Length = 0 mm, end_round: Length = 0 mm, start_chamfer: Length = 0 mm, end_chamfer: Length = 0 mm, draft: Angle = 0 deg, pull: Text = "", view: Text = "", along: Text = "", cad: Cad = Cad {}) requires length > 0 mm, "an extrusion needs a length"
std.mcad.shape.revolve(outline: Outline, sweep: Angle = 360 deg, view: Text = "", along: Text = "", cad: Cad = Cad {}) requires sweep > 0 deg && sweep <= 360 deg, "a revolve sweep must be in (0, 360] deg"
std.mcad.shape.sweep(path: Outline, d: Length, bore: Length = 0 mm, bend: Length = 0 mm, cad: Cad = Cad {}) requires d > 0 mm && bore >= 0 mm && bore < d && bend >= 0 mm, "a sweep needs a positive outside diameter and bore < d"
std.mcad.shape.fillet(r: Length, edges: List<Text>) requires r > 0 mm, "a fillet needs a radius"
std.mcad.shape.chamfer(size: Length, edges: List<Text>) requires size > 0 mm, "a chamfer needs a size"
std.mcad.shape.Teeth(section: Outline = [], count: Count = 0, twist: Angle = 0 deg)
std.mcad.shape.Arc(at: List<Length> = [], r: Length = 0 mm, from: List<Length> = [], to: List<Length> = [], hollow: Bool = false, round: Length = 0 mm)
std.mcad.shape.involute(module: Length, teeth: Count, shift: Ratio = 0, helix: Angle = 0 deg, cone: Angle = 0 deg) requires module > 0 mm && teeth >= 6, "an involute tooth needs a module and at least six teeth" requires cone >= 0 deg && cone < 90 deg && (helix == 0 deg || cone == 0 deg), "an involute cone angle must be in [0, 90) deg and cannot combine with helix"
std.mcad.tolerance.ToleranceBand(nominal: Length, plus: Length = 0.1 mm, minus: Length = 0.1 mm)
std.mcad.tolerance.worst_case_margin(nominal_gap: Length, total_half_tol: Length) -> Length
std.mcad.tolerance.rss_half_band_2(t1: Length, t2: Length) -> Length
std.mcad.tolerance.rss_half_band_3(t1: Length, t2: Length, t3: Length) -> Length
std.mcad.tolerance.min_clearance(hole_min: Length, shaft_max: Length) -> Length
std.mcad.tolerance.max_clearance(hole_max: Length, shaft_min: Length) -> Length
std.norms.asme.asme.GdtSymbol {Position, Concentricity, Flatness, Perpendicularity, Cylindricity, TotalRunout}
std.norms.asme.asme.AsmePrinciple {EnvelopeRule1, IndependencyI}
std.norms.asme.asme.AsmeModifier {Rfs, Mmc, Lmc, Projected}
std.norms.asme.asme.asme_y14_5_2018: NormStandard
std.norms.asme.asme.asme_bpvc_viii_1: NormStandard
std.norms.asme.asme.AsmeDrawing: DrawingCode
std.norms.asme.asme.Iso1101ToAsmeY145: StandardBridge
std.norms.asme.asme.asme_default_principle() -> AsmePrinciple
std.norms.asme.asme.asme_true_position_virtual_condition(mmc_hole: Length, pos_tol: Length) -> Length
std.norms.asme.asme.bridge_iso1101_to_asme_y145(has_envelope_e: Bool) -> AsmePrinciple
std.norms.asme.asme.bridge_iso_modifier_tag(has_envelope_e: Bool) -> Text
std.norms.asme.asme.ug27_shell_thickness(pressure: Pressure, inner_radius: Length, allowable_stress: Stress, joint_eff: Ratio) -> Length
std.norms.asme.asme.max_allowable_working_pressure(wall: Length, inner_radius: Length, allowable_stress: Stress, joint_eff: Ratio) -> Pressure
std.norms.asme.asme.bpvc_shell_wall_adequate(actual_wall: Length, pressure: Pressure, inner_radius: Length, allowable_stress: Stress, joint_eff: Ratio) per asme_bpvc_viii_1.clause("UG-27")
std.norms.asme.asme.gdt_position_tolerance(pos_tol: Length) per "ASME Y14.5-2018#5.3"
std.norms.asme.asme.datum_flatness(flat: Length) per asme_y14_5_2018.clause("8.4.2")
std.norms.asme.asme.asme_rule1_bridge_explicit(principle: AsmePrinciple) per asme_y14_5_2018.clause("5.8.1")
std.norms.asme.asme.PressureVesselSpec per "ASME BPVC-VIII-1:2023#UG-27"
std.norms.asme.bpvc_viii.WeldJointRadiography {FullRt, SpotRt, NoRt}
std.norms.asme.bpvc_viii.HeadGeometry {Hemispherical, Ellipsoidal2To1, Torispherical}
std.norms.asme.bpvc_viii.asme_bpvc_viii_1_2023: NormStandard
std.norms.asme.bpvc_viii.uw12_joint_efficiency(rt: WeldJointRadiography) -> Ratio
std.norms.asme.bpvc_viii.ug27_cyl_shell_thickness_ca(pressure: Pressure, inner_radius: Length, allowable_stress: Stress, joint_eff: Ratio, corrosion_allowance: Length) -> Length
std.norms.asme.bpvc_viii.ug27_cyl_longitudinal_thickness_ca(pressure: Pressure, inner_radius: Length, allowable_stress: Stress, joint_eff: Ratio, corrosion_allowance: Length) -> Length
std.norms.asme.bpvc_viii.ug27_cyl_shell_mawp_ca(actual_wall: Length, inner_radius: Length, allowable_stress: Stress, joint_eff: Ratio, corrosion_allowance: Length) -> Pressure
std.norms.asme.bpvc_viii.ug27_spherical_shell_thickness(pressure: Pressure, inner_radius: Length, allowable_stress: Stress, joint_eff: Ratio, corrosion_allowance: Length) -> Length
std.norms.asme.bpvc_viii.ug27_spherical_mawp(actual_wall: Length, inner_radius: Length, allowable_stress: Stress, joint_eff: Ratio, corrosion_allowance: Length) -> Pressure
std.norms.asme.bpvc_viii.ug32_ellipsoidal_2to1_thickness(pressure: Pressure, inner_dia: Length, allowable_stress: Stress, joint_eff: Ratio, corrosion_allowance: Length) -> Length
std.norms.asme.bpvc_viii.ug32_ellipsoidal_2to1_mawp(actual_wall: Length, inner_dia: Length, allowable_stress: Stress, joint_eff: Ratio, corrosion_allowance: Length) -> Pressure
std.norms.asme.bpvc_viii.ug32_head_thickness(kind: HeadGeometry, pressure: Pressure, inner_dia: Length, allowable_stress: Stress, joint_eff: Ratio, corrosion_allowance: Length) -> Length
std.norms.asme.bpvc_viii.ug99_hydrostatic_min_pressure(mawp: Pressure) -> Pressure
std.norms.asme.bpvc_viii.ug99_hydrostatic_test_pressure(mawp: Pressure, stress_ratio_test_to_design: Ratio) -> Pressure
std.norms.asme.bpvc_viii.ug100_pneumatic_test_pressure(mawp: Pressure, stress_ratio_test_to_design: Ratio) -> Pressure
std.norms.asme.bpvc_viii.ug27_cyl_wall_adequate_ca(actual_wall: Length, pressure: Pressure, inner_radius: Length, allowable_stress: Stress, joint_eff: Ratio, corrosion_allowance: Length) per "ASME BPVC-VIII-1:2023#UG-27"
std.norms.asme.bpvc_viii.ug27_thin_wall_validity(pressure: Pressure, allowable_stress: Stress, joint_eff: Ratio) per asme_bpvc_viii_1_2023.clause("UG-27")
std.norms.asme.bpvc_viii.ug32_hemi_head_adequate(actual_wall: Length, pressure: Pressure, inner_dia: Length, allowable_stress: Stress, joint_eff: Ratio, corrosion_allowance: Length) per "ASME BPVC-VIII-1:2023#UG-32"
std.norms.asme.bpvc_viii.ug32_ellipsoidal_head_adequate(actual_wall: Length, pressure: Pressure, inner_dia: Length, allowable_stress: Stress, joint_eff: Ratio, corrosion_allowance: Length) per asme_bpvc_viii_1_2023.clause("UG-32")
std.norms.asme.bpvc_viii.uw12_efficiency_discrete(rt: WeldJointRadiography) per "ASME BPVC-VIII-1:2023#UW-12"
std.norms.asme.bpvc_viii.ug99_hydro_test_minimum(test_pressure: Pressure, mawp: Pressure) per "ASME BPVC-VIII-1:2023#UG-99"
std.norms.asme.bpvc_viii.ug99_exceeds_mawp(mawp: Pressure in 100 kPa..40 MPa) per "ASME BPVC-VIII-1:2023#UG-99"
std.norms.asme.bpvc_viii.ug27_sphere_thinner_than_cylinder(p: Pressure in 0.5 MPa..5 MPa, r: Length in 100 mm..2000 mm, s: Stress in 100 MPa..200 MPa) per "ASME BPVC-VIII-1:2023#UG-27"
std.norms.asme.bpvc_viii.BpvcViiiVesselSpec per "ASME BPVC-VIII-1:2023#UG-27"
std.norms.asme.bridges.BridgeDirection {AsmeToIso, IsoToAsme}
std.norms.asme.bridges.RobotSafetyPart {Part1Robot, Part2System}
std.norms.asme.bridges.GearRatingMethod {Bending, ContactPitting}
std.norms.asme.bridges.GearDeltaFlag {GeometryFactorDelta, DynamicFactorDelta, LoadDistributionDelta, MaterialSNDelta}
std.norms.asme.bridges.ansi_ria_r15_06_2012: NormStandard
std.norms.asme.bridges.agma_2001_d04_2004: NormStandard
std.norms.asme.bridges.AsmeY145ToIso1101: StandardBridge
std.norms.asme.bridges.AnsiRiaR1506ToIso10218: StandardBridge
std.norms.asme.bridges.AsmeB41ToIso286: StandardBridge
std.norms.asme.bridges.Agma2001ToIso6336: StandardBridge
std.norms.asme.bridges.y145_to_iso8015_modifier_tag(has_rule1_envelope: Bool, has_independency_i: Bool) -> Text
std.norms.asme.bridges.y145_to_iso1101_is_lossless(has_explicit_i: Bool) -> Bool
std.norms.asme.bridges.r1506_equivalent_iso_clause(safety_part: RobotSafetyPart) -> Text
std.norms.asme.bridges.r1506_stopping_distance_margin(max_stopping_distance: Length, minimum_safe_distance: Length) -> Length
std.norms.asme.bridges.b41_inch_to_iso_nominal_mm(nominal_in: Ratio) -> Length
std.norms.asme.bridges.b41_to_iso286_approx_fit_label(fit_code: Text) -> Text
std.norms.asme.bridges.agma_dynamic_factor_kv(pitch_line_velocity: Velocity, quality_qv: Ratio) -> Ratio
std.norms.asme.bridges.agma_to_iso6336_kv_delta(agma_kv: Ratio, iso_kv: Ratio) -> Ratio
std.norms.asme.bridges.agma_geometry_factor_note(method: GearRatingMethod) -> Text
std.norms.asme.bridges.bridge_y145_iso_envelope_explicit(has_rule1: Bool, has_i: Bool) per "ASME Y14.5-2018#5.8.1"
std.norms.asme.bridges.bridge_r1506_iso10218_harmonized(max_stopping_distance: Length, minimum_safe_distance: Length) per "ANSI/RIA R15.06:2012#5.1"
std.norms.asme.bridges.bridge_b41_iso286_mm_positive(nominal_in: Ratio) per "ASME B4.1:1967-R2020#Table-1"
std.norms.asme.bridges.bridge_agma_kv_ge_unity(pitch_line_velocity: Velocity, quality_qv: Ratio) per agma_2001_d04_2004.clause("10")
std.norms.asme.bridges.bridge_r1506_margin_non_negative(stop_d: Length in 0.1 m..1.0 m, extra: Length in 0 m..2.0 m) per "ANSI/RIA R15.06:2012#5.1"
std.norms.asme.bridges.AsmeIsoBridgeSpec per "ANSI/RIA R15.06:2012#5.1"
std.norms.asme.fits_b4.B41FitFamily {RunningClearance, LocationalClearance, LocationalTransition, LocationalInterference, ForceShrink}
std.norms.asme.fits_b4.B41FitClass {Rc1, Rc2, Rc3, Rc4, Rc5, Rc6, Rc7, Rc8, Rc9, Lc1, Lc2, Lc3, Lc4, Lc5, Lc6, Lc7, Lc8, Lc9, Lc10, Lc11, Lt1, Lt2, Lt3, Lt4, Lt5, Lt6, Ln1, Ln2, Ln3, Fn1, Fn2, Fn3, Fn4, Fn5}
std.norms.asme.fits_b4.asme_b4_1_1967: NormStandard
std.norms.asme.fits_b4.b41_mil_to_mm(mils: Ratio) -> Length
std.norms.asme.fits_b4.b41_size_scale(nominal: Length) -> Ratio
std.norms.asme.fits_b4.b41_fit_family(fit: B41FitClass) -> B41FitFamily
std.norms.asme.fits_b4.b41_fit_category(fit: B41FitClass) -> FitCategory
std.norms.asme.fits_b4.b41_min_clearance(nominal: Length, fit: B41FitClass) -> Length
std.norms.asme.fits_b4.b41_max_clearance(nominal: Length, fit: B41FitClass) -> Length
std.norms.asme.fits_b4.b41_max_interference(nominal: Length, fit: B41FitClass) -> Length
std.norms.asme.fits_b4.b41_actual_min_clearance(hole_min: Length, shaft_max: Length) -> Length
std.norms.asme.fits_b4.b41_actual_max_clearance(hole_max: Length, shaft_min: Length) -> Length
std.norms.asme.fits_b4.b41_is_within_fit(nominal: Length, fit: B41FitClass, hole_min: Length, hole_max: Length, shaft_min: Length, shaft_max: Length) -> Bool
std.norms.asme.fits_b4.b41_clearance_ordered(nominal: Length, fit: B41FitClass) per "ASME B4.1:1967-R2020#Table-1"
std.norms.asme.fits_b4.b41_rc4_positive_clearance(nominal: Length) per asme_b4_1_1967.clause("Table-1")
std.norms.asme.fits_b4.b41_lc1_non_negative_clearance(nominal: Length) per "ASME B4.1:1967-R2020#Table-2"
std.norms.asme.fits_b4.b41_lt3_is_transition(nominal: Length) per "ASME B4.1:1967-R2020#Table-3"
std.norms.asme.fits_b4.b41_ln2_is_interference(nominal: Length) per "ASME B4.1:1967-R2020#Table-4"
std.norms.asme.fits_b4.b41_fn5_is_interference(nominal: Length) per "ASME B4.1:1967-R2020#Table-5"
std.norms.asme.fits_b4.b41_max_ge_min_rc4(nominal: Length in 1 mm..120 mm) per "ASME B4.1:1967-R2020#Table-1"
std.norms.asme.fits_b4.b41_fn5_interference_negative(nominal: Length in 1 mm..120 mm) per "ASME B4.1:1967-R2020#Table-5"
std.norms.asme.fits_b4.AsmeB41FitSpec per "ASME B4.1:1967-R2020#Table-1"
std.norms.asme.piping_b31.B31MaterialGroup {FerriticSteel, AusteniticSteel, OtherDuctile, CastIron}
std.norms.asme.piping_b31.B31WeldType {Seamless, EfwDouble100Rt, EfwSpotRt, EfwNoRt, Erw}
std.norms.asme.piping_b31.FlangeClassB165 {Class150, Class300, Class600, Class900, Class1500}
std.norms.asme.piping_b31.FlangeMaterialB165 {CarbonSteelA105, Stainless316}
std.norms.asme.piping_b31.asme_b31_3_2022: NormStandard
std.norms.asme.piping_b31.asme_b16_5_2020: NormStandard
std.norms.asme.piping_b31.b31_y_coefficient(mat: B31MaterialGroup, temp_c: Ratio) -> Ratio
std.norms.asme.piping_b31.b31_weld_quality_e(weld: B31WeldType) -> Ratio
std.norms.asme.piping_b31.b31_pressure_design_thickness(p: Pressure, od: Length, s: Stress, e: Ratio, w: Ratio, y: Ratio) -> Length
std.norms.asme.piping_b31.b31_min_required_thickness(t_press: Length, corrosion_allow: Length, mech_allow: Length) -> Length
std.norms.asme.piping_b31.b31_nominal_wall_seamless(t_min: Length) -> Length
std.norms.asme.piping_b31.b31_nominal_wall_with_tol(t_min: Length, mill_tol: Ratio) -> Length
std.norms.asme.piping_b31.b31_mawp_from_nominal(t_nom: Length, ca: Length, mill_tol: Ratio, od: Length, s: Stress, e: Ratio, w: Ratio, y: Ratio) -> Pressure
std.norms.asme.piping_b31.b31_cycle_factor_f(cycles: Ratio) -> Ratio
std.norms.asme.piping_b31.b31_allowable_expansion_stress(f: Ratio, sc: Stress, sh: Stress) -> Stress
std.norms.asme.piping_b31.b31_allowable_expansion_liberal(f: Ratio, sc: Stress, sh: Stress, sl: Stress) -> Stress
std.norms.asme.piping_b31.b31_hydro_test_pressure(p_design: Pressure, st: Stress, s_design: Stress) -> Pressure
std.norms.asme.piping_b31.b165_class_number(cls: FlangeClassB165) -> Ratio
std.norms.asme.piping_b31.b165_ambient_rating(cls: FlangeClassB165, mat: FlangeMaterialB165) -> Pressure
std.norms.asme.piping_b31.b165_rating_200c(cls: FlangeClassB165, mat: FlangeMaterialB165) -> Pressure
std.norms.asme.piping_b31.b165_rating_300c(cls: FlangeClassB165, mat: FlangeMaterialB165) -> Pressure
std.norms.asme.piping_b31.b165_rating_400c(cls: FlangeClassB165, mat: FlangeMaterialB165) -> Pressure
std.norms.asme.piping_b31.b165_temp_rating(cls: FlangeClassB165, mat: FlangeMaterialB165, temp_c: Ratio) -> Pressure
std.norms.asme.piping_b31.b165_shell_test_pressure(cls: FlangeClassB165, mat: FlangeMaterialB165) -> Pressure
std.norms.asme.piping_b31.b165_min_bolt_circle(bore_d: Length, gasket_od: Length, bolt_d: Length) -> Length
std.norms.asme.piping_b31.b165_gasket_seating_load(gasket_mean_d: Length, eff_width_b: Length, seating_y: Stress) -> Force
std.norms.asme.piping_b31.b165_operating_bolt_load(p: Pressure, gasket_mean_d: Length, eff_width_b: Length, gasket_m: Ratio) -> Force
std.norms.asme.piping_b31.b31_nominal_wall_adequate(t_nom: Length, p: Pressure, od: Length, s: Stress, e: Ratio, w: Ratio, y: Ratio, ca: Length) per asme_b31_3_2022.clause("304.1.2")
std.norms.asme.piping_b31.b31_mill_tol_enforced(t_nom: Length, t_min: Length) per "ASME B31.3:2022#304.1.2"
std.norms.asme.piping_b31.b31_expansion_range_ok(se_calc: Stress, cycles: Ratio, sc: Stress, sh: Stress) per asme_b31_3_2022.clause("302.3.5")
std.norms.asme.piping_b31.b31_hydro_test_meets_min(p_test: Pressure, p_design: Pressure, st: Stress, s_design: Stress) per "ASME B31.3:2022#345.4.2"
std.norms.asme.piping_b31.b165_rating_adequate(op_p: Pressure, cls: FlangeClassB165, mat: FlangeMaterialB165, temp_c: Ratio) per asme_b16_5_2020.clause("Table-2-1.1")
std.norms.asme.piping_b31.b165_bolt_circle_clears_gasket(pcd: Length, bore_d: Length, gasket_od: Length, bolt_d: Length) per "ASME B16.5:2020#6.4"
std.norms.asme.piping_b31.b165_gasket_seated(bolt_force: Force, gasket_mean_d: Length, eff_width_b: Length, seating_y: Stress) per "ASME B16.5:2020#6.4"
std.norms.asme.piping_b31.b31_seamless_exceeds_min(t_min: Length in 1 mm..40 mm) per "ASME B31.3:2022#304.1.2"
std.norms.asme.piping_b31.b31_y_bounded(temp_c: Ratio in 0..650) per "ASME B31.3:2022#Table-304.1.1"
std.norms.asme.piping_b31.b165_temp_derates_a105(t_hot: Ratio in 201..400) per "ASME B16.5:2020#Table-2-1.1"
std.norms.asme.piping_b31.AsmeB313PipingSpec per "ASME B31.3:2022#304.1.2"
std.norms.asme.piping_b31.AsmeB165FlangeSpec per "ASME B16.5:2020#Table-2-1.1"
std.norms.asme.shafts_keys_b17.KeySizeB17 {K1_8, K3_16, K1_4, K5_16, K3_8, K1_2, K5_8, K3_4, K7_8, K1, K1_1_4, K1_1_2}
std.norms.asme.shafts_keys_b17.KeyProfile {Square, Rectangular}
std.norms.asme.shafts_keys_b17.SurfaceFinishB106 {Ground, MachinedColdDrawn, HotRolled, AsForged}
std.norms.asme.shafts_keys_b17.LoadTypeB106 {Bending, Axial, Torsion}
std.norms.asme.shafts_keys_b17.ReliabilityLevel {Pct50, Pct90, Pct95, Pct99, Pct99_9}
std.norms.asme.shafts_keys_b17.asme_b17_1_r2018: NormStandard
std.norms.asme.shafts_keys_b17.asme_b106_1m_1985: NormStandard
std.norms.asme.shafts_keys_b17.b17_in_to_mm(inches: Ratio) -> Length
std.norms.asme.shafts_keys_b17.b17_key_width_in(sz: KeySizeB17) -> Ratio
std.norms.asme.shafts_keys_b17.b17_rect_height_in(sz: KeySizeB17) -> Ratio
std.norms.asme.shafts_keys_b17.b17_max_shaft_dia_in(sz: KeySizeB17) -> Ratio
std.norms.asme.shafts_keys_b17.b17_key_width_mm(sz: KeySizeB17) -> Length
std.norms.asme.shafts_keys_b17.b17_key_height_mm(sz: KeySizeB17, prof: KeyProfile) -> Length
std.norms.asme.shafts_keys_b17.b17_max_shaft_dia_mm(sz: KeySizeB17) -> Length
std.norms.asme.shafts_keys_b17.b17_keyseat_depth_shaft(key_h: Length) -> Length
std.norms.asme.shafts_keys_b17.b17_keyseat_depth_hub(key_h: Length, clearance: Length) -> Length
std.norms.asme.shafts_keys_b17.b17_tangential_force(torque: Torque, shaft_d: Length) -> Force
std.norms.asme.shafts_keys_b17.b17_key_shear_stress(torque: Torque, shaft_d: Length, key_w: Length, key_l: Length) -> Stress
std.norms.asme.shafts_keys_b17.b17_key_crushing_stress(torque: Torque, shaft_d: Length, key_h: Length, key_l: Length) -> Stress
std.norms.asme.shafts_keys_b17.b17_min_key_len_shear(torque: Torque, shaft_d: Length, key_w: Length, allow_shear: Stress) -> Length
std.norms.asme.shafts_keys_b17.b17_min_key_len_crush(torque: Torque, shaft_d: Length, key_h: Length, allow_bear: Stress) -> Length
std.norms.asme.shafts_keys_b17.b106_ka_surface(finish: SurfaceFinishB106, sut: Stress) -> Ratio
std.norms.asme.shafts_keys_b17.b106_kb_size(dia: Length) -> Ratio
std.norms.asme.shafts_keys_b17.b106_kc_load(load: LoadTypeB106) -> Ratio
std.norms.asme.shafts_keys_b17.b106_kd_temperature(temp_c: Ratio) -> Ratio
std.norms.asme.shafts_keys_b17.b106_ke_reliability(reliability: ReliabilityLevel) -> Ratio
std.norms.asme.shafts_keys_b17.b106_base_endurance(sut: Stress) -> Stress
std.norms.asme.shafts_keys_b17.b106_corrected_endurance(se_prime: Stress, ka: Ratio, kb: Ratio, kc: Ratio, kd: Ratio, ke: Ratio) -> Stress
std.norms.asme.shafts_keys_b17.b106_goodman_sf(sigma_a: Stress, sigma_m: Stress, se: Stress, sut: Stress) -> Ratio
std.norms.asme.shafts_keys_b17.b106_soderberg_sf(sigma_a: Stress, sigma_m: Stress, se: Stress, sy: Stress) -> Ratio
std.norms.asme.shafts_keys_b17.b106_goodman_min_dia(m_alt: Torque, t_mean: Torque, kf: Ratio, kfs: Ratio, se: Stress, sut: Stress, sf: Ratio) -> Length
std.norms.asme.shafts_keys_b17.b106_critical_speed_ratio(op_speed: AngularVelocity, crit_speed: AngularVelocity) -> Ratio
std.norms.asme.shafts_keys_b17.b106_whirl_speed_ok(op_speed: AngularVelocity, crit_speed: AngularVelocity) -> Bool
std.norms.asme.shafts_keys_b17.b17_width_gt_rect_height(sz: KeySizeB17) per asme_b17_1_r2018.clause("Table-1")
std.norms.asme.shafts_keys_b17.b17_key_shear_adequate(torque: Torque, shaft_d: Length, key_w: Length, key_l: Length, allow_shear: Stress) per "ASME B17.1:1967-R2018#Table-1"
std.norms.asme.shafts_keys_b17.b17_key_crush_adequate(torque: Torque, shaft_d: Length, key_h: Length, key_l: Length, allow_bear: Stress) per "ASME B17.1:1967-R2018#Table-1"
std.norms.asme.shafts_keys_b17.b17_key_len_meets_min(key_l: Length, torque: Torque, shaft_d: Length, key_w: Length, key_h: Length, allow_shear: Stress, allow_bear: Stress) per asme_b17_1_r2018.clause("Table-1")
std.norms.asme.shafts_keys_b17.b106_goodman_adequate(sigma_a: Stress, sigma_m: Stress, se: Stress, sut: Stress, sf_min: Ratio) per asme_b106_1m_1985.clause("3.2")
std.norms.asme.shafts_keys_b17.b106_soderberg_adequate(sigma_a: Stress, sigma_m: Stress, se: Stress, sy: Stress, sf_min: Ratio) per "ASME B106.1M:1985#3.2"
std.norms.asme.shafts_keys_b17.b106_whirl_margin_safe(op_speed: AngularVelocity, crit_speed: AngularVelocity) per "ASME B106.1M:1985#4.1"
std.norms.asme.shafts_keys_b17.b17_square_ge_rect_key_height(sz_w: Ratio in 0.125..1.5) per "ASME B17.1:1967-R2018#Table-1"
std.norms.asme.shafts_keys_b17.b106_soderberg_conservative(sa: Stress in 10 MPa..150 MPa, sm: Stress in 10 MPa..150 MPa, se: Stress in 150 MPa..350 MPa, sy: Stress in 300 MPa..600 MPa) per "ASME B106.1M:1985#3.2"
std.norms.asme.shafts_keys_b17.b106_marin_reduces_endurance(sut: Stress in 400 MPa..1200 MPa, d: Length in 12 mm..120 mm) per "ASME B106.1M:1985#3.1"
std.norms.asme.shafts_keys_b17.AsmeB17KeySpec per "ASME B17.1:1967-R2018#Table-1"
std.norms.asme.shafts_keys_b17.AsmeB106ShaftFatigueSpec per "ASME B106.1M:1985#3.2"
std.norms.asme.springs_welds.ShcsSizeB183 {No4, No6, No8, No10, In1_4, In5_16, In3_8, In7_16, In1_2, In5_8, In3_4, In7_8, In1}
std.norms.asme.springs_welds.HoleFitClass {CloseFit, NormalFit}
std.norms.asme.springs_welds.WeldElectrode {E60XX, E70XX, E80XX, E90XX, E100XX}
std.norms.asme.springs_welds.WeldJointType {Fillet, CjpGroove}
std.norms.asme.springs_welds.SpringEndType {Plain, PlainGround, Squared, SquaredGround}
std.norms.asme.springs_welds.asme_b18_3_2012: NormStandard
std.norms.asme.springs_welds.aws_d1_1_2020: NormStandard
std.norms.asme.springs_welds.asme_bpvc_ix_2023: NormStandard
std.norms.asme.springs_welds.sae_hs795_2017: NormStandard
std.norms.asme.springs_welds.b183_in_to_mm(inches: Ratio) -> Length
std.norms.asme.springs_welds.b183_nominal_dia_in(sz: ShcsSizeB183) -> Ratio
std.norms.asme.springs_welds.b183_head_dia_max_in(sz: ShcsSizeB183) -> Ratio
std.norms.asme.springs_welds.b183_counterbore_dia_in(sz: ShcsSizeB183) -> Ratio
std.norms.asme.springs_welds.b183_clearance_hole_in(sz: ShcsSizeB183, fit: HoleFitClass) -> Ratio
std.norms.asme.springs_welds.b183_nominal_dia_mm(sz: ShcsSizeB183) -> Length
std.norms.asme.springs_welds.b183_head_dia_mm(sz: ShcsSizeB183) -> Length
std.norms.asme.springs_welds.b183_head_height_mm(sz: ShcsSizeB183) -> Length
std.norms.asme.springs_welds.b183_counterbore_dia_mm(sz: ShcsSizeB183) -> Length
std.norms.asme.springs_welds.b183_clearance_hole_mm(sz: ShcsSizeB183, fit: HoleFitClass) -> Length
std.norms.asme.springs_welds.aws_electrode_fexx(el: WeldElectrode) -> Stress
std.norms.asme.springs_welds.aws_fillet_allowable_shear(el: WeldElectrode) -> Stress
std.norms.asme.springs_welds.aws_fillet_throat(leg: Length) -> Length
std.norms.asme.springs_welds.aws_fillet_shear_stress(load: Force, leg: Length, weld_len: Length) -> Stress
std.norms.asme.springs_welds.aws_min_fillet_leg(thickest_plate: Length) -> Length
std.norms.asme.springs_welds.aws_cjp_allowable_shear(base_yield: Stress) -> Stress
std.norms.asme.springs_welds.bpvc_ix_max_qualified_t(test_coupon_t: Length) -> Length
std.norms.asme.springs_welds.spring_index(mean_d: Length, wire_d: Length) -> Ratio
std.norms.asme.springs_welds.spring_wahl_factor(c: Ratio) -> Ratio
std.norms.asme.springs_welds.spring_bergstrasser_factor(c: Ratio) -> Ratio
std.norms.asme.springs_welds.spring_shear_stress(load: Force, mean_d: Length, wire_d: Length) -> Stress
std.norms.asme.springs_welds.spring_total_coils(active_coils: Ratio, ends: SpringEndType) -> Ratio
std.norms.asme.springs_welds.spring_solid_height(active_coils: Ratio, wire_d: Length, ends: SpringEndType) -> Length
std.norms.asme.springs_welds.spring_deflection(load: Force, mean_d: Length, wire_d: Length, active_coils: Ratio, shear_mod: Stress) -> Length
std.norms.asme.springs_welds.spring_slenderness(free_len: Length, mean_d: Length) -> Ratio
std.norms.asme.springs_welds.spring_shut_clearance(free_len: Length, deflection: Length, solid_h: Length) -> Length
std.norms.asme.springs_welds.b183_counterbore_clears_head(sz: ShcsSizeB183) per asme_b18_3_2012.clause("Table-1A")
std.norms.asme.springs_welds.b183_normal_ge_close_hole(sz: ShcsSizeB183) per "ASME B18.3:2012#Table-1A"
std.norms.asme.springs_welds.aws_fillet_leg_ok(leg: Length, thickest_plate: Length) per aws_d1_1_2020.clause("Table-5.8")
std.norms.asme.springs_welds.aws_fillet_shear_ok(load: Force, leg: Length, weld_len: Length, el: WeldElectrode) per "AWS D1.1:2020#Table-2.3"
std.norms.asme.springs_welds.bpvc_ix_thickness_qualified(prod_t: Length, test_coupon_t: Length) per asme_bpvc_ix_2023.clause("QW-451")
std.norms.asme.springs_welds.spring_index_in_range(mean_d: Length, wire_d: Length) per sae_hs795_2017.clause("4.2")
std.norms.asme.springs_welds.spring_no_solid_clash(free_len: Length, deflection: Length, active_coils: Ratio, wire_d: Length, ends: SpringEndType) per "SAE HS-795:2017#4.4"
std.norms.asme.springs_welds.spring_buckling_ok(free_len: Length, mean_d: Length) per "SAE HS-795:2017#4.6"
std.norms.asme.springs_welds.b183_head_exceeds_nominal(sz: ShcsSizeB183) per "ASME B18.3:2012#Table-1A"
std.norms.asme.springs_welds.aws_e70_beats_e60(leg: Length in 3.2 mm..12 mm, weld_len: Length in 25 mm..200 mm) per "AWS D1.1:2020#Table-2.3"
std.norms.asme.springs_welds.spring_wahl_always_gt_one(c: Ratio in 4.0..12.0) per "SAE HS-795:2017#4.2"
std.norms.asme.springs_welds.AsmeB183FastenerSpec per "ASME B18.3:2012#Table-1A"
std.norms.asme.springs_welds.AwsD11WeldSpec per "AWS D1.1:2020#Table-2.3"
std.norms.asme.springs_welds.HelicalSpringSpec per "SAE HS-795:2017#4.2"
std.norms.asme.threads_b1.UnifiedSeries {Unc, Unf}
std.norms.asme.threads_b1.UnifiedSize {No4, No6, No8, No10, In1_4, In5_16, In3_8, In7_16, In1_2, In5_8, In3_4, In7_8, In1, In1_1_8, In1_1_4, In1_3_8, In1_1_2}
std.norms.asme.threads_b1.ThreadClass {Class1A, Class2A, Class3A, Class1B, Class2B, Class3B}
std.norms.asme.threads_b1.EngagementSubstrate {Steel, CastIron, Aluminum}
std.norms.asme.threads_b1.asme_b1_1_2019: NormStandard
std.norms.asme.threads_b1.asme_b18_2_1_2012: NormStandard
std.norms.asme.threads_b1.inch_to_mm(inches: Ratio) -> Length
std.norms.asme.threads_b1.b11_major_dia_in(size: UnifiedSize) -> Ratio
std.norms.asme.threads_b1.b11_major_dia_mm(size: UnifiedSize) -> Length
std.norms.asme.threads_b1.b11_tpi(size: UnifiedSize, series: UnifiedSeries) -> Ratio
std.norms.asme.threads_b1.b11_tpi_to_pitch(tpi: Ratio) -> Length
std.norms.asme.threads_b1.b11_basic_height_h(pitch: Length) -> Length
std.norms.asme.threads_b1.b11_basic_pitch_dia(major_dia: Length, pitch: Length) -> Length
std.norms.asme.threads_b1.b11_basic_minor_dia(major_dia: Length, pitch: Length) -> Length
std.norms.asme.threads_b1.b11_tensile_stress_area(major_dia: Length, pitch: Length) -> Area
std.norms.asme.threads_b1.b11_tap_drill_dia_75pct(major_dia: Length, pitch: Length) -> Length
std.norms.asme.threads_b1.b11_is_external_class(cls: ThreadClass) -> Bool
std.norms.asme.threads_b1.b11_is_internal_class(cls: ThreadClass) -> Bool
std.norms.asme.threads_b1.b11_class_tolerance_factor(cls: ThreadClass) -> Ratio
std.norms.asme.threads_b1.b11_class_has_allowance(cls: ThreadClass) -> Bool
std.norms.asme.threads_b1.b1821_hex_width_across_flats(size: UnifiedSize) -> Length
std.norms.asme.threads_b1.b1821_hex_head_height(size: UnifiedSize) -> Length
std.norms.asme.threads_b1.b11_min_engagement_factor(substrate: EngagementSubstrate) -> Ratio
std.norms.asme.threads_b1.b11_min_thread_engagement(major_dia: Length, substrate: EngagementSubstrate) -> Length
std.norms.asme.threads_b1.b11_thread_order_valid(major_dia: Length, pitch: Length) per "ASME B1.1-2019#8.2"
std.norms.asme.threads_b1.b11_engagement_steel_ok(engaged_len: Length, major_dia: Length) per asme_b1_1_2019.clause("8.2")
std.norms.asme.threads_b1.b11_engagement_aluminum_ok(engaged_len: Length, major_dia: Length) per "ASME B1.1-2019#8.2"
std.norms.asme.threads_b1.b11_class_pair_compatible(ext_cls: ThreadClass, int_cls: ThreadClass) per asme_b1_1_2019.clause("6.2")
std.norms.asme.threads_b1.b1821_hex_flats_exceeds_shank(size: UnifiedSize) per asme_b18_2_1_2012.clause("Table-1")
std.norms.asme.threads_b1.b11_unf_finer_than_unc(tpi_unc: Ratio in 6..40, delta: Ratio in 2..12) per "ASME B1.1-2019#Table-2"
std.norms.asme.threads_b1.b11_pitch_positive(tpi: Ratio in 6..48) per "ASME B1.1-2019#8.2"
std.norms.asme.threads_b1.AsmeB11ThreadSpec per "ASME B1.1-2019#8.2"
std.norms.asme.y14_5_gdt.Y145Projection {ThirdAngle, FirstAngleOverride}
std.norms.asme.y14_5_gdt.Y145MaterialRule {RfsDefault, MmcExplicit, LmcExplicit}
std.norms.asme.y14_5_gdt.Y145CompositeTier {Pltzf, Frtzf}
std.norms.asme.y14_5_gdt.Y145FeatureKind {InternalHole, ExternalShaft}
std.norms.asme.y14_5_gdt.asme_y14_5_gdt_std: NormStandard
std.norms.asme.y14_5_gdt.asme_y14_3_2012: NormStandard
std.norms.asme.y14_5_gdt.AsmeY143Drawing: DrawingCode
std.norms.asme.y14_5_gdt.y145_default_projection() -> Y145Projection
std.norms.asme.y14_5_gdt.y145_default_material_rule() -> Y145MaterialRule
std.norms.asme.y14_5_gdt.y145_rule1_perfect_form_limit(mmc_size: Length) -> Length
std.norms.asme.y14_5_gdt.y145_rule1_form_allowance(kind: Y145FeatureKind, actual_size: Length, mmc_size: Length) -> Length
std.norms.asme.y14_5_gdt.y145_rfs_bonus_allowance(rule: Y145MaterialRule, kind: Y145FeatureKind, actual_size: Length, mmc_size: Length, lmc_size: Length) -> Length
std.norms.asme.y14_5_gdt.y145_bonus_position_tol(base_tol: Length, rule: Y145MaterialRule, kind: Y145FeatureKind, actual_size: Length, mmc_size: Length, lmc_size: Length) -> Length
std.norms.asme.y14_5_gdt.y145_virtual_condition_mmc(kind: Y145FeatureKind, mmc_size: Length, geom_tol: Length) -> Length
std.norms.asme.y14_5_gdt.y145_virtual_condition_lmc(kind: Y145FeatureKind, lmc_size: Length, geom_tol: Length) -> Length
std.norms.asme.y14_5_gdt.y145_resultant_condition(kind: Y145FeatureKind, rule: Y145MaterialRule, lmc_size: Length, mmc_size: Length, geom_tol: Length) -> Length
std.norms.asme.y14_5_gdt.y145_composite_pos_valid(pltzf_tol: Length, frtzf_tol: Length) -> Bool
std.norms.asme.y14_5_gdt.y145_composite_tier_tol(tier: Y145CompositeTier, pltzf_tol: Length, frtzf_tol: Length) -> Length
std.norms.asme.y14_5_gdt.y145_projected_zone_min_height(mating_max_thickness: Length, washer_allowance: Length) -> Length
std.norms.asme.y14_5_gdt.y145_floating_fastener_pos_tol(hole_mmc: Length, fastener_max: Length) -> Length
std.norms.asme.y14_5_gdt.y145_fixed_fastener_pos_tol(hole_mmc: Length, fastener_max: Length) -> Length
std.norms.asme.y14_5_gdt.y145_rule1_envelope_bounded(form_error: Length, kind: Y145FeatureKind, actual_size: Length, mmc_size: Length) per "ASME Y14.5-2018#5.8.1"
std.norms.asme.y14_5_gdt.y145_rule2_rfs_zero_bonus(kind: Y145FeatureKind, actual_size: Length, mmc_size: Length, lmc_size: Length) per asme_y14_5_gdt_std.clause("5.8.2")
std.norms.asme.y14_5_gdt.y145_composite_frtzf_within_pltzf(pltzf_tol: Length, frtzf_tol: Length) per "ASME Y14.5-2018#10.5.1"
std.norms.asme.y14_5_gdt.y145_projected_zone_covers_mate(zone_height: Length, mating_max_thickness: Length) per "ASME Y14.5-2018#5.9.5"
std.norms.asme.y14_5_gdt.y145_third_angle_projection(proj: Y145Projection) per "ASME Y14.3-2012#3.1"
std.norms.asme.y14_5_gdt.y145_vc_hole_positive(mmc_hole: Length, geom_tol: Length) per asme_y14_5_gdt_std.clause("5.10.2")
std.norms.asme.y14_5_gdt.y145_vc_mmc_hole_le_mmc(mmc_hole: Length in 5 mm..200 mm, geom_tol: Length in 0 mm..2 mm) per "ASME Y14.5-2018#5.10.2"
std.norms.asme.y14_5_gdt.y145_vc_mmc_shaft_ge_mmc(mmc_shaft: Length in 5 mm..200 mm, geom_tol: Length in 0 mm..2 mm) per "ASME Y14.5-2018#5.10.2"
std.norms.asme.y14_5_gdt.y145_rfs_gives_zero_bonus(actual_size: Length in 10 mm..50 mm, mmc_size: Length in 10 mm..50 mm, lmc_size: Length in 10 mm..50 mm) per "ASME Y14.5-2018#5.8.2"
std.norms.asme.y14_5_gdt.AsmeY145DeltaSpec per "ASME Y14.5-2018#5.8"
std.norms.iec.batteries_sensors.LiIonChemistry {Nmc, Lfp, Lto}
std.norms.iec.batteries_sensors.PlcInputType {Type1, Type2, Type3}
std.norms.iec.batteries_sensors.RtdSensorType {Pt100, Pt1000}
std.norms.iec.batteries_sensors.RtdAccuracyClass {ClassAA, ClassA, ClassB, ClassC}
std.norms.iec.batteries_sensors.amp_hour = 1 A * h
std.norms.iec.batteries_sensors.watt_hour = 1 W * h
std.norms.iec.batteries_sensors.iec_62133_2_std: NormStandard
std.norms.iec.batteries_sensors.iec_61131_2_std: NormStandard
std.norms.iec.batteries_sensors.iec_60751_std: NormStandard
std.norms.iec.batteries_sensors.cell_min_voltage(chem: LiIonChemistry) -> Voltage
std.norms.iec.batteries_sensors.cell_nominal_voltage(chem: LiIonChemistry) -> Voltage
std.norms.iec.batteries_sensors.cell_max_voltage(chem: LiIonChemistry) -> Voltage
std.norms.iec.batteries_sensors.pack_nominal_voltage(series_cells: Count, chem: LiIonChemistry) -> Voltage
std.norms.iec.batteries_sensors.pack_max_voltage(series_cells: Count, chem: LiIonChemistry) -> Voltage
std.norms.iec.batteries_sensors.pack_energy(series_cells: Count, capacity_ah: amp_hour, chem: LiIonChemistry) -> watt_hour
std.norms.iec.batteries_sensors.cell_charge_temp_min() -> Temp
std.norms.iec.batteries_sensors.cell_charge_temp_max() -> Temp
std.norms.iec.batteries_sensors.cell_discharge_temp_min() -> Temp
std.norms.iec.batteries_sensors.cell_discharge_temp_max() -> Temp
std.norms.iec.batteries_sensors.pack_balance_delta_max() -> Voltage
std.norms.iec.batteries_sensors.c_rate_current(c_rate: Ratio, capacity_ah: amp_hour) -> Current
std.norms.iec.batteries_sensors.short_circuit_fuse_min_rating(max_continuous_i: Current, margin: Ratio) -> Current
std.norms.iec.batteries_sensors.cell_ir_sag_voltage(i_load: Current, r_internal: Resistance) -> Voltage
std.norms.iec.batteries_sensors.plc_digital_low_max(kind: PlcInputType) -> Voltage
std.norms.iec.batteries_sensors.plc_digital_high_min(kind: PlcInputType) -> Voltage
std.norms.iec.batteries_sensors.plc_input_current_min_on(kind: PlcInputType) -> Current
std.norms.iec.batteries_sensors.plc_input_current_max(kind: PlcInputType) -> Current
std.norms.iec.batteries_sensors.plc_supply_24v_min() -> Voltage
std.norms.iec.batteries_sensors.plc_supply_24v_max() -> Voltage
std.norms.iec.batteries_sensors.rtd_r0_ohms(sensor: RtdSensorType) -> Resistance
std.norms.iec.batteries_sensors.rtd_cvd_resistance(sensor: RtdSensorType, temp_k: Temp) -> Resistance
std.norms.iec.batteries_sensors.rtd_linear_resistance(sensor: RtdSensorType, temp_k: Temp) -> Resistance
std.norms.iec.batteries_sensors.rtd_tolerance_kelvin(cls: RtdAccuracyClass, temp_k: Temp) -> Temp
std.norms.iec.batteries_sensors.rtd_tolerance_ohms(sensor: RtdSensorType, cls: RtdAccuracyClass, temp_k: Temp) -> Resistance
std.norms.iec.batteries_sensors.rtd_self_heating_power(i_sense: Current, r_rtd: Resistance) -> Power
std.norms.iec.batteries_sensors.cell_voltage_window(v_cell: Voltage, chem: LiIonChemistry) per "IEC 62133-2:2017#7.3.1"
std.norms.iec.batteries_sensors.nmc_cell_cutoff_window(v_cell: Voltage) per "IEC 62133-2:2017#7.3.1"
std.norms.iec.batteries_sensors.pack_charge_temp_window(t_cell: Temp) per "IEC 62133-2:2017#5.6.2"
std.norms.iec.batteries_sensors.pack_discharge_temp_window(t_cell: Temp) per "IEC 62133-2:2017#5.6.2"
std.norms.iec.batteries_sensors.pack_cell_balance_delta(v_max_cell: Voltage, v_min_cell: Voltage) per "IEC 62133-2:2017#5.6.3"
std.norms.iec.batteries_sensors.pack_discharge_c_rate_limit(i_disch: Current, capacity_ah: amp_hour, max_c: Ratio) per "IEC 62133-2:2017#7.3.2"
std.norms.iec.batteries_sensors.pack_fuse_short_circuit_margin(i_fuse: Current, i_cont: Current, i_short: Current) per "IEC 62133-2:2017#7.3.2"
std.norms.iec.batteries_sensors.pack_voltage_sag_above_cutoff(v_ocv: Voltage, i_peak: Current, r_int: Resistance, chem: LiIonChemistry) per "IEC 62133-2:2017#7.3.1"
std.norms.iec.batteries_sensors.plc_input_logic_low(v_in: Voltage, kind: PlcInputType) per "IEC 61131-2:2017#Table-22"
std.norms.iec.batteries_sensors.plc_input_logic_high(v_in: Voltage, kind: PlcInputType) per "IEC 61131-2:2017#Table-22"
std.norms.iec.batteries_sensors.plc_input_on_current_band(i_in: Current, kind: PlcInputType) per "IEC 61131-2:2017#Table-22"
std.norms.iec.batteries_sensors.plc_supply_24v_band(v_supply: Voltage) per "IEC 61131-2:2017#Table-6"
std.norms.iec.batteries_sensors.rtd_error_within_class(err_k: Temp, cls: RtdAccuracyClass, temp_k: Temp) per "IEC 60751:2022#5.1.2"
std.norms.iec.batteries_sensors.rtd_self_heating_limited(i_sense: Current, sensor: RtdSensorType, temp_k: Temp) per "IEC 60751:2022#6.2"
std.norms.iec.batteries_sensors.charge_window_inside_discharge_window(check_low: Bool)
std.norms.iec.batteries_sensors.rtd_class_aa_stricter_than_b(temp_k: Temp in 223.15 K..523.15 K)
std.norms.iec.batteries_sensors.rtd_cvd_increases_with_temp(temp_k: Temp in 223.15 K..673.15 K)
std.norms.iec.batteries_sensors.pt1000_is_ten_times_pt100(temp_k: Temp in 223.15 K..573.15 K)
std.norms.iec.batteries_sensors.IecBatteriesSensorsSpec per "IEC 62133-2:2017#5.6"
std.norms.iec.emc.EsdLevel {Level1, Level2, Level3, Level4}
std.norms.iec.emc.EftLevel {Level1, Level2, Level3, Level4}
std.norms.iec.emc.SurgeLevel {Level1, Level2, Level3, Level4}
std.norms.iec.emc.EmissionClass {ClassA, ClassB}
std.norms.iec.emc.EmcPortType {Enclosure, AcMains, DcPower, SignalLine}
std.norms.iec.emc.EmcEnvironment {Residential, Industrial}
std.norms.iec.emc.iec_61000_4_2_std: NormStandard
std.norms.iec.emc.iec_61000_4_4_std: NormStandard
std.norms.iec.emc.iec_61000_4_5_std: NormStandard
std.norms.iec.emc.cispr_32_std: NormStandard
std.norms.iec.emc.iec_61000_6_std: NormStandard
std.norms.iec.emc.esd_contact_voltage(level: EsdLevel) -> Voltage
std.norms.iec.emc.esd_air_voltage(level: EsdLevel) -> Voltage
std.norms.iec.emc.eft_burst_voltage(level: EftLevel, emc_port: EmcPortType) -> Voltage
std.norms.iec.emc.eft_repetition_freq(level: EftLevel) -> Frequency
std.norms.iec.emc.surge_voltage_line_to_earth(level: SurgeLevel) -> Voltage
std.norms.iec.emc.surge_voltage_line_to_line(level: SurgeLevel) -> Voltage
std.norms.iec.emc.conducted_emission_qp_dbuv(cls: EmissionClass, freq: Frequency) -> Ratio
std.norms.iec.emc.conducted_emission_avg_dbuv(cls: EmissionClass, freq: Frequency) -> Ratio
std.norms.iec.emc.radiated_emission_limit_dbuv_m(cls: EmissionClass, freq: Frequency) -> Ratio
std.norms.iec.emc.default_emission_class(env: EmcEnvironment) -> EmissionClass
std.norms.iec.emc.decoupling_cap_distance_max(edge_freq: Frequency) -> Length
std.norms.iec.emc.esd_contact_immunity(rating: Voltage, level: EsdLevel) per "IEC 61000-4-2:2008#Table-1"
std.norms.iec.emc.esd_air_immunity(rating: Voltage, level: EsdLevel) per "IEC 61000-4-2:2008#Table-1"
std.norms.iec.emc.eft_burst_immunity(rating: Voltage, level: EftLevel, emc_port: EmcPortType) per "IEC 61000-4-4:2012#Table-1"
std.norms.iec.emc.surge_immunity_le(rating: Voltage, level: SurgeLevel) per "IEC 61000-4-5:2014#Table-1"
std.norms.iec.emc.surge_immunity_ll(rating: Voltage, level: SurgeLevel) per "IEC 61000-4-5:2014#Table-1"
std.norms.iec.emc.conducted_emission_qp_cap(measured_dbuv: Ratio, cls: EmissionClass, freq: Frequency) per "CISPR 32:2015#Table-A.10"
std.norms.iec.emc.conducted_emission_avg_cap(measured_dbuv: Ratio, cls: EmissionClass, freq: Frequency) per "CISPR 32:2015#Table-A.10"
std.norms.iec.emc.radiated_emission_cap(measured_dbuv_m: Ratio, cls: EmissionClass, freq: Frequency) per "CISPR 32:2015#Table-A.4"
std.norms.iec.emc.decoupling_placement_rule(cap_to_pin_dist: Length, edge_freq: Frequency) per "IEC 61000-6-2:2016#9.1"
std.norms.iec.emc.ground_return_loop_height(trace_to_plane_h: Length, trace_width: Length) per "IEC 61000-6-2:2016#9.2"
std.norms.iec.emc.ground_stitch_via_pitch(pitch: Length) per "IEC 61000-6-2:2016#9.2"
std.norms.iec.emc.class_b_stricter_than_class_a_conducted(freq: Frequency in 150 kHz..30 MHz)
std.norms.iec.emc.class_b_stricter_than_class_a_radiated(freq: Frequency in 30 MHz..1 GHz)
std.norms.iec.emc.esd_air_ge_contact(is_high: Bool)
std.norms.iec.emc.IecEmcComplianceSpec per "IEC 61000-6-2:2016#8.1"
std.norms.iec.enclosure_ip.IpSolidDigit {IP0X, IP1X, IP2X, IP3X, IP4X, IP5X, IP6X}
std.norms.iec.enclosure_ip.IpLiquidDigit {IPX0, IPX1, IPX2, IPX3, IPX4, IPX5, IPX6, IPX7, IPX8, IPX9K}
std.norms.iec.enclosure_ip.IpRating {IP00, IP20, IP44, IP54, IP55, IP65, IP66, IP67, IP68, IP69K}
std.norms.iec.enclosure_ip.iec_60529_std: NormStandard
std.norms.iec.enclosure_ip.solid_digit_value(solid: IpSolidDigit) -> Count
std.norms.iec.enclosure_ip.liquid_digit_value(liquid: IpLiquidDigit) -> Count
std.norms.iec.enclosure_ip.max_probe_diameter(solid: IpSolidDigit) -> Length
std.norms.iec.enclosure_ip.water_test_pressure(liquid: IpLiquidDigit) -> Pressure
std.norms.iec.enclosure_ip.water_immersion_depth(liquid: IpLiquidDigit) -> Length
std.norms.iec.enclosure_ip.water_test_duration(liquid: IpLiquidDigit) -> Time
std.norms.iec.enclosure_ip.lpm = 1 L/min
std.norms.iec.enclosure_ip.water_flow_rate(liquid: IpLiquidDigit) -> lpm
std.norms.iec.enclosure_ip.min_seal_compression_ratio(solid: IpSolidDigit, liquid: IpLiquidDigit) -> Ratio
std.norms.iec.enclosure_ip.rating_solid_digit(rating: IpRating) -> IpSolidDigit
std.norms.iec.enclosure_ip.rating_liquid_digit(rating: IpRating) -> IpLiquidDigit
std.norms.iec.enclosure_ip.solid_protection_gap(max_opening: Length, solid: IpSolidDigit) per "IEC 60529:2013#Table-2"
std.norms.iec.enclosure_ip.dust_tight_seal_ip6x(gap_after_compression: Length, compression_ratio: Ratio) per "IEC 60529:2013#13.6"
std.norms.iec.enclosure_ip.submersion_depth_ipx7(depth: Length, duration: Time) per "IEC 60529:2013#14.2.7"
std.norms.iec.enclosure_ip.continuous_submersion_ipx8(depth: Length, duration: Time) per "IEC 60529:2013#14.2.8"
std.norms.iec.enclosure_ip.high_pressure_jet_ipx9k(pressure: Pressure, flow: lpm) per "IEC 60529:2013#14.2.9"
std.norms.iec.enclosure_ip.gasket_compression_band(compression_ratio: Ratio, rating: IpRating) per "IEC 60529:2013#13.4"
std.norms.iec.enclosure_ip.probe_diameter_decreases_with_digit(use_high: Bool)
std.norms.iec.enclosure_ip.submersible_duration_at_least_30min(continuous: Bool)
std.norms.iec.enclosure_ip.Iec60529EnclosureSpec per "IEC 60529:2013#4.1"
std.norms.iec.insulation.OvervoltageCategory {CatI, CatII, CatIII, CatIV}
std.norms.iec.insulation.PollutionDegree {PD1, PD2, PD3, PD4}
std.norms.iec.insulation.MaterialGroup {GroupI, GroupII, GroupIIIa, GroupIIIb}
std.norms.iec.insulation.InsulationGrade {Functional, Basic, Supplementary, Reinforced}
std.norms.iec.insulation.iec_60664_1_std: NormStandard
std.norms.iec.insulation.rated_impulse_voltage(v_nominal: Voltage, ov_cat: OvervoltageCategory) -> Voltage
std.norms.iec.insulation.altitude_correction_factor(altitude: Length) -> Ratio
std.norms.iec.insulation.min_air_clearance(v_impulse: Voltage, pollution: PollutionDegree) -> Length
std.norms.iec.insulation.min_air_clearance_at_altitude(v_impulse: Voltage, pollution: PollutionDegree, altitude: Length) -> Length
std.norms.iec.insulation.min_cti_rating(mat_group: MaterialGroup) -> Voltage
std.norms.iec.insulation.min_creepage_distance(v_rms: Voltage, pollution: PollutionDegree, mat_group: MaterialGroup) -> Length
std.norms.iec.insulation.grade_clearance_multiplier(grade: InsulationGrade) -> Ratio
std.norms.iec.insulation.grade_creepage_multiplier(grade: InsulationGrade) -> Ratio
std.norms.iec.insulation.required_clearance(v_impulse: Voltage, pollution: PollutionDegree, altitude: Length, grade: InsulationGrade) -> Length
std.norms.iec.insulation.required_creepage(v_rms: Voltage, pollution: PollutionDegree, mat_group: MaterialGroup, grade: InsulationGrade) -> Length
std.norms.iec.insulation.impulse_meets_category(rated_v_imp: Voltage, v_nominal: Voltage, ov_cat: OvervoltageCategory) per "IEC 60664-1:2020#Table-F.1"
std.norms.iec.insulation.clearance_meets_iec_60664(clearance: Length, v_impulse: Voltage, pollution: PollutionDegree) per "IEC 60664-1:2020#Table-F.2"
std.norms.iec.insulation.clearance_altitude_derated(clearance: Length, v_impulse: Voltage, pollution: PollutionDegree, altitude: Length) per "IEC 60664-1:2020#Table-A.2"
std.norms.iec.insulation.basic_insulation_clearance(clearance: Length, v_impulse: Voltage, pollution: PollutionDegree, altitude: Length) per "IEC 60664-1:2020#5.1.6"
std.norms.iec.insulation.reinforced_insulation_clearance_2x(clearance: Length, v_impulse: Voltage, pollution: PollutionDegree, altitude: Length) per "IEC 60664-1:2020#5.1.6"
std.norms.iec.insulation.creepage_meets_iec_60664(creepage: Length, v_rms: Voltage, pollution: PollutionDegree, mat_group: MaterialGroup) per "IEC 60664-1:2020#Table-F.5"
std.norms.iec.insulation.reinforced_insulation_creepage_2x(creepage: Length, v_rms: Voltage, pollution: PollutionDegree, mat_group: MaterialGroup) per "IEC 60664-1:2020#5.2.4"
std.norms.iec.insulation.material_cti_valid(cti: Voltage, mat_group: MaterialGroup) per "IEC 60664-1:2020#4.8.1.3"
std.norms.iec.insulation.reinforced_doubles_clearance(v_imp: Voltage in 330 V..8000 V, alt: Length in 0 m..5000 m)
std.norms.iec.insulation.reinforced_doubles_creepage(v_rms: Voltage in 12 V..630 V)
std.norms.iec.insulation.altitude_factor_monotonic(alt: Length in 0 m..5000 m)
std.norms.iec.insulation.Iec60664InsulationSpec per "IEC 60664-1:2020#5.1"
std.norms.iec.machine_safety.SilLevel {SIL1, SIL2, SIL3}
std.norms.iec.machine_safety.StopCategory {Cat0, Cat1, Cat2}
std.norms.iec.machine_safety.ControlSupplyMode {AcControl, DcControl}
std.norms.iec.machine_safety.iec_60204_1_std: NormStandard
std.norms.iec.machine_safety.iec_61508_1_std: NormStandard
std.norms.iec.machine_safety.iec_62061_std: NormStandard
std.norms.iec.machine_safety.max_control_circuit_voltage(mode: ControlSupplyMode) -> Voltage
std.norms.iec.machine_safety.max_pe_bonding_resistance() -> Resistance
std.norms.iec.machine_safety.min_insulation_resistance() -> Resistance
std.norms.iec.machine_safety.pe_conductor_min_area(phase_area: Area) -> Area
std.norms.iec.machine_safety.sil_pfh_upper_bound(sil: SilLevel) -> Frequency
std.norms.iec.machine_safety.sil_pfh_lower_bound(sil: SilLevel) -> Frequency
std.norms.iec.machine_safety.sil_min_diagnostic_coverage(sil: SilLevel) -> Ratio
std.norms.iec.machine_safety.estop_stop_cat_allowed(cat: StopCategory) -> Bool
std.norms.iec.machine_safety.safe_touch_voltage_limit(is_wet: Bool) -> Voltage
std.norms.iec.machine_safety.control_voltage_ac_limit(v_ctrl: Voltage) per "IEC 60204-1:2016#9.1.1"
std.norms.iec.machine_safety.control_voltage_dc_limit(v_ctrl: Voltage) per "IEC 60204-1:2016#9.1.1"
std.norms.iec.machine_safety.pe_bonding_continuity(r_pe: Resistance) per "IEC 60204-1:2016#18.2.2"
std.norms.iec.machine_safety.insulation_resistance_min(r_ins: Resistance) per "IEC 60204-1:2016#18.3"
std.norms.iec.machine_safety.pe_cross_section_ok(pe_area: Area, phase_area: Area) per "IEC 60204-1:2016#5.2"
std.norms.iec.machine_safety.estop_category_valid(cat: StopCategory) per "IEC 60204-1:2016#9.2.3.4.2"
std.norms.iec.machine_safety.sil_pfh_in_band(pfh: Frequency, sil: SilLevel) per "IEC 61508-1:2010#Table-3"
std.norms.iec.machine_safety.sil3_pfh_bound(pfh: Frequency) per "IEC 62061:2021#Table-3"
std.norms.iec.machine_safety.safe_touch_voltage(v_touch: Voltage, is_wet: Bool) per "IEC 60204-1:2016#6.2"
std.norms.iec.machine_safety.higher_sil_stricter_pfh(compare_top: Bool)
std.norms.iec.machine_safety.pe_area_positive(phase_area: Area in 1 mm^2..120 mm^2)
std.norms.iec.machine_safety.IecMachineSafetySpec per "IEC 60204-1:2016#4.1"
std.norms.iec.power_motors.MotorEfficiencyClass {IE1, IE2, IE3, IE4}
std.norms.iec.power_motors.MotorInsulationClass {ClassB, ClassF, ClassH}
std.norms.iec.power_motors.MotorDutyType {S1, S2, S3, S4, S5, S6}
std.norms.iec.power_motors.MotorPoleCount {P2, P4, P6}
std.norms.iec.power_motors.MainsNominalSystem {V230Single, V400Three, V690Three}
std.norms.iec.power_motors.BreakerTripCurve {TypeB, TypeC, TypeD}
std.norms.iec.power_motors.OverloadTripClass {Class10A, Class10, Class20, Class30}
std.norms.iec.power_motors.iec_60034_1_std: NormStandard
std.norms.iec.power_motors.iec_60034_30_1_std: NormStandard
std.norms.iec.power_motors.iec_60038_std: NormStandard
std.norms.iec.power_motors.iec_60947_2_std: NormStandard
std.norms.iec.power_motors.iec_60947_4_1_std: NormStandard
std.norms.iec.power_motors.motor_ie_efficiency_min(cls: MotorEfficiencyClass, poles: MotorPoleCount, p_rated: Power) -> Ratio
std.norms.iec.power_motors.insulation_temp_rise_limit(cls: MotorInsulationClass) -> Temp
std.norms.iec.power_motors.insulation_hotspot_limit(cls: MotorInsulationClass) -> Temp
std.norms.iec.power_motors.insulation_hotspot_allowance(cls: MotorInsulationClass) -> Temp
std.norms.iec.power_motors.ambient_derated_temp_rise(cls: MotorInsulationClass, t_ambient: Temp) -> Temp
std.norms.iec.power_motors.duty_thermal_factor(duty: MotorDutyType, cdf: Ratio) -> Ratio
std.norms.iec.power_motors.duty_continuous_allowed(duty: MotorDutyType) -> Bool
std.norms.iec.power_motors.motor_pole_pairs(poles: MotorPoleCount) -> Ratio
std.norms.iec.power_motors.motor_sync_speed(freq: Frequency, poles: MotorPoleCount) -> AngularVelocity
std.norms.iec.power_motors.motor_slip(omega_sync: AngularVelocity, omega_rotor: AngularVelocity) -> Ratio
std.norms.iec.power_motors.motor_rated_torque(p_mech: Power, omega_rotor: AngularVelocity) -> Torque
std.norms.iec.power_motors.motor_input_power(p_mech: Power, efficiency: Ratio) -> Power
std.norms.iec.power_motors.motor_line_current_3ph(p_mech: Power, v_line: Voltage, efficiency: Ratio, power_factor: Ratio) -> Current
std.norms.iec.power_motors.motor_service_factor_power(p_rated: Power, service_factor: Ratio) -> Power
std.norms.iec.power_motors.mains_nominal_voltage(sys: MainsNominalSystem) -> Voltage
std.norms.iec.power_motors.mains_voltage_min(sys: MainsNominalSystem) -> Voltage
std.norms.iec.power_motors.mains_voltage_max(sys: MainsNominalSystem) -> Voltage
std.norms.iec.power_motors.breaker_magnetic_trip_low(curve: BreakerTripCurve, i_n: Current) -> Current
std.norms.iec.power_motors.breaker_magnetic_trip_high(curve: BreakerTripCurve, i_n: Current) -> Current
std.norms.iec.power_motors.overload_min_trip_time_7_2x(cls: OverloadTripClass) -> Time
std.norms.iec.power_motors.overload_max_trip_time_7_2x(cls: OverloadTripClass) -> Time
std.norms.iec.power_motors.breaker_ics_min_ratio(is_industrial_heavy: Bool) -> Ratio
std.norms.iec.power_motors.motor_meets_ie_efficiency(eff: Ratio, cls: MotorEfficiencyClass, poles: MotorPoleCount, p_rated: Power) per "IEC 60034-30-1:2014#Table-6"
std.norms.iec.power_motors.motor_temp_rise_within_class(delta_t: Temp, cls: MotorInsulationClass) per "IEC 60034-1:2022#Table-7"
std.norms.iec.power_motors.motor_hotspot_within_class(t_hotspot: Temp, cls: MotorInsulationClass) per "IEC 60034-1:2022#Table-7"
std.norms.iec.power_motors.motor_rise_derated_ambient(delta_t: Temp, cls: MotorInsulationClass, t_ambient: Temp) per "IEC 60034-1:2022#8.10"
std.norms.iec.power_motors.motor_service_factor_band(sf: Ratio) per "IEC 60034-1:2022#5.2"
std.norms.iec.power_motors.motor_slip_operating_band(omega_sync: AngularVelocity, omega_rotor: AngularVelocity) per "IEC 60034-1:2022#9.4"
std.norms.iec.power_motors.motor_torque_meets_load(t_load: Torque, p_mech: Power, omega_rotor: AngularVelocity) per "IEC 60034-1:2022#9.3"
std.norms.iec.power_motors.motor_duty_s1_or_s6_continuous(duty: MotorDutyType) per "IEC 60034-1:2022#4.2"
std.norms.iec.power_motors.mains_voltage_tolerance_iec_60038(v_actual: Voltage, sys: MainsNominalSystem) per "IEC 60038:2009#Table-1"
std.norms.iec.power_motors.breaker_icu_clears_fault(i_cu: Current, i_sc_prospective: Current) per "IEC 60947-2:2016#4.3.6.2"
std.norms.iec.power_motors.breaker_ics_meets_ratio(i_cs: Current, i_cu: Current, is_industrial_heavy: Bool) per "IEC 60947-2:2016#4.3.6.3"
std.norms.iec.power_motors.breaker_magnetic_trip_band(i_trip: Current, curve: BreakerTripCurve, i_n: Current) per "IEC 60947-2:2016#8.3.3.3"
std.norms.iec.power_motors.overload_trip_time_in_class(t_trip: Time, cls: OverloadTripClass) per "IEC 60947-4-1:2018#Table-2"
std.norms.iec.power_motors.contactor_thermal_current_margin(i_th: Current, i_motor_flc: Current) per "IEC 60947-4-1:2018#5.7.4"
std.norms.iec.power_motors.ie4_exceeds_ie3_4pole(p_rated: Power in 0.75 kW..110 kW)
std.norms.iec.power_motors.ie3_exceeds_ie2_4pole(p_rated: Power in 0.75 kW..110 kW)
std.norms.iec.power_motors.insulation_rise_monotonic(is_top: Bool)
std.norms.iec.power_motors.mains_band_symmetric_ten_percent(is_high: Bool)
std.norms.iec.power_motors.overload_class_monotonic(is_top: Bool)
std.norms.iec.power_motors.IecPowerMotorsSpec per "IEC 60034-1:2022#4.1"
std.norms.ipc.assembly_soldering.AssemblyClass {Class1, Class2, Class3}
std.norms.ipc.assembly_soldering.SolderAlloy {Sac305, SnPb}
std.norms.ipc.assembly_soldering.LaminateMaterial {Fr4Tg130, Fr4Tg170, Rogers4350B, PolyimideFlex}
std.norms.ipc.assembly_soldering.ipc_a_610h_std: NormStandard
std.norms.ipc.assembly_soldering.ipc_j_std_001h_std: NormStandard
std.norms.ipc.assembly_soldering.ipc_4101e_std: NormStandard
std.norms.ipc.assembly_soldering.min_gull_wing_heel_fillet(cls: AssemblyClass, solder_thickness: Length, lead_thickness: Length) -> Length
std.norms.ipc.assembly_soldering.min_chip_end_fillet_height(cls: AssemblyClass, solder_thickness: Length, term_height: Length) -> Length
std.norms.ipc.assembly_soldering.max_side_lead_overhang_ratio(cls: AssemblyClass) -> Ratio
std.norms.ipc.assembly_soldering.max_side_lead_overhang(cls: AssemblyClass, lead_width: Length) -> Length
std.norms.ipc.assembly_soldering.min_end_joint_width_ratio(cls: AssemblyClass) -> Ratio
std.norms.ipc.assembly_soldering.max_bga_coplanarity() -> Length
std.norms.ipc.assembly_soldering.max_bga_void_area_ratio(cls: AssemblyClass) -> Ratio
std.norms.ipc.assembly_soldering.reflow_liquidus_temp(alloy: SolderAlloy) -> Temp
std.norms.ipc.assembly_soldering.reflow_peak_temp_min(alloy: SolderAlloy) -> Temp
std.norms.ipc.assembly_soldering.reflow_peak_temp_max(alloy: SolderAlloy) -> Temp
std.norms.ipc.assembly_soldering.reflow_tal_min(alloy: SolderAlloy) -> Time
std.norms.ipc.assembly_soldering.reflow_tal_max(alloy: SolderAlloy) -> Time
std.norms.ipc.assembly_soldering.k_per_s = 1 K/s
std.norms.ipc.assembly_soldering.reflow_max_preheat_ramp() -> k_per_s
std.norms.ipc.assembly_soldering.reflow_max_cooldown_ramp() -> k_per_s
std.norms.ipc.assembly_soldering.laminate_tg(mat: LaminateMaterial) -> Temp
std.norms.ipc.assembly_soldering.laminate_td(mat: LaminateMaterial) -> Temp
std.norms.ipc.assembly_soldering.laminate_dk(mat: LaminateMaterial) -> Ratio
std.norms.ipc.assembly_soldering.laminate_df(mat: LaminateMaterial) -> Ratio
std.norms.ipc.assembly_soldering.laminate_cte_z_below_tg_ppm(mat: LaminateMaterial) -> Ratio
std.norms.ipc.assembly_soldering.laminate_cte_z_above_tg_ppm(mat: LaminateMaterial) -> Ratio
std.norms.ipc.assembly_soldering.laminate_z_expansion_ratio(mat: LaminateMaterial, dt_below: Temp, dt_above: Temp) -> Ratio
std.norms.ipc.assembly_soldering.gull_wing_heel_fillet_ok(heel_height: Length, cls: AssemblyClass, solder_thickness: Length, lead_thickness: Length) per "IPC-A-610H:2020#8.3.2.5"
std.norms.ipc.assembly_soldering.chip_end_fillet_ok(fillet_height: Length, cls: AssemblyClass, solder_thickness: Length, term_height: Length) per "IPC-A-610H:2020#8.3.1.4"
std.norms.ipc.assembly_soldering.lead_side_overhang_limit(overhang: Length, cls: AssemblyClass, lead_width: Length) per "IPC-A-610H:2020#8.3.2.1"
std.norms.ipc.assembly_soldering.end_joint_width_min(joint_width: Length, cls: AssemblyClass, lead_width: Length) per "IPC-A-610H:2020#8.3.2.3"
std.norms.ipc.assembly_soldering.bga_coplanarity_limit(coplanarity: Length) per "IPC-A-610H:2020#8.3.12"
std.norms.ipc.assembly_soldering.bga_void_ratio_limit(void_ratio: Ratio, cls: AssemblyClass) per "IPC-A-610H:2020#8.3.12.4"
std.norms.ipc.assembly_soldering.reflow_peak_in_window(t_peak: Temp, alloy: SolderAlloy) per "IPC-J-STD-001H:2020#7.5.1"
std.norms.ipc.assembly_soldering.reflow_tal_in_window(tal: Time, alloy: SolderAlloy) per "IPC-J-STD-001H:2020#7.5.1"
std.norms.ipc.assembly_soldering.reflow_preheat_ramp_limit(ramp: k_per_s) per "IPC-J-STD-001H:2020#7.5.1"
std.norms.ipc.assembly_soldering.reflow_cooldown_ramp_limit(ramp: k_per_s) per "IPC-J-STD-001H:2020#7.5.1"
std.norms.ipc.assembly_soldering.reflow_peak_below_laminate_td(alloy: SolderAlloy, mat: LaminateMaterial) per "IPC-4101E:2017#3.1"
std.norms.ipc.assembly_soldering.laminate_z_expansion_safe_for_vias(mat: LaminateMaterial, dt_below: Temp, dt_above: Temp) per "IPC-4101E:2017#3.2"
std.norms.ipc.assembly_soldering.class3_overhang_stricter_than_class2(lead_width: Length in 0.15 mm..1.2 mm)
std.norms.ipc.assembly_soldering.sac305_peak_above_snpb_peak(check_max: Bool)
std.norms.ipc.assembly_soldering.rogers_lower_loss_than_fr4(check_tg170: Bool)
std.norms.ipc.assembly_soldering.IpcAssemblySolderingSpec per "IPC-A-610H:2020#8.3"
std.norms.ipc.clearance.ConductorClass {B1, B2, B3, B4, A5, A6, A7}
std.norms.ipc.clearance.ipc_2221b_table_6_1: NormStandard
std.norms.ipc.clearance.high_voltage_spacing_slope(cls: ConductorClass) -> Length
std.norms.ipc.clearance.table_6_1_spacing(v_peak: Voltage, cls: ConductorClass) -> Length
std.norms.ipc.clearance.spacing_for_altitude(v_peak: Voltage, altitude: Length, coated: Bool) -> Length
std.norms.ipc.clearance.voltage_rating_for_spacing(spacing: Length, cls: ConductorClass) -> Voltage
std.norms.ipc.clearance.spacing_b1_internal(spacing: Length, v_peak: Voltage) per "IPC 2221B:2012#Table-6-1"
std.norms.ipc.clearance.spacing_b2_external_sealevel(spacing: Length, v_peak: Voltage) per "IPC 2221B:2012#Table-6-1"
std.norms.ipc.clearance.spacing_b3_external_high_alt(spacing: Length, v_peak: Voltage) per "IPC 2221B:2012#Table-6-1"
std.norms.ipc.clearance.spacing_b4_polymer_coated(spacing: Length, v_peak: Voltage) per "IPC 2221B:2012#Table-6-1"
std.norms.ipc.clearance.spacing_a5_conformal_coated(spacing: Length, v_peak: Voltage) per "IPC 2221B:2012#Table-6-1"
std.norms.ipc.clearance.spacing_a6_leads_uncoated(spacing: Length, v_peak: Voltage) per "IPC 2221B:2012#Table-6-1"
std.norms.ipc.clearance.spacing_a7_leads_coated(spacing: Length, v_peak: Voltage) per "IPC 2221B:2012#Table-6-1"
std.norms.ipc.clearance.spacing_hv_above_500v(spacing: Length, v_peak: Voltage, cls: ConductorClass) per "IPC 2221B:2012#Table-6-1"
std.norms.ipc.clearance.b3_ge_b2_all_voltages(v_peak: Voltage in 0 V..1000 V)
std.norms.ipc.clearance.b4_le_b2_all_voltages(v_peak: Voltage in 0 V..1000 V)
std.norms.ipc.clearance.table_6_1_monotonic_b2(v_peak: Voltage in 0 V..800 V)
std.norms.ipc.clearance.Ipc2221bClearanceSpec per "IPC 2221B:2012#6.1"
std.norms.ipc.flex_bend.FlexApplication {StaticOneTwoLayer, StaticMultilayer, DynamicOneLayer, DynamicTwoLayer}
std.norms.ipc.flex_bend.CopperFoilType {RolledAnnealed, ElectroDeposited}
std.norms.ipc.flex_bend.FlexBendOrientation {Perpendicular, Oblique, Parallel}
std.norms.ipc.flex_bend.ipc_2223_std: NormStandard
std.norms.ipc.flex_bend.bend_radius_multiplier(app: FlexApplication) -> Ratio
std.norms.ipc.flex_bend.min_flex_bend_radius(total_thickness: Length, app: FlexApplication) -> Length
std.norms.ipc.flex_bend.neutral_axis_offset(top_cover: Length, bottom_cover: Length, adhesive_top: Length, adhesive_bottom: Length) -> Length
std.norms.ipc.flex_bend.min_stiffener_transition_clearance(rigid_thickness: Length) -> Length
std.norms.ipc.flex_bend.min_teardrop_fillet_radius(trace_width: Length) -> Length
std.norms.ipc.flex_bend.hatched_ground_open_ratio(pitch: Length, line_width: Length) -> Ratio
std.norms.ipc.flex_bend.bend_strain_ratio(total_thickness: Length, bend_radius: Length) -> Ratio
std.norms.ipc.flex_bend.flex_bend_static_1_2l(bend_radius: Length, total_thickness: Length) per "IPC 2223:2020#5.2.3.1"
std.norms.ipc.flex_bend.flex_bend_static_multilayer(bend_radius: Length, total_thickness: Length) per "IPC 2223:2020#5.2.3.1"
std.norms.ipc.flex_bend.flex_bend_dynamic_1l(bend_radius: Length, total_thickness: Length) per "IPC 2223:2020#5.2.3.1"
std.norms.ipc.flex_bend.flex_bend_dynamic_2l(bend_radius: Length, total_thickness: Length) per "IPC 2223:2020#5.2.3.1"
std.norms.ipc.flex_bend.neutral_axis_copper_centered(axis_offset: Length, total_thickness: Length) per "IPC 2223:2020#5.2.3.2"
std.norms.ipc.flex_bend.stiffener_transition_trace_clearance(keepout: Length, rigid_thickness: Length) per "IPC 2223:2020#5.2.5"
std.norms.ipc.flex_bend.teardrop_pad_transition(fillet_radius: Length, trace_width: Length) per "IPC 2223:2020#5.3.2"
std.norms.ipc.flex_bend.hatched_ground_flex_window(pitch: Length, line_width: Length) per "IPC 2223:2020#5.3.4"
std.norms.ipc.flex_bend.dynamic_uses_rolled_annealed(foil: CopperFoilType) per "IPC 2223:2020#4.1.2"
std.norms.ipc.flex_bend.conductor_perpendicular_to_bend(orient: FlexBendOrientation) per "IPC 2223:2020#5.2.3.3"
std.norms.ipc.flex_bend.no_via_in_bend_zone(via_to_bend_dist: Length) per "IPC 2223:2020#5.2.4"
std.norms.ipc.flex_bend.dynamic_2l_stricter_than_static(thickness: Length in 50 um..400 um)
std.norms.ipc.flex_bend.bend_strain_decreases_with_radius(thickness: Length in 50 um..300 um, radius: Length in 1 mm..20 mm)
std.norms.ipc.flex_bend.Ipc2223FlexBendSpec per "IPC 2223:2020#5.2"
std.norms.ipc.high_speed_thermal.TransmissionLineType {Microstrip, Stripline, DiffMicrostrip, DiffStripline}
std.norms.ipc.high_speed_thermal.ImpedanceTarget {Se50Ohm, Diff90Ohm, Diff100Ohm}
std.norms.ipc.high_speed_thermal.deg_k_per_w = 1 K/W
std.norms.ipc.high_speed_thermal.w_per_m2k = 1 W / (m ^ 2 * K)
std.norms.ipc.high_speed_thermal.ipc_2141a_std: NormStandard
std.norms.ipc.high_speed_thermal.ln_positive(x: Ratio) -> Ratio
std.norms.ipc.high_speed_thermal.target_impedance(target: ImpedanceTarget) -> Resistance
std.norms.ipc.high_speed_thermal.typical_w_over_h_fr4(line: TransmissionLineType, target: ImpedanceTarget) -> Ratio
std.norms.ipc.high_speed_thermal.microstrip_z0(trace_width: Length, copper_t: Length, dielectric_h: Length, er: Ratio) -> Resistance
std.norms.ipc.high_speed_thermal.stripline_z0(trace_width: Length, copper_t: Length, plane_spacing_b: Length, er: Ratio) -> Resistance
std.norms.ipc.high_speed_thermal.microstrip_er_eff(trace_width: Length, dielectric_h: Length, er: Ratio) -> Ratio
std.norms.ipc.high_speed_thermal.signal_prop_velocity(er_eff: Ratio) -> Velocity
std.norms.ipc.high_speed_thermal.signal_knee_freq(rise_time: Time) -> Frequency
std.norms.ipc.high_speed_thermal.crosstalk_3w_center_pitch(trace_width: Length) -> Length
std.norms.ipc.high_speed_thermal.crosstalk_3w_edge_gap(trace_width: Length) -> Length
std.norms.ipc.high_speed_thermal.via_stub_quarter_wave_freq(stub_length: Length, er: Ratio) -> Frequency
std.norms.ipc.high_speed_thermal.diff_pair_max_skew_length(max_skew_time: Time, er_eff: Ratio) -> Length
std.norms.ipc.high_speed_thermal.thermal_via_single_r(drill_dia: Length, plating_t: Length, board_t: Length) -> deg_k_per_w
std.norms.ipc.high_speed_thermal.thermal_via_array_r(single_r: deg_k_per_w, via_count: Count) -> deg_k_per_w
std.norms.ipc.high_speed_thermal.thermal_via_grid_density(via_count: Count, pad_area: Area) -> Ratio
std.norms.ipc.high_speed_thermal.copper_pour_min_area(power_diss: Power, delta_t: Temp, h_conv: w_per_m2k) -> Area
std.norms.ipc.high_speed_thermal.junction_temp_estimate(t_ambient: Temp, power_diss: Power, r_theta_ja: deg_k_per_w) -> Temp
std.norms.ipc.high_speed_thermal.impedance_within_ten_percent(z_actual: Resistance, target: ImpedanceTarget) per "IPC-2141A:2004#4.1.2"
std.norms.ipc.high_speed_thermal.microstrip_z0_on_target(trace_width: Length, copper_t: Length, dielectric_h: Length, er: Ratio, z_nom: Resistance) per "IPC-2141A:2004#4.2.1"
std.norms.ipc.high_speed_thermal.stripline_z0_on_target(trace_width: Length, copper_t: Length, plane_spacing_b: Length, er: Ratio, z_nom: Resistance) per "IPC-2141A:2004#4.2.2"
std.norms.ipc.high_speed_thermal.crosstalk_3w_rule(center_pitch: Length, trace_width: Length) per "IPC-2141A:2004#5.2.3"
std.norms.ipc.high_speed_thermal.crosstalk_5w_aggressor_rule(center_pitch: Length, trace_width: Length) per "IPC-2141A:2004#5.2.3"
std.norms.ipc.high_speed_thermal.via_stub_resonance_margin(stub_length: Length, er: Ratio, rise_time: Time) per "IPC-2141A:2004#6.3.1"
std.norms.ipc.high_speed_thermal.diff_pair_skew_matched(delta_len: Length, max_skew_time: Time, er_eff: Ratio) per "IPC-2141A:2004#5.4.1"
std.norms.ipc.high_speed_thermal.thermal_via_array_resistance_cap(drill_dia: Length, plating_t: Length, board_t: Length, via_count: Count, r_max: deg_k_per_w) per "IPC-2141A:2004#7.1"
std.norms.ipc.high_speed_thermal.thermal_via_density_min(via_count: Count, pad_area: Area) per "IPC-2141A:2004#7.2"
std.norms.ipc.high_speed_thermal.copper_pour_dissipation_ok(pour_area: Area, power_diss: Power, delta_t: Temp, h_conv: w_per_m2k) per "IPC-2141A:2004#7.3"
std.norms.ipc.high_speed_thermal.junction_temp_below_max(t_ambient: Temp, power_diss: Power, r_theta_ja: deg_k_per_w, t_j_max: Temp) per "IPC-2141A:2004#7.3"
std.norms.ipc.high_speed_thermal.microstrip_z0_decreases_with_width(width: Length in 0.1 mm..0.6 mm)
std.norms.ipc.high_speed_thermal.stripline_z0_decreases_with_width(width: Length in 0.1 mm..0.4 mm)
std.norms.ipc.high_speed_thermal.shorter_stub_raises_resonance(stub: Length in 0.2 mm..1.5 mm)
std.norms.ipc.high_speed_thermal.more_thermal_vias_lowers_resistance(n: Count in 4..32)
std.norms.ipc.high_speed_thermal.IpcHighSpeedThermalSpec per "IPC-2141A:2004#4.2"
std.norms.ipc.ipc.PcbLayerClass {Internal, ExternalUncoated, ExternalConformal}
std.norms.ipc.ipc.PollutionDegree {PD1, PD2, PD3, Deg1, Deg2, Deg3}
std.norms.ipc.ipc.MaterialGroup {GroupI, GroupII, GroupIIIa, GroupIIIb}
std.norms.ipc.ipc.ipc_2221b: NormStandard
std.norms.ipc.ipc.iec_60664_1_2020: NormStandard
std.norms.ipc.ipc.min_clearance_mm(v_peak: Voltage, layer_cls: PcbLayerClass) -> Length
std.norms.ipc.ipc.min_creepage_mm(v_rms: Voltage, pollution: PollutionDegree) -> Length
std.norms.ipc.ipc.min_cti_voltage(mat_group: MaterialGroup) -> Voltage
std.norms.ipc.ipc.min_creepage_with_material_mm(v_rms: Voltage, pollution: PollutionDegree, mat_group: MaterialGroup) -> Length
std.norms.ipc.ipc.conductor_clearance_internal(spacing: Length, v_peak: Voltage) per ipc_2221b.clause("Table-6-1")
std.norms.ipc.ipc.conductor_clearance_external(spacing: Length, v_peak: Voltage) per "IPC-2221B:2012#Table-6-1"
std.norms.ipc.ipc.creepage_pollution_deg2(creepage: Length, v_rms: Voltage) per iec_60664_1_2020.clause("5.2")
std.norms.ipc.ipc.creepage_group_iiia_deg2(creepage: Length, v_rms: Voltage) per iec_60664_1_2020.clause("5.2")
std.norms.ipc.ipc.thermal_via_pitch(pitch: Length) per ipc_2221b.clause("6.2")
std.norms.ipc.ipc.annular_ring_class3(ring: Length) per "IPC-2221B:2012#9.1.2"
std.norms.ipc.ipc.PcbClass3Spec per "IPC-2221B:2012#6.1"
std.norms.ipc.land_patterns.DensityLevel {LevelA, LevelB, LevelC}
std.norms.ipc.land_patterns.IpcPerfClass {Class1, Class2, Class3}
std.norms.ipc.land_patterns.PackageFamily {ChipPassive, SoicQfp, Bga, Connector}
std.norms.ipc.land_patterns.ipc_7351b_std: NormStandard
std.norms.ipc.land_patterns.ipc_6012e_std: NormStandard
std.norms.ipc.land_patterns.courtyard_excess(level: DensityLevel, family: PackageFamily) -> Length
std.norms.ipc.land_patterns.courtyard_span(max_body_or_pad_span: Length, level: DensityLevel, family: PackageFamily) -> Length
std.norms.ipc.land_patterns.min_annular_ring_external(cls: IpcPerfClass) -> Length
std.norms.ipc.land_patterns.min_annular_ring_internal(cls: IpcPerfClass) -> Length
std.norms.ipc.land_patterns.drill_aspect_ratio(board_thickness: Length, finished_hole_dia: Length) -> Ratio
std.norms.ipc.land_patterns.max_drill_aspect_ratio(cls: IpcPerfClass) -> Ratio
std.norms.ipc.land_patterns.min_solder_mask_web(cls: IpcPerfClass) -> Length
std.norms.ipc.land_patterns.min_copper_to_edge(is_internal: Bool) -> Length
std.norms.ipc.land_patterns.min_plated_copper_thickness(cls: IpcPerfClass) -> Length
std.norms.ipc.land_patterns.courtyard_clears_component(actual_courtyard: Length, max_body_or_pad_span: Length, level: DensityLevel, family: PackageFamily) per "IPC 7351B:2010#3.1.5"
std.norms.ipc.land_patterns.annular_ring_meets_class(ring: Length, cls: IpcPerfClass) per "IPC 6012E:2020#3.6.2"
std.norms.ipc.land_patterns.annular_ring_internal_meets_class(ring: Length, cls: IpcPerfClass) per "IPC 6012E:2020#3.6.2"
std.norms.ipc.land_patterns.drill_aspect_ratio_limit(board_thickness: Length, finished_hole_dia: Length, cls: IpcPerfClass) per "IPC 6012E:2020#3.6.3"
std.norms.ipc.land_patterns.solder_mask_web_min(web_width: Length, cls: IpcPerfClass) per "IPC 6012E:2020#3.8"
std.norms.ipc.land_patterns.copper_to_board_edge_min(clearance: Length, is_internal: Bool) per "IPC 6012E:2020#3.6.1"
std.norms.ipc.land_patterns.via_barrel_plating_min(plating_thickness: Length, cls: IpcPerfClass) per "IPC 6012E:2020#Table-3-4"
std.norms.ipc.land_patterns.density_a_ge_b_ge_c(is_bga: Bool)
std.norms.ipc.land_patterns.class3_annular_ring_ge_class1(is_external: Bool)
std.norms.ipc.land_patterns.IpcManufacturingSpec per "IPC 6012E:2020#3.6"
std.norms.ipc.trace_ampacity.TraceLayerPosition {InternalTrace, ExternalTrace}
std.norms.ipc.trace_ampacity.CopperWeight {HalfOz, OneOz, TwoOz, ThreeOz}
std.norms.ipc.trace_ampacity.ipc_2152_std: NormStandard
std.norms.ipc.trace_ampacity.copper_thickness(weight: CopperWeight) -> Length
std.norms.ipc.trace_ampacity.ipc_2152_k_factor(pos: TraceLayerPosition) -> Ratio
std.norms.ipc.trace_ampacity.trace_cross_section_area(width: Length, thickness: Length) -> Area
std.norms.ipc.trace_ampacity.trace_area_mil2(area: Area) -> Ratio
std.norms.ipc.trace_ampacity.trace_max_current(width: Length, thickness: Length, delta_t: Temp, pos: TraceLayerPosition) -> Current
std.norms.ipc.trace_ampacity.required_trace_area(current: Current, delta_t: Temp, pos: TraceLayerPosition) -> Area
std.norms.ipc.trace_ampacity.required_trace_width(current: Current, thickness: Length, delta_t: Temp, pos: TraceLayerPosition) -> Length
std.norms.ipc.trace_ampacity.trace_resistance(width: Length, thickness: Length, trace_len: Length, temp_rise: Temp) -> Resistance
std.norms.ipc.trace_ampacity.via_barrel_area(drill_dia: Length, plating_thickness: Length) -> Area
std.norms.ipc.trace_ampacity.via_max_current(drill_dia: Length, plating_thickness: Length, delta_t: Temp) -> Current
std.norms.ipc.trace_ampacity.k_per_w = 1 K/W
std.norms.ipc.trace_ampacity.via_thermal_resistance(drill_dia: Length, plating_thickness: Length, board_thickness: Length) -> k_per_w
std.norms.ipc.trace_ampacity.diff_pair_coupling_ratio(trace_width: Length, edge_gap: Length) -> Ratio
std.norms.ipc.trace_ampacity.trace_current_within_ampacity(load_current: Current, width: Length, thickness: Length, delta_t: Temp, pos: TraceLayerPosition) per "IPC 2152:2009#5.2"
std.norms.ipc.trace_ampacity.trace_temp_rise_limit(delta_t: Temp, max_rise: Temp) per "IPC 2152:2009#5.3"
std.norms.ipc.trace_ampacity.via_current_within_ampacity(via_current: Current, drill_dia: Length, plating_thickness: Length, delta_t: Temp) per "IPC 2152:2009#5.5"
std.norms.ipc.trace_ampacity.via_plating_thickness_min(plating_thickness: Length) per "IPC 2152:2009#5.5"
std.norms.ipc.trace_ampacity.diff_pair_edge_coupling_ratio(trace_width: Length, edge_gap: Length) per "IPC 2152:2009#6.1"
std.norms.ipc.trace_ampacity.diff_pair_impedance_tolerance(z_actual: Resistance, z_target: Resistance) per "IPC 2152:2009#6.1"
std.norms.ipc.trace_ampacity.external_carries_more_than_internal(width: Length in 0.1 mm..5.0 mm, delta_t: Temp in 5 K..40 K)
std.norms.ipc.trace_ampacity.wider_trace_carries_more_current(width: Length in 0.1 mm..4.0 mm)
std.norms.ipc.trace_ampacity.Ipc2152AmpacitySpec per "IPC 2152:2009#5.1"
std.norms.iso.bearings.IsoBearingType {Ball, Roller}
std.norms.iso.bearings.IsoLubrication {Grease, OilBath, OilMist}
std.norms.iso.bearings.iso_281_2007: NormStandard
std.norms.iso.bearings.iso_76_2006: NormStandard
std.norms.iso.bearings.iso_15_2017: NormStandard
std.norms.iso.bearings.iso_281_life_exponent(kind: IsoBearingType) -> Ratio
std.norms.iso.bearings.iso_281_equiv_dynamic_load(fr: Force, fa: Force, x_fac: Ratio, y_fac: Ratio) -> Force
std.norms.iso.bearings.iso_281_l10_mrev(dyn_c: Force, equiv_p: Force, kind: IsoBearingType) -> Ratio
std.norms.iso.bearings.iso_281_l10h_hours(dyn_c: Force, equiv_p: Force, speed: AngularVelocity, kind: IsoBearingType) -> Time
std.norms.iso.bearings.iso_281_reliability_a1(reliability_pct: Ratio) -> Ratio
std.norms.iso.bearings.iso_281_adjusted_l10(l10_mrev: Ratio, a1: Ratio, a_iso: Ratio) -> Ratio
std.norms.iso.bearings.iso_76_equiv_static_load(fr: Force, fa: Force, x0: Ratio, y0: Ratio) -> Force
std.norms.iso.bearings.iso_76_static_safety(c0: Force, p0: Force) -> Ratio
std.norms.iso.bearings.iso_76_static_ok(s0: Ratio, shock_or_smooth: Bool) -> Bool
std.norms.iso.bearings.iso_15_mean_dia(bore_d: Length, outer_d: Length) -> Length
std.norms.iso.bearings.iso_15_dn_factor(bore_d: Length, outer_d: Length, speed: AngularVelocity) -> Ratio
std.norms.iso.bearings.iso_15_dn_limit(lub: IsoLubrication, kind: IsoBearingType) -> Ratio
std.norms.iso.bearings.iso_15_boundary_valid(bore_d: Length, outer_d: Length, width_b: Length) -> Bool
std.norms.iso.bearings.iso_281_roller_exponent_exact() per "ISO 281:2007#5.2"
std.norms.iso.bearings.iso_281_ball_exponent_exact() per "ISO 281:2007#5.2"
std.norms.iso.bearings.iso_76_min_static_safety(c0: Force, p0: Force) per "ISO 76:2006#5"
std.norms.iso.bearings.iso_15_dn_within_limit(bore_d: Length, outer_d: Length, speed: AngularVelocity, lub: IsoLubrication, kind: IsoBearingType) per "ISO 15:2017#4"
std.norms.iso.bearings.roller_outlives_ball_when_c_exceeds_p(dyn_c: Force in 50 kN..200 kN, equiv_p: Force in 5 kN..30 kN) per "ISO 281:2007#5.2"
std.norms.iso.bearings.l10h_positive_over_range(c: Force in 20 kN..150 kN, p: Force in 2 kN..20 kN, w: AngularVelocity in 100 rpm..3600 rpm) per "ISO 281:2007#5.2"
std.norms.iso.bearings.static_equiv_at_least_radial(fr: Force in 1 kN..100 kN, fa: Force in 0 kN..50 kN) per "ISO 76:2006#4.2"
std.norms.iso.bearings.IsoBearingsSpec per "ISO 281:2007#5.2"
std.norms.iso.drafting.IsoSheetSize {A0, A1, A2, A3, A4}
std.norms.iso.drafting.IsoScale {Enlarge50_1, Enlarge20_1, Enlarge10_1, Enlarge5_1, Enlarge2_1, Full1_1, Reduce1_2, Reduce1_5, Reduce1_10, Reduce1_20, Reduce1_50, Reduce1_100}
std.norms.iso.drafting.IsoLineGroup {Group0_25, Group0_35, Group0_50, Group0_70, Group1_00, Group1_40, Group2_00}
std.norms.iso.drafting.IsoLetterHeight {Height2_5, Height3_5, Height5_0, Height7_0, Height10_0}
std.norms.iso.drafting.iso_216_2007: NormStandard
std.norms.iso.drafting.iso_5455_1979: NormStandard
std.norms.iso.drafting.iso_128_20_2022: NormStandard
std.norms.iso.drafting.iso_128_50_2001: NormStandard
std.norms.iso.drafting.iso_3098_2_2000: NormStandard
std.norms.iso.drafting.iso_129_1_2018: NormStandard
std.norms.iso.drafting.iso_216_width(size: IsoSheetSize) -> Length
std.norms.iso.drafting.iso_216_height(size: IsoSheetSize) -> Length
std.norms.iso.drafting.iso_216_area(size: IsoSheetSize) -> Area
std.norms.iso.drafting.iso_216_filing_margin(size: IsoSheetSize) -> Length
std.norms.iso.drafting.iso_216_border_margin(size: IsoSheetSize) -> Length
std.norms.iso.drafting.iso_5455_scale_factor(scale: IsoScale) -> Ratio
std.norms.iso.drafting.iso_5455_is_enlargement(scale: IsoScale) -> Bool
std.norms.iso.drafting.iso_5455_is_reduction(scale: IsoScale) -> Bool
std.norms.iso.drafting.iso_128_thick_width(grp: IsoLineGroup) -> Length
std.norms.iso.drafting.iso_128_thin_width(grp: IsoLineGroup) -> Length
std.norms.iso.drafting.iso_128_line_ratio_ok(thick: Length, thin: Length) -> Bool
std.norms.iso.drafting.iso_128_hatch_angle_ok(angle: Angle) -> Bool
std.norms.iso.drafting.iso_3098_letter_height(h: IsoLetterHeight) -> Length
std.norms.iso.drafting.iso_3098_stroke_width(h: IsoLetterHeight) -> Length
std.norms.iso.drafting.iso_3098_baseline_spacing(h: IsoLetterHeight) -> Length
std.norms.iso.drafting.iso_129_first_dim_gap(char_h: Length) -> Length
std.norms.iso.drafting.iso_129_parallel_dim_gap(char_h: Length) -> Length
std.norms.iso.drafting.iso_129_extension_overhang(thick_line: Length) -> Length
std.norms.iso.drafting.iso_128_hierarchy_exact(grp: IsoLineGroup) per "ISO 128-20:2022#5.2"
std.norms.iso.drafting.iso_216_a0_is_one_sqm() per "ISO 216:2007#3"
std.norms.iso.drafting.iso_3098_type_b_ratio(h: IsoLetterHeight) per "ISO 3098-2:2000#4"
std.norms.iso.drafting.first_dim_gap_exceeds_parallel(char_h: Length in 2.5 mm..10 mm) per "ISO 129-1:2018#6.2"
std.norms.iso.drafting.sheet_area_halves_per_step() per "ISO 216:2007#3"
std.norms.iso.drafting.IsoDraftingSpec per "ISO 128-20:2022#5.2"
std.norms.iso.drives_springs.IsoChainSize {Chain06B, Chain08B, Chain10B, Chain12B, Chain16B, Chain20B, Chain24B}
std.norms.iso.drives_springs.IsoSyncBeltPitch {MXL, XL, L, H, XH, XXH}
std.norms.iso.drives_springs.IsoSpringEnd {Plain, PlainGround, Closed, ClosedGround}
std.norms.iso.drives_springs.IsoSpringRate = 1 N / 1 mm
std.norms.iso.drives_springs.iso_606_2015: NormStandard
std.norms.iso.drives_springs.iso_4184_1992: NormStandard
std.norms.iso.drives_springs.iso_5296_1_2012: NormStandard
std.norms.iso.drives_springs.iso_2162_1_1993: NormStandard
std.norms.iso.drives_springs.iso_26909_2009: NormStandard
std.norms.iso.drives_springs.iso_606_pitch(size: IsoChainSize) -> Length
std.norms.iso.drives_springs.iso_606_roller_dia(size: IsoChainSize) -> Length
std.norms.iso.drives_springs.iso_606_inner_width(size: IsoChainSize) -> Length
std.norms.iso.drives_springs.iso_606_breaking_load(size: IsoChainSize) -> Force
std.norms.iso.drives_springs.iso_606_min_sprocket_teeth() -> Count
std.norms.iso.drives_springs.iso_606_sprocket_pitch_dia(size: IsoChainSize, teeth: Count) -> Length
std.norms.iso.drives_springs.iso_606_chain_speed(size: IsoChainSize, teeth: Count, omega: AngularVelocity) -> Velocity
std.norms.iso.drives_springs.iso_606_working_load(power: Power, speed: Velocity) -> Force
std.norms.iso.drives_springs.iso_606_static_safety(size: IsoChainSize, working_load: Force) -> Ratio
std.norms.iso.drives_springs.iso_606_sprocket_teeth_ok(teeth: Count) -> Bool
std.norms.iso.drives_springs.iso_4184_max_belt_velocity() -> Velocity
std.norms.iso.drives_springs.iso_4184_min_wrap_angle() -> Angle
std.norms.iso.drives_springs.iso_4184_belt_velocity(pulley_dia: Length, omega: AngularVelocity) -> Velocity
std.norms.iso.drives_springs.iso_4184_belt_speed_ok(pulley_dia: Length, omega: AngularVelocity) -> Bool
std.norms.iso.drives_springs.iso_4184_wrap_angle_small(large_dia: Length, small_dia: Length, center_dist: Length) -> Angle
std.norms.iso.drives_springs.iso_4184_wrap_angle_ok(wrap: Angle) -> Bool
std.norms.iso.drives_springs.iso_4184_capstan_ratio(mu: Ratio, wrap_angle: Angle) -> Ratio
std.norms.iso.drives_springs.iso_4184_tight_tension(ft: Force, mu: Ratio, wrap_angle: Angle) -> Force
std.norms.iso.drives_springs.iso_5296_pitch_mm(code: IsoSyncBeltPitch) -> Length
std.norms.iso.drives_springs.iso_5296_pulley_pitch_dia(code: IsoSyncBeltPitch, teeth: Count) -> Length
std.norms.iso.drives_springs.iso_5296_belt_velocity_ok(code: IsoSyncBeltPitch, teeth: Count, omega: AngularVelocity) -> Bool
std.norms.iso.drives_springs.iso_2162_spring_index(mean_dia: Length, wire_dia: Length) -> Ratio
std.norms.iso.drives_springs.iso_2162_spring_rate(shear_mod: Stress, wire_dia: Length, mean_dia: Length, active_coils: Ratio) -> IsoSpringRate
std.norms.iso.drives_springs.iso_2162_wahl_factor(spring_index: Ratio) -> Ratio
std.norms.iso.drives_springs.iso_2162_shear_stress(load: Force, mean_dia: Length, wire_dia: Length) -> Stress
std.norms.iso.drives_springs.iso_2162_deflection(load: Force, rate: IsoSpringRate) -> Length
std.norms.iso.drives_springs.iso_2162_solid_height(wire_dia: Length, total_coils: Ratio, end_style: IsoSpringEnd) -> Length
std.norms.iso.drives_springs.iso_2162_solid_clearance_ok(free_len: Length, work_defl: Length, solid_height: Length, min_clearance: Length) -> Bool
std.norms.iso.drives_springs.iso_606_pitch_ordered() per "ISO 606:2015#Table-1"
std.norms.iso.drives_springs.iso_606_breaking_load_ordered() per "ISO 606:2015#Table-1"
std.norms.iso.drives_springs.iso_606_roller_lt_pitch(size: IsoChainSize) per "ISO 606:2015#Table-1"
std.norms.iso.drives_springs.iso_606_teeth_floor(teeth: Count) per "ISO 606:2015#6"
std.norms.iso.drives_springs.iso_5296_pitch_ordered() per "ISO 5296-1:2012#Table-1"
std.norms.iso.drives_springs.iso_4184_wrap_floor(wrap: Angle) per "ISO 4184:1992#5"
std.norms.iso.drives_springs.wahl_always_above_unity(c: Ratio in 4.0..16.0) per "ISO 26909:2009#4"
std.norms.iso.drives_springs.spring_rate_grows_with_wire_dia(d: Length in 1.5 mm..6 mm) per "ISO 2162-1:1993#5"
std.norms.iso.drives_springs.capstan_ratio_exceeds_unity(mu: Ratio in 0.2..0.5, wrap: Angle in 120 deg..200 deg) per "ISO 4184:1992#5"
std.norms.iso.drives_springs.belt_tight_exceeds_tangential(ft: Force in 100 N..5000 N) per "ISO 4184:1992#5"
std.norms.iso.drives_springs.IsoDrivesSpringsSpec per "ISO 606:2015#6"
std.norms.iso.fasteners.IsoThreadSize {M2, M2_5, M3, M4, M5, M6, M8, M10, M12, M16, M20, M24, M30, M36}
std.norms.iso.fasteners.IsoBoltClass {Class4_6, Class5_8, Class8_8, Class10_9, Class12_9}
std.norms.iso.fasteners.iso_261_1998: NormStandard
std.norms.iso.fasteners.iso_262_1998: NormStandard
std.norms.iso.fasteners.iso_898_1_2013: NormStandard
std.norms.iso.fasteners.iso_2491_1974: NormStandard
std.norms.iso.fasteners.iso_262_nominal_dia(size: IsoThreadSize) -> Length
std.norms.iso.fasteners.iso_262_coarse_pitch(size: IsoThreadSize) -> Length
std.norms.iso.fasteners.iso_261_pitch_dia(nominal_d: Length, pitch: Length) -> Length
std.norms.iso.fasteners.iso_261_minor_dia(nominal_d: Length, pitch: Length) -> Length
std.norms.iso.fasteners.iso_898_tensile_stress_area(nominal_d: Length, pitch: Length) -> Area
std.norms.iso.fasteners.iso_898_uts(cls: IsoBoltClass) -> Stress
std.norms.iso.fasteners.iso_898_yield_stress(cls: IsoBoltClass) -> Stress
std.norms.iso.fasteners.iso_898_proof_stress(cls: IsoBoltClass) -> Stress
std.norms.iso.fasteners.iso_898_preload_force(size: IsoThreadSize, cls: IsoBoltClass, util_ratio: Ratio) -> Force
std.norms.iso.fasteners.iso_898_tightening_torque(nut_factor_k: Ratio, preload: Force, nominal_d: Length) -> Torque
std.norms.iso.fasteners.iso_898_utilization(preload: Force, area_s: Area, proof_stress: Stress) -> Ratio
std.norms.iso.fasteners.iso_key_width(shaft_d: Length) -> Length
std.norms.iso.fasteners.iso_key_height(shaft_d: Length) -> Length
std.norms.iso.fasteners.iso_key_hub_depth(shaft_d: Length) -> Length
std.norms.iso.fasteners.iso_key_tangential_force(torque: Torque, shaft_d: Length) -> Force
std.norms.iso.fasteners.iso_key_shear_stress(ft: Force, width: Length, key_len: Length) -> Stress
std.norms.iso.fasteners.iso_key_bearing_stress(ft: Force, hub_depth: Length, key_len: Length) -> Stress
std.norms.iso.fasteners.iso_898_proof_below_yield(cls: IsoBoltClass) per "ISO 898-1:2013#Table-3"
std.norms.iso.fasteners.iso_key_width_ge_height(shaft_d: Length) per "ISO 2491:1974#4"
std.norms.iso.fasteners.preload_scales_with_utilization(size: IsoThreadSize, cls: IsoBoltClass) per "ISO 898-1:2013#9.1"
std.norms.iso.fasteners.tightening_torque_positive(k: Ratio in 0.12..0.28, fp: Force in 1 kN..150 kN, d: Length in 4 mm..36 mm) per "ISO 898-1:2013#9.1"
std.norms.iso.fasteners.key_bearing_exceeds_shear_when_narrow(ft: Force in 1 kN..60 kN, shaft_d: Length in 20 mm..90 mm, len: Length in 20 mm..140 mm) per "ISO 2491:1974#4"
std.norms.iso.fasteners.IsoFastenersSpec per "ISO 898-1:2013#Table-3"
std.norms.iso.fits.IsoItGrade {IT5, IT6, IT7, IT8, IT9, IT10, IT11, IT12, IT13, IT14, IT15, IT16}
std.norms.iso.fits.IsoHoleFit {HoleH7, HoleH8, HoleH14}
std.norms.iso.fits.IsoShaftFit {ShaftF7, ShaftG6, ShaftH6, ShaftH14, ShaftJs6, ShaftK6, ShaftM6, ShaftP6}
std.norms.iso.fits.IsoGeomTolClass {ClassH, ClassK, ClassL}
std.norms.iso.fits.IsoTolKind {Linear, ExternalRadius, Angular}
std.norms.iso.fits.IsoGeneralLinearClass {FineF, MediumM, CoarseC, VeryCoarseV}
std.norms.iso.fits.iso_286_1_2010: NormStandard
std.norms.iso.fits.iso_2768_2_1989: NormStandard
std.norms.iso.fits.iso_286_geom_mean_dia(nominal: Length) -> Length
std.norms.iso.fits.iso_286_tol_unit_um(nominal: Length) -> Length
std.norms.iso.fits.iso_286_it_multiplier(grade: IsoItGrade) -> Ratio
std.norms.iso.fits.iso_286_it_value(nominal: Length, grade: IsoItGrade) -> Length
std.norms.iso.fits.iso_hole_upper_dev(nominal: Length, hole: IsoHoleFit) -> Length
std.norms.iso.fits.iso_hole_lower_dev(nominal: Length, hole: IsoHoleFit) -> Length
std.norms.iso.fits.iso_shaft_upper_dev(nominal: Length, shaft: IsoShaftFit) -> Length
std.norms.iso.fits.iso_shaft_lower_dev(nominal: Length, shaft: IsoShaftFit) -> Length
std.norms.iso.fits.iso_fit_min_clearance(nominal: Length, hole: IsoHoleFit, shaft: IsoShaftFit) -> Length
std.norms.iso.fits.iso_fit_max_clearance(nominal: Length, hole: IsoHoleFit, shaft: IsoShaftFit) -> Length
std.norms.iso.fits.iso_fit_is_clearance(nominal: Length, hole: IsoHoleFit, shaft: IsoShaftFit) -> Bool
std.norms.iso.fits.iso_fit_is_interference(nominal: Length, hole: IsoHoleFit, shaft: IsoShaftFit) -> Bool
std.norms.iso.fits.iso_fit_is_transition(nominal: Length, hole: IsoHoleFit, shaft: IsoShaftFit) -> Bool
std.norms.iso.fits.iso_fit_classify(nominal: Length, hole: IsoHoleFit, shaft: IsoShaftFit) -> FitCategory
std.norms.iso.fits.iso_2768_linear_tol(nominal: Length, cls: IsoGeneralLinearClass) -> Length
std.norms.iso.fits.iso_2768_2_flatness_tol(nominal: Length, cls: IsoGeomTolClass) -> Length
std.norms.iso.fits.iso_2768_2_perp_tol(shorter_side: Length, cls: IsoGeomTolClass) -> Length
std.norms.iso.fits.iso_286_tol_unit_positive(nominal: Length) per "ISO 286-1:2010#4.2.2"
std.norms.iso.fits.iso_2768_2_class_ordered(nominal: Length) per "ISO 2768-2:1989#Table-1"
std.norms.iso.fits.h7_g6_always_clearance(d: Length in 1 mm..120 mm) per "ISO 286-2:2010#Table-1"
std.norms.iso.fits.h7_f7_always_clearance(d: Length in 1 mm..120 mm) per "ISO 286-2:2010#Table-1"
std.norms.iso.fits.h7_h6_always_clearance(d: Length in 1 mm..120 mm) per "ISO 286-2:2010#Table-1"
std.norms.iso.fits.it_multiplier_monotonic(d: Length in 1 mm..500 mm) per "ISO 286-1:2010#Table-2"
std.norms.iso.fits.iso_2768_linear_ordered(d: Length in 1 mm..2000 mm) per "ISO 2768-1:1989#Table-1"
std.norms.iso.fits.IsoFitsSpec per "ISO 286-1:2010#4.2.2"
std.norms.iso.fluid_power.IsoHydPressureSeries {Pn6_3, Pn10, Pn16, Pn25, Pn31_5, Pn40}
std.norms.iso.fluid_power.IsoLineKind {Suction, Return, Pressure}
std.norms.iso.fluid_power.IsoRodEndCondition {FixedFixed, FixedPinned, PinnedPinned, FixedFree}
std.norms.iso.fluid_power.IsoFluidType {MineralOil, WaterGlycol, SyntheticEster, HighWaterBase}
std.norms.iso.fluid_power.IsoCleanlinessTarget {ServoValve, ProportionalValve, PistonPump, GearPump, GeneralSystem}
std.norms.iso.fluid_power.IsoFlowRate = 1 m^3 / 1 s
std.norms.iso.fluid_power.iso_4413_2010: NormStandard
std.norms.iso.fluid_power.iso_4414_2010: NormStandard
std.norms.iso.fluid_power.iso_4406_2021: NormStandard
std.norms.iso.fluid_power.iso_4413_nominal_pressure(series: IsoHydPressureSeries) -> Pressure
std.norms.iso.fluid_power.iso_4413_max_line_velocity(line: IsoLineKind) -> Velocity
std.norms.iso.fluid_power.iso_4413_line_velocity(flow: IsoFlowRate, inner_dia: Length) -> Velocity
std.norms.iso.fluid_power.iso_4413_line_velocity_ok(flow: IsoFlowRate, inner_dia: Length, line: IsoLineKind) -> Bool
std.norms.iso.fluid_power.iso_4413_min_line_dia(flow: IsoFlowRate, line: IsoLineKind) -> Length
std.norms.iso.fluid_power.iso_4413_bore_area(bore_dia: Length) -> Area
std.norms.iso.fluid_power.iso_4413_annulus_area(bore_dia: Length, rod_dia: Length) -> Area
std.norms.iso.fluid_power.iso_4413_cylinder_push_force(pressure: Pressure, bore_dia: Length, mech_eff: Ratio) -> Force
std.norms.iso.fluid_power.iso_4413_cylinder_pull_force(pressure: Pressure, bore_dia: Length, rod_dia: Length, mech_eff: Ratio) -> Force
std.norms.iso.fluid_power.iso_4413_rod_second_moment(rod_dia: Length) -> SecondMomentArea
std.norms.iso.fluid_power.iso_4413_buckling_k_factor(cond: IsoRodEndCondition) -> Ratio
std.norms.iso.fluid_power.iso_4413_euler_buckling_load(youngs: Stress, rod_dia: Length, stroke_len: Length, cond: IsoRodEndCondition) -> Force
std.norms.iso.fluid_power.iso_4413_buckling_safety(youngs: Stress, rod_dia: Length, stroke_len: Length, cond: IsoRodEndCondition, axial_load: Force) -> Ratio
std.norms.iso.fluid_power.iso_4413_min_buckling_sf() -> Ratio
std.norms.iso.fluid_power.iso_4413_buckling_ok(youngs: Stress, rod_dia: Length, stroke_len: Length, cond: IsoRodEndCondition, axial_load: Force) -> Bool
std.norms.iso.fluid_power.iso_4413_bulk_modulus(fluid: IsoFluidType) -> Stress
std.norms.iso.fluid_power.iso_4413_fluid_compression(volume: Volume, delta_p: Pressure, bulk_modulus: Stress) -> Volume
std.norms.iso.fluid_power.iso_4413_hydraulic_power(pressure: Pressure, flow: IsoFlowRate) -> Power
std.norms.iso.fluid_power.iso_4413_relief_pressure_cap(nominal_p: Pressure) -> Pressure
std.norms.iso.fluid_power.iso_4414_max_operating_pressure() -> Pressure
std.norms.iso.fluid_power.iso_4414_burst_pressure_min(design_p: Pressure) -> Pressure
std.norms.iso.fluid_power.iso_4414_pneumatic_force(pressure: Pressure, bore_dia: Length, eff: Ratio) -> Force
std.norms.iso.fluid_power.iso_4414_pressure_ok(operating_p: Pressure) -> Bool
std.norms.iso.fluid_power.iso_4406_limit_4um(target: IsoCleanlinessTarget) -> Count
std.norms.iso.fluid_power.iso_4406_limit_6um(target: IsoCleanlinessTarget) -> Count
std.norms.iso.fluid_power.iso_4406_limit_14um(target: IsoCleanlinessTarget) -> Count
std.norms.iso.fluid_power.iso_4406_cleanliness_ok(c4: Count, c6: Count, c14: Count, target: IsoCleanlinessTarget) -> Bool
std.norms.iso.fluid_power.iso_4413_velocities_ordered() per "ISO 4413:2010#5.4"
std.norms.iso.fluid_power.iso_4413_pressures_ordered() per "ISO 4413:2010#5.4"
std.norms.iso.fluid_power.iso_4413_buckling_sf_min(sf: Ratio) per "ISO 4413:2010#5.4.5"
std.norms.iso.fluid_power.iso_4406_limits_descending(target: IsoCleanlinessTarget) per "ISO 4406:2021#4"
std.norms.iso.fluid_power.iso_4413_bulk_modulus_positive(fluid: IsoFluidType) per "ISO 4413:2010#5.4"
std.norms.iso.fluid_power.push_exceeds_pull(p: Pressure in 5 MPa..30 MPa) per "ISO 4413:2010#5.4.5"
std.norms.iso.fluid_power.longer_stroke_lowers_buckling(stroke: Length in 200 mm..1500 mm) per "ISO 4413:2010#5.4.5"
std.norms.iso.fluid_power.pneumatic_burst_above_design(p: Pressure in 0.2 MPa..1.0 MPa) per "ISO 4414:2010#5.4"
std.norms.iso.fluid_power.relief_cap_above_nominal(p: Pressure in 6.3 MPa..40 MPa) per "ISO 4413:2010#5.4.3"
std.norms.iso.fluid_power.IsoFluidPowerSpec per "ISO 4413:2010#5.4"
std.norms.iso.gdt.GdtCategory {Form, Orientation, Location, Runout}
std.norms.iso.gdt.IsoSurfaceGrade {N1, N2, N3, N4, N5, N6, N7, N8, N9, N10, N11, N12}
std.norms.iso.gdt.IsoMachiningProcess {Lapping, Honing, Grinding, Reaming, FineTurning, Milling, Sawing, SandCasting}
std.norms.iso.gdt.iso_2692_2021: NormStandard
std.norms.iso.gdt.iso_5459_2011: NormStandard
std.norms.iso.gdt.iso_1101_category(kind: GdtCharacteristic) -> GdtCategory
std.norms.iso.gdt.iso_1101_requires_datum(kind: GdtCharacteristic) -> Bool
std.norms.iso.gdt.iso_1101_zone_valid(tol: Length) -> Bool
std.norms.iso.gdt.iso_2692_mmc_bonus_hole(actual_size: Length, mmc_size: Length) -> Length
std.norms.iso.gdt.iso_2692_mmc_bonus_shaft(actual_size: Length, mmc_size: Length) -> Length
std.norms.iso.gdt.iso_2692_lmc_bonus_hole(actual_size: Length, lmc_size: Length) -> Length
std.norms.iso.gdt.iso_2692_lmc_bonus_shaft(actual_size: Length, lmc_size: Length) -> Length
std.norms.iso.gdt.iso_2692_effective_tol(base_tol: Length, bonus: Length) -> Length
std.norms.iso.gdt.iso_2692_virtual_condition_hole(mmc_size: Length, geom_tol: Length, mod_kind: MaterialMod) -> Length
std.norms.iso.gdt.iso_2692_virtual_condition_shaft(mmc_size: Length, geom_tol: Length, mod_kind: MaterialMod) -> Length
std.norms.iso.gdt.iso_5459_datum_count_ok(kind: GdtCharacteristic, datum_count: Count) -> Bool
std.norms.iso.gdt.iso_5459_datum_order_ok(primary_id: Count, secondary_id: Count, tertiary_id: Count) -> Bool
std.norms.iso.gdt.iso_5459_dof_locked(axis: DatumAxis) -> Count
std.norms.iso.gdt.iso_21920_ra_grade_max(grade: IsoSurfaceGrade) -> Length
std.norms.iso.gdt.iso_21920_rz_from_ra_min(ra: Length) -> Length
std.norms.iso.gdt.iso_21920_rz_from_ra_typ(ra: Length) -> Length
std.norms.iso.gdt.iso_21920_rz_from_ra_max(ra: Length) -> Length
std.norms.iso.gdt.iso_21920_process_ra_min(proc: IsoMachiningProcess) -> Length
std.norms.iso.gdt.iso_21920_process_ra_max(proc: IsoMachiningProcess) -> Length
std.norms.iso.gdt.iso_21920_process_capable(proc: IsoMachiningProcess, target_ra: Length) -> Bool
std.norms.iso.gdt.iso_1101_datum_required_for_position(datum_count: Count) per "ISO 1101:2017#8.2.2"
std.norms.iso.gdt.iso_2692_bonus_non_negative(actual_size: Length, mmc_size: Length) per "ISO 2692:2021#4.1"
std.norms.iso.gdt.iso_5459_full_frame_six_dof() per "ISO 5459:2011#5.2"
std.norms.iso.gdt.iso_21920_ra_within_standard(ra: Length) per "ISO 21920-1:2021#5.2"
std.norms.iso.gdt.mmc_effective_tol_grows(base_tol: Length in 0.01 mm..1.0 mm, actual: Length in 20 mm..21 mm) per "ISO 2692:2021#4.2"
std.norms.iso.gdt.virtual_condition_hole_smaller_at_mmc(mmc: Length in 10 mm..100 mm, tol: Length in 0.01 mm..0.5 mm) per "ISO 2692:2021#4.3"
std.norms.iso.gdt.rz_band_ordered(ra: Length in 0.05 um..25 um) per "ISO 21920-1:2021#5.3"
std.norms.iso.gdt.IsoGdtSpec per "ISO 1101:2017#8.2.2"
std.norms.iso.gears.IsoGearGrade {Grade4, Grade5, Grade6, Grade7, Grade8, Grade9, Grade10}
std.norms.iso.gears.iso_53_1_1998: NormStandard
std.norms.iso.gears.iso_1328_1_2013: NormStandard
std.norms.iso.gears.iso_6336_2_2019: NormStandard
std.norms.iso.gears.iso_6336_3_2019: NormStandard
std.norms.iso.gears.iso_14521_2010: NormStandard
std.norms.iso.gears.iso_53_pressure_angle() -> Angle
std.norms.iso.gears.iso_53_addendum(module: Length) -> Length
std.norms.iso.gears.iso_53_dedendum(module: Length) -> Length
std.norms.iso.gears.iso_53_bottom_clearance(module: Length) -> Length
std.norms.iso.gears.iso_53_min_teeth_undercut(helix: Angle) -> Ratio
std.norms.iso.gears.iso_53_pitch_dia(module: Length, teeth: Count, helix: Angle) -> Length
std.norms.iso.gears.iso_53_center_distance(module: Length, z1: Count, z2: Count, helix: Angle) -> Length
std.norms.iso.gears.iso_1328_grade_factor(grade: IsoGearGrade) -> Ratio
std.norms.iso.gears.iso_1328_single_pitch_tol(module: Length, pitch_dia: Length, grade: IsoGearGrade) -> Length
std.norms.iso.gears.iso_1328_profile_total_tol(module: Length, pitch_dia: Length, grade: IsoGearGrade) -> Length
std.norms.iso.gears.iso_1328_helix_total_tol(face_width: Length, pitch_dia: Length, grade: IsoGearGrade) -> Length
std.norms.iso.gears.iso_6336_tangential_force(torque: Torque, pitch_dia: Length) -> Force
std.norms.iso.gears.iso_6336_elastic_factor_sq(e1: Stress, nu1: Ratio, e2: Stress, nu2: Ratio) -> Stress
std.norms.iso.gears.iso_6336_contact_stress(ft: Force, face_width: Length, pinion_dia: Length, gear_ratio_u: Ratio, z_h: Ratio, z_e_sq: Stress, z_eps: Ratio, k_load: Ratio) -> Stress
std.norms.iso.gears.iso_6336_contact_safety(sigma_h_lim: Stress, z_n: Ratio, sigma_h: Stress) -> Ratio
std.norms.iso.gears.iso_6336_bending_stress(ft: Force, face_width: Length, module: Length, y_f: Ratio, y_s: Ratio, y_beta: Ratio, k_load: Ratio) -> Stress
std.norms.iso.gears.iso_6336_bending_safety(sigma_f_lim: Stress, y_nt: Ratio, sigma_f: Stress) -> Ratio
std.norms.iso.gears.iso_14521_worm_lead_angle(module: Length, starts: Count, ref_dia: Length) -> Angle
std.norms.iso.gears.iso_14521_worm_efficiency(lead_angle: Angle, friction_angle: Angle) -> Ratio
std.norms.iso.gears.iso_14521_self_locking(lead_angle: Angle, friction_angle: Angle) -> Bool
std.norms.iso.gears.iso_53_undercut_limit_spur(z: Count) per "ISO 53-1:1998#4"
std.norms.iso.gears.iso_1328_grade_monotonic(m: Length, d: Length) per "ISO 1328-1:2013#6"
std.norms.iso.gears.iso_6336_sh_min(sh: Ratio) per "ISO 6336-2:2019#4.1"
std.norms.iso.gears.iso_6336_sf_min(sf: Ratio) per "ISO 6336-3:2019#4.1"
std.norms.iso.gears.helical_reduces_min_teeth(helix: Angle in 5 deg..35 deg) per "ISO 53-1:1998#4"
std.norms.iso.gears.contact_stress_grows_with_load(ft: Force in 500 N..20000 N) per "ISO 6336-2:2019#5"
std.norms.iso.gears.worm_efficiency_bounded(gamma: Angle in 5 deg..30 deg, rho: Angle in 1 deg..8 deg) per "ISO 14521:2010#7.2"
std.norms.iso.gears.IsoGearsSpec per "ISO 53-1:1998#4"
std.norms.iso.iso.IsoTolClass {Fine, Medium, Coarse, VeryCoarse}
std.norms.iso.iso.IsoProjection {FirstAngle, ThirdAngle}
std.norms.iso.iso.IsoFitClass {H7g6, H7h6, H7k6, H7p6}
std.norms.iso.iso.IsoPrinciple {Independency, EnvelopeE}
std.norms.iso.iso.IsoZone {Diametral, CombinedCZ, UnequalUZ}
std.norms.iso.iso.iso_286_2_2010: NormStandard
std.norms.iso.iso.iso_2768_1_1989: NormStandard
std.norms.iso.iso.iso_128_30_2001: NormStandard
std.norms.iso.iso.iso_1101_2017: NormStandard
std.norms.iso.iso.iso_8015_2011: NormStandard
std.norms.iso.iso.iso_21920_1_2021: NormStandard
std.norms.iso.iso.IsoDrawing: DrawingCode
std.norms.iso.iso.Iso2768mK: DrawingCode
std.norms.iso.iso.Iso2768fH: DrawingCode
std.norms.iso.iso.iso_ref(code: Text, edition: Text, clause: Text) -> NormRef
std.norms.iso.iso.iso_default_principle() -> IsoPrinciple
std.norms.iso.iso.iso_fit_h7_k6(nominal: Length) -> Length
std.norms.iso.iso.iso_h7_upper_um(nominal: Length) -> Length
std.norms.iso.iso.iso_h7_lower_um(nominal: Length) -> Length
std.norms.iso.iso.iso_k6_upper_um(nominal: Length) -> Length
std.norms.iso.iso.iso_k6_lower_um(nominal: Length) -> Length
std.norms.iso.iso.iso_g6_upper_um(nominal: Length) -> Length
std.norms.iso.iso.iso_g6_lower_um(nominal: Length) -> Length
std.norms.iso.iso.fit_min_clearance(hole_lower: Length, shaft_upper: Length) -> Length
std.norms.iso.iso.fit_max_clearance(hole_upper: Length, shaft_lower: Length) -> Length
std.norms.iso.iso.iso_fit_category(nominal: Length, fit: IsoFitClass) -> FitCategory
std.norms.iso.iso.iso_general_tol_mm(nominal: Length, tol_class: IsoTolClass) -> Length
std.norms.iso.iso.iso_ra_in_band(ra: Length, min_ra: Length, max_ra: Length) -> Bool
std.norms.iso.iso.iso_rz_in_band(rz: Length, min_rz: Length, max_rz: Length) -> Bool
std.norms.iso.iso.fit_in_iso_286_range(nominal: Length) per "ISO 286-2:2010#Table-1"
std.norms.iso.iso.general_tol_positive(tol: Length) per iso_2768_1_1989.clause("Table-1")
std.norms.iso.iso.drawing_line_group(width: Length) per iso_128_30_2001.clause("4.2")
std.norms.iso.iso.iso_gdt_zone_tol(tol: Length) per iso_1101_2017.clause("8.2.2")
std.norms.iso.iso.iso_8015_default_independency(principle: IsoPrinciple) per iso_8015_2011.clause("5.1")
std.norms.iso.iso.iso_surface_roughness_ra(ra: Length) per iso_21920_1_2021.clause("5.2")
std.norms.iso.iso.iso_surface_roughness_rz(rz: Length) per iso_21920_1_2021.clause("5.3")
std.norms.iso.iso.IsoMechanicalSpec per "ISO 286-2:2010#4.1"
std.norms.iso.materials.IsoMaterial {C45, Alloy40Cr, Alloy42CrMo4, EN_GJL_150, EN_GJL_200, CuSn10P, Al6061_T6, Al7075_T6, Ti6Al4V, SS316L}
std.norms.iso.materials.iso_683_1_2018: NormStandard
std.norms.iso.materials.iso_185_2020: NormStandard
std.norms.iso.materials.iso_1338_1977: NormStandard
std.norms.iso.materials.iso_6361_2_2014: NormStandard
std.norms.iso.materials.iso_5832_3_2021: NormStandard
std.norms.iso.materials.iso_15510_2014: NormStandard
std.norms.iso.materials.iso_mat_density(mat: IsoMaterial) -> Density
std.norms.iso.materials.iso_mat_youngs_modulus(mat: IsoMaterial) -> Stress
std.norms.iso.materials.iso_mat_poissons_ratio(mat: IsoMaterial) -> Ratio
std.norms.iso.materials.iso_mat_shear_modulus(mat: IsoMaterial) -> Stress
std.norms.iso.materials.iso_mat_yield_stress(mat: IsoMaterial) -> Stress
std.norms.iso.materials.iso_mat_uts(mat: IsoMaterial) -> Stress
std.norms.iso.materials.iso_mat_allow_bending(mat: IsoMaterial) -> Stress
std.norms.iso.materials.iso_mat_allow_contact(mat: IsoMaterial) -> Stress
std.norms.iso.materials.iso_mat_is_ductile(mat: IsoMaterial) -> Bool
std.norms.iso.materials.iso_mat_allow_stress(mat: IsoMaterial, safety_factor: Ratio) -> Stress
std.norms.iso.materials.iso_mat_allow_shear_stress(mat: IsoMaterial, safety_factor: Ratio) -> Stress
std.norms.iso.materials.iso_mat_uts_ge_yield(mat: IsoMaterial) per "ISO 683-1:2018#Table-5"
std.norms.iso.materials.iso_mat_contact_gt_bending(mat: IsoMaterial) per "ISO 683-1:2018#Table-5"
std.norms.iso.materials.alloy_steel_stronger_than_c45() per "ISO 683-1:2018#Table-5"
std.norms.iso.materials.shear_modulus_below_youngs(mat: IsoMaterial) per "ISO 683-1:2018#Table-5"
std.norms.iso.materials.titanium_lighter_than_steel() per "ISO 5832-3:2021#4"
std.norms.iso.materials.IsoMaterialsSpec per "ISO 683-1:2018#Table-5"
std.norms.iso.robotics.IsoRobotOpMode {Automatic, ManualReducedSpeed, ManualHighSpeed}
std.norms.iso.robotics.IsoBodyRegion {SkullForehead, Chest, UpperArm, LowerArm, HandPalm, FingerIndex}
std.norms.iso.robotics.IsoWristFlange {Flange31_5, Flange40, Flange50, Flange63, Flange80, Flange100, Flange125, Flange160}
std.norms.iso.robotics.IsoStiffness = 1 N / 1 m
std.norms.iso.robotics.iso_10218_1_2011: NormStandard
std.norms.iso.robotics.iso_10218_2_2011: NormStandard
std.norms.iso.robotics.iso_ts_15066_2016: NormStandard
std.norms.iso.robotics.iso_9409_1_2004: NormStandard
std.norms.iso.robotics.iso_9283_1998: NormStandard
std.norms.iso.robotics.iso_10218_reduced_speed_cap() -> Velocity
std.norms.iso.robotics.iso_10218_stopping_distance(speed: Velocity, reaction_time: Time, decel: Accel) -> Length
std.norms.iso.robotics.iso_10218_protective_sep_distance(robot_speed: Velocity, human_speed: Velocity, stop_time: Time, reach_margin: Length) -> Length
std.norms.iso.robotics.iso_10218_mode_speed_ok(mode: IsoRobotOpMode, tcp_speed: Velocity) -> Bool
std.norms.iso.robotics.iso_15066_quasistatic_force_cap(region: IsoBodyRegion) -> Force
std.norms.iso.robotics.iso_15066_transient_force_cap(region: IsoBodyRegion) -> Force
std.norms.iso.robotics.iso_15066_quasistatic_pressure_cap(region: IsoBodyRegion) -> Pressure
std.norms.iso.robotics.iso_15066_transient_pressure_cap(region: IsoBodyRegion) -> Pressure
std.norms.iso.robotics.iso_15066_body_stiffness(region: IsoBodyRegion) -> IsoStiffness
std.norms.iso.robotics.iso_15066_effective_mass(robot_eff_mass: Mass, body_eff_mass: Mass) -> Mass
std.norms.iso.robotics.iso_15066_pfl_speed_cap(region: IsoBodyRegion, robot_eff_mass: Mass, body_eff_mass: Mass, is_transient: Bool) -> Velocity
std.norms.iso.robotics.iso_15066_force_ok(region: IsoBodyRegion, applied: Force, is_transient: Bool) -> Bool
std.norms.iso.robotics.iso_15066_pressure_ok(region: IsoBodyRegion, applied: Pressure, is_transient: Bool) -> Bool
std.norms.iso.robotics.iso_9409_bcd(flange: IsoWristFlange) -> Length
std.norms.iso.robotics.iso_9409_bolt_count(flange: IsoWristFlange) -> Count
std.norms.iso.robotics.iso_9409_bolt_dia(flange: IsoWristFlange) -> Length
std.norms.iso.robotics.iso_9409_pilot_dia(flange: IsoWristFlange) -> Length
std.norms.iso.robotics.iso_9409_outer_dia(flange: IsoWristFlange) -> Length
std.norms.iso.robotics.iso_9283_pose_error_3d(dx: Length, dy: Length, dz: Length) -> Length
std.norms.iso.robotics.iso_9283_repeatability(mean_dist: Length, std_dev: Length) -> Length
std.norms.iso.robotics.iso_9283_path_accuracy_ok(max_dev: Length, limit: Length) -> Bool
std.norms.iso.robotics.iso_10218_manual_reduced_cap(tcp_speed: Velocity) per "ISO 10218-1:2011#5.7.3"
std.norms.iso.robotics.iso_15066_transient_ge_quasistatic(region: IsoBodyRegion) per "ISO/TS 15066:2016#Table-A.2"
std.norms.iso.robotics.iso_9409_flange_geometry_ordered(flange: IsoWristFlange) per "ISO 9409-1:2004#Table-1"
std.norms.iso.robotics.iso_9283_rp_non_negative(mean_dist: Length, std_dev: Length) per "ISO 9283:1998#7.2.2"
std.norms.iso.robotics.stopping_distance_increases_with_speed(v: Velocity in 0.1 m/s..2.5 m/s) per "ISO 10218-2:2011#5.5.2"
std.norms.iso.robotics.skull_forbids_transient_multiplier() per "ISO/TS 15066:2016#Table-A.2"
std.norms.iso.robotics.reduced_mass_smaller_than_both(m_r: Mass in 2 kg..50 kg, m_h: Mass in 0.6 kg..40 kg) per "ISO/TS 15066:2016#5.5.4"
std.norms.iso.robotics.IsoRoboticsSpec per "ISO/TS 15066:2016#5.5.4"
std.norms.iso.robotics_ext.IsoPerfLevel {PLa, PLb, PLc, PLd, PLe}
std.norms.iso.robotics_ext.IsoMttfdLevel {Low, Medium, High}
std.norms.iso.robotics_ext.IsoDcLevel {None, Low, Medium, High}
std.norms.iso.robotics_ext.IsoSrpsCategory {CatB, Cat1, Cat2, Cat3, Cat4}
std.norms.iso.robotics_ext.IsoPersonalRobotType {MobileServant, PhysicalAssistant, PersonCarrier}
std.norms.iso.robotics_ext.IsoPfh = 1 / 1 h
std.norms.iso.robotics_ext.iso_13849_1_2023: NormStandard
std.norms.iso.robotics_ext.iso_13482_2014: NormStandard
std.norms.iso.robotics_ext.iso_18646_1_2016: NormStandard
std.norms.iso.robotics_ext.iso_18646_2_2019: NormStandard
std.norms.iso.robotics_ext.iso_13849_pfh_max(pl: IsoPerfLevel) -> IsoPfh
std.norms.iso.robotics_ext.iso_13849_pfh_min(pl: IsoPerfLevel) -> IsoPfh
std.norms.iso.robotics_ext.iso_13849_pl_satisfied(pfh: IsoPfh, required: IsoPerfLevel) -> Bool
std.norms.iso.robotics_ext.iso_13849_mttfd_min_years(level: IsoMttfdLevel) -> Ratio
std.norms.iso.robotics_ext.iso_13849_mttfd_max_years(level: IsoMttfdLevel) -> Ratio
std.norms.iso.robotics_ext.iso_13849_mttfd_classify(years: Ratio) -> IsoMttfdLevel
std.norms.iso.robotics_ext.iso_13849_mttfd_two_channel(m1_years: Ratio, m2_years: Ratio) -> Ratio
std.norms.iso.robotics_ext.iso_13849_dc_ratio(level: IsoDcLevel) -> Ratio
std.norms.iso.robotics_ext.iso_13849_dc_classify(dc_ratio: Ratio) -> IsoDcLevel
std.norms.iso.robotics_ext.iso_13849_ccf_score_min() -> Count
std.norms.iso.robotics_ext.iso_13849_ccf_ok(score: Count) -> Bool
std.norms.iso.robotics_ext.iso_13849_cat_min_dc(cat: IsoSrpsCategory) -> IsoDcLevel
std.norms.iso.robotics_ext.iso_13849_pl_rank(pl: IsoPerfLevel) -> Count
std.norms.iso.robotics_ext.iso_13482_max_speed(kind: IsoPersonalRobotType) -> Velocity
std.norms.iso.robotics_ext.iso_13482_static_tip_angle(cg_height: Length, half_track: Length) -> Angle
std.norms.iso.robotics_ext.iso_13482_stability_margin(cg_height: Length, half_track: Length, slope: Angle) -> Length
std.norms.iso.robotics_ext.iso_13482_stability_ratio(cg_height: Length, half_track: Length, slope: Angle) -> Ratio
std.norms.iso.robotics_ext.iso_13482_stability_ok(cg_height: Length, half_track: Length, slope: Angle, min_margin: Length) -> Bool
std.norms.iso.robotics_ext.iso_13482_speed_ok(kind: IsoPersonalRobotType, speed: Velocity) -> Bool
std.norms.iso.robotics_ext.iso_18646_stopping_distance_slope(speed: Velocity, reaction_time: Time, decel: Accel, slope: Angle) -> Length
std.norms.iso.robotics_ext.iso_18646_max_gradeability(friction_mu: Ratio, drive_ratio: Ratio) -> Angle
std.norms.iso.robotics_ext.iso_18646_grade_pct(slope: Angle) -> Ratio
std.norms.iso.robotics_ext.iso_18646_slope_stop_ok(speed: Velocity, reaction_time: Time, decel: Accel, slope: Angle, limit: Length) -> Bool
std.norms.iso.robotics_ext.iso_10218_ssm_human_term(human_speed: Velocity, t_reaction: Time, t_stop: Time) -> Length
std.norms.iso.robotics_ext.iso_10218_ssm_robot_term(robot_speed: Velocity, t_reaction: Time) -> Length
std.norms.iso.robotics_ext.iso_10218_ssm_stop_term(robot_speed: Velocity, decel: Accel) -> Length
std.norms.iso.robotics_ext.iso_10218_ssm_distance(s_h: Length, s_r: Length, s_s: Length, intrusion_c: Length, z_d: Length, z_r: Length) -> Length
std.norms.iso.robotics_ext.iso_10218_ssm_safe(current_sep: Length, s_h: Length, s_r: Length, s_s: Length, intrusion_c: Length, z_d: Length, z_r: Length) -> Bool
std.norms.iso.robotics_ext.iso_13849_pfh_decreasing() per "ISO 13849-1:2023#Table-2"
std.norms.iso.robotics_ext.iso_13849_dc_ordered() per "ISO 13849-1:2023#Table-6"
std.norms.iso.robotics_ext.iso_13849_mttfd_ordered() per "ISO 13849-1:2023#Table-4"
std.norms.iso.robotics_ext.iso_13849_ccf_floor(score: Count) per "ISO 13849-1:2023#Annex-F"
std.norms.iso.robotics_ext.iso_13849_pl_band_ordered(pl: IsoPerfLevel) per "ISO 13849-1:2023#Table-2"
std.norms.iso.robotics_ext.two_channel_mttfd_bounded(m1: Ratio in 5..120, m2: Ratio in 5..120) per "ISO 13849-1:2023#Annex-D"
std.norms.iso.robotics_ext.stability_margin_positive_flat(cg: Length in 0.2 m..1.2 m, track: Length in 0.2 m..0.8 m) per "ISO 13482:2014#5.3"
std.norms.iso.robotics_ext.downhill_stop_exceeds_flat(v: Velocity in 0.5 m/s..2.5 m/s) per "ISO 18646-1:2016#6.2"
std.norms.iso.robotics_ext.ssm_exceeds_stopping_term(s_h: Length in 0.2 m..2.0 m, s_r: Length in 0.1 m..1.0 m, s_s: Length in 0.1 m..1.5 m) per "ISO 10218-2:2011#5.5.2"
std.norms.iso.robotics_ext.IsoRoboticsExtSpec per "ISO 13849-1:2023#Table-2"
std.norms.iso.seals_o_rings.IsoORingSection {CS1_78, CS2_62, CS3_53, CS5_33, CS6_99}
std.norms.iso.seals_o_rings.IsoORingDuty {StaticAxial, StaticRadial, DynamicReciprocating, DynamicRotary}
std.norms.iso.seals_o_rings.IsoShoreHardness {Shore70A, Shore80A, Shore90A}
std.norms.iso.seals_o_rings.IsoSealElastomer {NBR, FKM, EPDM, HNBR, PTFE}
std.norms.iso.seals_o_rings.iso_3601_1_2012: NormStandard
std.norms.iso.seals_o_rings.iso_3601_2_2012: NormStandard
std.norms.iso.seals_o_rings.iso_6194_1_2007: NormStandard
std.norms.iso.seals_o_rings.iso_3601_cross_section_dia(cs: IsoORingSection) -> Length
std.norms.iso.seals_o_rings.iso_3601_min_squeeze(duty: IsoORingDuty) -> Ratio
std.norms.iso.seals_o_rings.iso_3601_max_squeeze(duty: IsoORingDuty) -> Ratio
std.norms.iso.seals_o_rings.iso_3601_squeeze_ratio(cs_dia: Length, gland_depth: Length) -> Ratio
std.norms.iso.seals_o_rings.iso_3601_squeeze_ok(cs_dia: Length, gland_depth: Length, duty: IsoORingDuty) -> Bool
std.norms.iso.seals_o_rings.iso_3601_min_groove_width(cs_dia: Length, duty: IsoORingDuty) -> Length
std.norms.iso.seals_o_rings.iso_3601_ring_area(cs_dia: Length) -> Area
std.norms.iso.seals_o_rings.iso_3601_gland_area(gland_depth: Length, gland_width: Length) -> Area
std.norms.iso.seals_o_rings.iso_3601_gland_fill_ratio(cs_dia: Length, gland_depth: Length, gland_width: Length) -> Ratio
std.norms.iso.seals_o_rings.iso_3601_max_gland_fill() -> Ratio
std.norms.iso.seals_o_rings.iso_3601_gland_fill_ok(cs_dia: Length, gland_depth: Length, gland_width: Length) -> Bool
std.norms.iso.seals_o_rings.iso_3601_stretch_ratio(ring_id: Length, groove_dia: Length) -> Ratio
std.norms.iso.seals_o_rings.iso_3601_max_stretch() -> Ratio
std.norms.iso.seals_o_rings.iso_3601_stretch_ok(ring_id: Length, groove_dia: Length) -> Bool
std.norms.iso.seals_o_rings.iso_3601_hardness_value(hardness: IsoShoreHardness) -> Ratio
std.norms.iso.seals_o_rings.iso_3601_max_extrusion_gap(hardness: IsoShoreHardness, pressure: Pressure) -> Length
std.norms.iso.seals_o_rings.iso_3601_extrusion_gap_ok(gap: Length, hardness: IsoShoreHardness, pressure: Pressure) -> Bool
std.norms.iso.seals_o_rings.iso_3601_backup_ring_required(gap: Length, hardness: IsoShoreHardness, pressure: Pressure) -> Bool
std.norms.iso.seals_o_rings.iso_3601_min_ring_id_ok(ring_id: Length, cs_dia: Length) -> Bool
std.norms.iso.seals_o_rings.iso_6194_min_shaft_hardness() -> Ratio
std.norms.iso.seals_o_rings.iso_6194_shaft_ra_min() -> Length
std.norms.iso.seals_o_rings.iso_6194_shaft_ra_max() -> Length
std.norms.iso.seals_o_rings.iso_6194_shaft_hardness_ok(hardness_hrc: Ratio) -> Bool
std.norms.iso.seals_o_rings.iso_6194_shaft_roughness_ok(ra: Length) -> Bool
std.norms.iso.seals_o_rings.iso_6194_shaft_surface_ok(hardness_hrc: Ratio, ra: Length) -> Bool
std.norms.iso.seals_o_rings.iso_6194_max_rubbing_speed(mat: IsoSealElastomer) -> Velocity
std.norms.iso.seals_o_rings.iso_6194_min_temp(mat: IsoSealElastomer) -> Temperature
std.norms.iso.seals_o_rings.iso_6194_max_temp(mat: IsoSealElastomer) -> Temperature
std.norms.iso.seals_o_rings.iso_6194_rubbing_speed(shaft_dia: Length, omega: AngularVelocity) -> Velocity
std.norms.iso.seals_o_rings.iso_6194_speed_ok(mat: IsoSealElastomer, shaft_dia: Length, omega: AngularVelocity) -> Bool
std.norms.iso.seals_o_rings.iso_6194_temp_ok(mat: IsoSealElastomer, temp: Temperature) -> Bool
std.norms.iso.seals_o_rings.iso_6194_max_pressure(pressure_supported: Bool) -> Pressure
std.norms.iso.seals_o_rings.iso_3601_gland_fill_limit(cs_dia: Length, gland_depth: Length, gland_width: Length) per "ISO 3601-2:2012#6.2"
std.norms.iso.seals_o_rings.iso_3601_stretch_limit(ring_id: Length, groove_dia: Length) per "ISO 3601-2:2012#6.3"
std.norms.iso.seals_o_rings.iso_3601_cross_sections_ordered() per "ISO 3601-1:2012#Table-1"
std.norms.iso.seals_o_rings.iso_6194_temp_band_ordered(mat: IsoSealElastomer) per "ISO 6194-1:2007#5"
std.norms.iso.seals_o_rings.iso_6194_hardness_floor(hardness_hrc: Ratio) per "ISO 6194-1:2007#6"
std.norms.iso.seals_o_rings.harder_elastomer_larger_gap(p: Pressure in 1 MPa..35 MPa) per "ISO 3601-2:2012#Table-5"
std.norms.iso.seals_o_rings.gap_shrinks_at_high_pressure(h: IsoShoreHardness) per "ISO 3601-2:2012#Table-5"
std.norms.iso.seals_o_rings.fkm_exceeds_nbr_limits() per "ISO 6194-1:2007#5"
std.norms.iso.seals_o_rings.static_squeeze_exceeds_dynamic() per "ISO 3601-2:2012#6.1"
std.norms.iso.seals_o_rings.IsoSealsORingsSpec per "ISO 3601-2:2012#6.1"
std.norms.iso.shafts_splines.IsoSplinePressureAngle {Pa30, Pa37_5, Pa45}
std.norms.iso.shafts_splines.IsoSplineFitClass {Spline4H, Spline5H, Spline6H, Spline7H}
std.norms.iso.shafts_splines.IsoStraightSplineSize {S6x11x14, S6x13x16, S6x16x20, S6x18x22, S6x21x25, S6x23x28, S6x26x32, S6x28x34, S8x32x38, S8x36x42, S8x42x48, S8x46x54}
std.norms.iso.shafts_splines.IsoBalanceGrade {G0_4, G1, G2_5, G6_3, G16, G40}
std.norms.iso.shafts_splines.iso_4156_1_2021: NormStandard
std.norms.iso.shafts_splines.iso_4156_2_2021: NormStandard
std.norms.iso.shafts_splines.iso_14_1982: NormStandard
std.norms.iso.shafts_splines.iso_21940_11_2016: NormStandard
std.norms.iso.shafts_splines.iso_4156_pressure_angle_val(pa: IsoSplinePressureAngle) -> Angle
std.norms.iso.shafts_splines.iso_4156_module_valid(module: Length) -> Bool
std.norms.iso.shafts_splines.iso_4156_pitch_dia(module: Length, teeth: Count) -> Length
std.norms.iso.shafts_splines.iso_4156_base_dia(module: Length, teeth: Count, pa: IsoSplinePressureAngle) -> Length
std.norms.iso.shafts_splines.iso_4156_major_dia_ext(module: Length, teeth: Count, pa: IsoSplinePressureAngle) -> Length
std.norms.iso.shafts_splines.iso_4156_minor_dia_ext(module: Length, teeth: Count, pa: IsoSplinePressureAngle) -> Length
std.norms.iso.shafts_splines.iso_4156_major_dia_int(module: Length, teeth: Count, pa: IsoSplinePressureAngle) -> Length
std.norms.iso.shafts_splines.iso_4156_minor_dia_int(module: Length, teeth: Count, pa: IsoSplinePressureAngle) -> Length
std.norms.iso.shafts_splines.iso_4156_working_height(module: Length, pa: IsoSplinePressureAngle) -> Length
std.norms.iso.shafts_splines.iso_4156_fit_grade_factor(fit: IsoSplineFitClass) -> Ratio
std.norms.iso.shafts_splines.iso_4156_tooth_shear_stress(torque: Torque, pitch_dia: Length, teeth: Count, tooth_thick: Length, engage_len: Length, k_load: Ratio) -> Stress
std.norms.iso.shafts_splines.iso_4156_flank_bearing_stress(torque: Torque, pitch_dia: Length, teeth: Count, working_height: Length, engage_len: Length, k_load: Ratio) -> Stress
std.norms.iso.shafts_splines.iso_4156_spline_safety(allow_stress: Stress, applied_stress: Stress) -> Ratio
std.norms.iso.shafts_splines.iso_14_spline_count(size: IsoStraightSplineSize) -> Count
std.norms.iso.shafts_splines.iso_14_minor_dia(size: IsoStraightSplineSize) -> Length
std.norms.iso.shafts_splines.iso_14_major_dia(size: IsoStraightSplineSize) -> Length
std.norms.iso.shafts_splines.iso_14_key_width(size: IsoStraightSplineSize) -> Length
std.norms.iso.shafts_splines.iso_14_mean_dia(size: IsoStraightSplineSize) -> Length
std.norms.iso.shafts_splines.iso_14_radial_height(size: IsoStraightSplineSize) -> Length
std.norms.iso.shafts_splines.iso_14_bearing_stress(torque: Torque, size: IsoStraightSplineSize, engage_len: Length, k_load: Ratio) -> Stress
std.norms.iso.shafts_splines.iso_21940_grade_velocity(grade: IsoBalanceGrade) -> Velocity
std.norms.iso.shafts_splines.iso_21940_permissible_e(grade: IsoBalanceGrade, omega: AngularVelocity) -> Length
std.norms.iso.shafts_splines.iso_21940_residual_force(rotor_mass: Mass, specific_unbalance: Length, omega: AngularVelocity) -> Force
std.norms.iso.shafts_splines.iso_21940_permissible_force(grade: IsoBalanceGrade, rotor_mass: Mass, omega: AngularVelocity) -> Force
std.norms.iso.shafts_splines.iso_21940_correction_mass(specific_unbalance: Length, rotor_mass: Mass, correction_radius: Length) -> Mass
std.norms.iso.shafts_splines.iso_21940_unbalance_ok(actual_e: Length, grade: IsoBalanceGrade, omega: AngularVelocity) -> Bool
std.norms.iso.shafts_splines.iso_shaft_torsional_shear(torque: Torque, outer_dia: Length) -> Stress
std.norms.iso.shafts_splines.iso_shaft_bending_stress(moment: Torque, outer_dia: Length) -> Stress
std.norms.iso.shafts_splines.iso_shaft_hollow_polar_inertia(outer_dia: Length, inner_dia: Length) -> SecondMomentArea
std.norms.iso.shafts_splines.iso_shaft_von_mises(sigma_b: Stress, tau_t: Stress) -> Stress
std.norms.iso.shafts_splines.iso_shaft_von_mises_combined(moment: Torque, torque: Torque, outer_dia: Length, kt_bend: Ratio, kt_tors: Ratio) -> Stress
std.norms.iso.shafts_splines.iso_shaft_angle_of_twist(torque: Torque, length: Length, shear_mod: Stress, outer_dia: Length) -> Angle
std.norms.iso.shafts_splines.iso_shaft_yield_safety(yield_stress: Stress, vm_stress: Stress) -> Ratio
std.norms.iso.shafts_splines.iso_4156_diameters_ordered(module: Length, teeth: Count, pa: IsoSplinePressureAngle) per "ISO 4156-2:2021#6"
std.norms.iso.shafts_splines.iso_14_diameters_ordered(size: IsoStraightSplineSize) per "ISO 14:1982#Table-1"
std.norms.iso.shafts_splines.iso_21940_grades_ordered() per "ISO 21940-11:2016#Table-1"
std.norms.iso.shafts_splines.iso_4156_module_bounds(module: Length) per "ISO 4156-1:2021#4"
std.norms.iso.shafts_splines.e_per_decreases_with_speed(omega: AngularVelocity in 300 rpm..6000 rpm) per "ISO 21940-11:2016#6"
std.norms.iso.shafts_splines.spline_shear_grows_with_k_load(t: Torque in 50 Nm..2000 Nm) per "ISO 4156-1:2021#7"
std.norms.iso.shafts_splines.von_mises_at_least_bending(sig_b: Stress in 10 MPa..300 MPa, tau_t: Stress in 0 MPa..200 MPa) per "ISO 4156-1:2021#7"
std.norms.iso.shafts_splines.twist_scales_with_length(len: Length in 50 mm..1000 mm) per "ISO 4156-1:2021#7"
std.norms.iso.shafts_splines.IsoShaftsSplinesSpec per "ISO 4156-1:2021#4"
std.norms.iso.welds_joints.IsoWeldQuality {LevelB, LevelC, LevelD}
std.norms.iso.welds_joints.IsoJointSurface {AsRolled, Machined, DrySteel, OiledSteel, Galvanized}
std.norms.iso.welds_joints.IsoWasherSize {WM4, WM5, WM6, WM8, WM10, WM12, WM16, WM20, WM24, WM30}
std.norms.iso.welds_joints.iso_5817_2023: NormStandard
std.norms.iso.welds_joints.iso_2553_2019: NormStandard
std.norms.iso.welds_joints.iso_16047_2005: NormStandard
std.norms.iso.welds_joints.iso_7089_2000: NormStandard
std.norms.iso.welds_joints.iso_5817_max_undercut(level: IsoWeldQuality, thickness: Length) -> Length
std.norms.iso.welds_joints.iso_5817_max_excess_weld_metal(level: IsoWeldQuality, weld_width: Length) -> Length
std.norms.iso.welds_joints.iso_5817_max_excess_convexity(level: IsoWeldQuality, throat: Length) -> Length
std.norms.iso.welds_joints.iso_5817_max_misalignment(level: IsoWeldQuality, thickness: Length) -> Length
std.norms.iso.welds_joints.iso_5817_max_porosity_ratio(level: IsoWeldQuality) -> Ratio
std.norms.iso.welds_joints.iso_5817_undercut_ok(level: IsoWeldQuality, thickness: Length, undercut: Length) -> Bool
std.norms.iso.welds_joints.iso_5817_misalignment_ok(level: IsoWeldQuality, thickness: Length, offset: Length) -> Bool
std.norms.iso.welds_joints.iso_5817_excess_metal_ok(level: IsoWeldQuality, weld_width: Length, height: Length) -> Bool
std.norms.iso.welds_joints.iso_2553_fillet_throat(leg_z: Length) -> Length
std.norms.iso.welds_joints.iso_2553_fillet_leg_from_throat(throat_a: Length) -> Length
std.norms.iso.welds_joints.iso_2553_weld_area(throat_a: Length, eff_len: Length) -> Area
std.norms.iso.welds_joints.iso_2553_weld_shear_stress(shear_force: Force, throat_a: Length, eff_len: Length) -> Stress
std.norms.iso.welds_joints.iso_2553_directional_equiv_stress(sigma_perp: Stress, tau_perp: Stress, tau_par: Stress) -> Stress
std.norms.iso.welds_joints.iso_2553_directional_ok(sigma_perp: Stress, tau_perp: Stress, tau_par: Stress, allow_stress: Stress) -> Bool
std.norms.iso.welds_joints.iso_2553_effective_length_ok(eff_len: Length, leg_z: Length) -> Bool
std.norms.iso.welds_joints.iso_16047_friction_coeff(surface: IsoJointSurface) -> Ratio
std.norms.iso.welds_joints.iso_16047_friction_min() -> Ratio
std.norms.iso.welds_joints.iso_16047_friction_max() -> Ratio
std.norms.iso.welds_joints.iso_16047_torque_factor_k(mu_thread: Ratio, mu_head: Ratio, pitch: Length, pitch_dia: Length, bearing_dia: Length, nominal_d: Length) -> Ratio
std.norms.iso.welds_joints.iso_16047_tightening_torque(preload: Force, nominal_d: Length, k_factor: Ratio) -> Torque
std.norms.iso.welds_joints.iso_16047_clamp_margin(clamp_force: Force, ext_force: Force) -> Ratio
std.norms.iso.welds_joints.iso_16047_min_clamp_margin() -> Ratio
std.norms.iso.welds_joints.iso_16047_separation_safe(clamp_force: Force, ext_force: Force) -> Bool
std.norms.iso.welds_joints.iso_16047_slip_resistance(clamp_force: Force, mu_slip: Ratio, planes: Count) -> Force
std.norms.iso.welds_joints.iso_7089_inner_dia(size: IsoWasherSize) -> Length
std.norms.iso.welds_joints.iso_7089_outer_dia(size: IsoWasherSize) -> Length
std.norms.iso.welds_joints.iso_7089_thickness(size: IsoWasherSize) -> Length
std.norms.iso.welds_joints.iso_7089_bearing_area(size: IsoWasherSize) -> Area
std.norms.iso.welds_joints.iso_7089_bearing_pressure(preload: Force, size: IsoWasherSize) -> Pressure
std.norms.iso.welds_joints.iso_7089_bearing_ok(preload: Force, size: IsoWasherSize, allow_bearing: Pressure) -> Bool
std.norms.iso.welds_joints.iso_5817_undercut_ordered(t: Length) per "ISO 5817:2023#Table-1"
std.norms.iso.welds_joints.iso_5817_misalignment_ordered(t: Length) per "ISO 5817:2023#Table-1"
std.norms.iso.welds_joints.iso_5817_porosity_ordered() per "ISO 5817:2023#Table-1"
std.norms.iso.welds_joints.iso_16047_clamp_margin_floor(clamp_force: Force, ext_force: Force) per "ISO 16047:2005#7"
std.norms.iso.welds_joints.iso_7089_geometry_ordered(size: IsoWasherSize) per "ISO 7089:2000#Table-1"
std.norms.iso.welds_joints.throat_smaller_than_leg(leg_z: Length in 2 mm..30 mm) per "ISO 2553:2019#4"
std.norms.iso.welds_joints.directional_stress_exceeds_normal(sig: Stress in 10 MPa..200 MPa, tau: Stress in 10 MPa..150 MPa) per "ISO 2553:2019#5"
std.norms.iso.welds_joints.slip_resistance_grows_with_clamp(f: Force in 5 kN..100 kN) per "ISO 16047:2005#7"
std.norms.iso.welds_joints.washer_bearing_area_positive(size: IsoWasherSize) per "ISO 7089:2000#Table-1"
std.norms.iso.welds_joints.IsoWeldsJointsSpec per "ISO 5817:2023#Table-1"
std.norms.tcvn.bridges.TcvnBridgeId {Tcvn2244Iso286, Tcvn13700Iso10218, Tcvn7583Iso128, Tcvn7284Iso3098, Tcvn2261Iso2491, Qcvn09Iec61000}
std.norms.tcvn.bridges.TcvnAdoptionMode {IdenticalAdoption, ModifiedWithDelta}
std.norms.tcvn.bridges.Tcvn2244ToIso286: StandardBridge
std.norms.tcvn.bridges.Tcvn13700ToIso10218: StandardBridge
std.norms.tcvn.bridges.Tcvn7583ToIso128: StandardBridge
std.norms.tcvn.bridges.Tcvn7284ToIso3098: StandardBridge
std.norms.tcvn.bridges.Tcvn2261ToIso2491: StandardBridge
std.norms.tcvn.bridges.Qcvn09ToIec61000: StandardBridge
std.norms.tcvn.bridges.tcvn_bridge_lossless(id: TcvnBridgeId) -> Bool
std.norms.tcvn.bridges.tcvn_bridge_adoption_mode(id: TcvnBridgeId) -> TcvnAdoptionMode
std.norms.tcvn.bridges.tcvn_bridge_requires_delta(id: TcvnBridgeId) -> Bool
std.norms.tcvn.bridges.tcvn_bridge_source_code(id: TcvnBridgeId) -> Text
std.norms.tcvn.bridges.tcvn_bridge_target_code(id: TcvnBridgeId) -> Text
std.norms.tcvn.bridges.tcvn_2244_lossless_iso_286(lossless_flag: Bool) per "TCVN 2244:1999#1"
std.norms.tcvn.bridges.tcvn_13700_lossless_iso_10218(lossless_flag: Bool) per "TCVN 13700:2023#1"
std.norms.tcvn.bridges.tcvn_7583_delta_required(delta_flag: Bool) per "TCVN 7583-1:2006#1"
std.norms.tcvn.bridges.tcvn_7284_lossless_iso_3098(lossless_flag: Bool) per "TCVN 7284-0:2003#1"
std.norms.tcvn.bridges.tcvn_2261_lossless_iso_2491(lossless_flag: Bool) per "TCVN 2261:1977#1"
std.norms.tcvn.bridges.qcvn_09_lossless_iec_61000(lossless_flag: Bool) per "QCVN 09:2019-BKHCN#1"
std.norms.tcvn.bridges.tcvn_bridge_delta_complement_7583() per "TCVN 7583-1:2006#1"
std.norms.tcvn.bridges.tcvn_bridge_identical_no_delta() per "TCVN 2244:1999#1"
std.norms.tcvn.bridges.TcvnInternationalBridgeSpec per "TCVN 2244:1999#1"
std.norms.tcvn.cranes_conveyors.TcvnCraneDutyGroup {M1, M2, M3, M4, M5, M6, M7, M8}
std.norms.tcvn.cranes_conveyors.TcvnLoadHazardClass {NormalLoad, MoltenOrHazardous}
std.norms.tcvn.cranes_conveyors.TcvnBeltConstruction {TextileEP, SteelCordST}
std.norms.tcvn.cranes_conveyors.tcvn_4244_2005: NormStandard
std.norms.tcvn.cranes_conveyors.qcvn_07_2012_bldtbxh: NormStandard
std.norms.tcvn.cranes_conveyors.tcvn_4244_drum_to_rope_ratio(group: TcvnCraneDutyGroup) -> Ratio
std.norms.tcvn.cranes_conveyors.tcvn_4244_sheave_to_rope_ratio(group: TcvnCraneDutyGroup) -> Ratio
std.norms.tcvn.cranes_conveyors.tcvn_4244_min_drum_diameter(rope_d: Length, group: TcvnCraneDutyGroup) -> Length
std.norms.tcvn.cranes_conveyors.tcvn_4244_min_sheave_diameter(rope_d: Length, group: TcvnCraneDutyGroup) -> Length
std.norms.tcvn.cranes_conveyors.tcvn_4244_dynamic_load_factor(group: TcvnCraneDutyGroup) -> Ratio
std.norms.tcvn.cranes_conveyors.tcvn_4244_design_hoist_load(rated_load: Force, group: TcvnCraneDutyGroup) -> Force
std.norms.tcvn.cranes_conveyors.tcvn_4244_brake_sf_min(group: TcvnCraneDutyGroup, hazard: TcvnLoadHazardClass) -> Ratio
std.norms.tcvn.cranes_conveyors.tcvn_4244_min_brake_torque(load_torque: Torque, group: TcvnCraneDutyGroup, hazard: TcvnLoadHazardClass) -> Torque
std.norms.tcvn.cranes_conveyors.qcvn_07_static_proof_ratio() -> Ratio
std.norms.tcvn.cranes_conveyors.qcvn_07_dynamic_proof_ratio() -> Ratio
std.norms.tcvn.cranes_conveyors.qcvn_07_rail_wheel_hertz_stress(wheel_load: Force, modulus_e: Stress, eff_width: Length, wheel_radius: Length) -> Stress
std.norms.tcvn.cranes_conveyors.qcvn_07_wheel_contact_stress_allow(group: TcvnCraneDutyGroup) -> Stress
std.norms.tcvn.cranes_conveyors.qcvn_07_conveyor_belt_sf_min(belt: TcvnBeltConstruction) -> Ratio
std.norms.tcvn.cranes_conveyors.qcvn_07_conveyor_allow_tension(breaking_tension: Force, belt: TcvnBeltConstruction) -> Force
std.norms.tcvn.cranes_conveyors.qcvn_07_conveyor_wrap_ratio_max(friction_mu: Ratio, wrap_angle: Angle) -> Ratio
std.norms.tcvn.cranes_conveyors.qcvn_07_conveyor_max_tight_tension(slack_tension: Force, friction_mu: Ratio, wrap_angle: Angle) -> Force
std.norms.tcvn.cranes_conveyors.tcvn_4244_drum_ratio_ok(drum_d: Length, rope_d: Length, group: TcvnCraneDutyGroup) per tcvn_4244_2005.clause("5.2.3")
std.norms.tcvn.cranes_conveyors.tcvn_4244_sheave_ratio_ok(sheave_d: Length, rope_d: Length, group: TcvnCraneDutyGroup) per tcvn_4244_2005.clause("5.2.4")
std.norms.tcvn.cranes_conveyors.tcvn_4244_dynamic_factor_ok(phi: Ratio, group: TcvnCraneDutyGroup) per tcvn_4244_2005.clause("4.1.2")
std.norms.tcvn.cranes_conveyors.tcvn_4244_brake_sf_ok(sf: Ratio, group: TcvnCraneDutyGroup, hazard: TcvnLoadHazardClass) per tcvn_4244_2005.clause("5.4.1")
std.norms.tcvn.cranes_conveyors.qcvn_07_wheel_hertz_ok(wheel_load: Force, modulus_e: Stress, eff_width: Length, wheel_radius: Length, group: TcvnCraneDutyGroup) per "QCVN 07:2012-BLDTBXH#2.1"
std.norms.tcvn.cranes_conveyors.qcvn_07_static_proof_ok(test_load: Force, rated_load: Force) per "QCVN 07:2012-BLDTBXH#3.2"
std.norms.tcvn.cranes_conveyors.qcvn_07_dynamic_proof_ok(test_load: Force, rated_load: Force) per "QCVN 07:2012-BLDTBXH#3.3"
std.norms.tcvn.cranes_conveyors.qcvn_07_belt_tension_ok(tight_t: Force, breaking_t: Force, belt: TcvnBeltConstruction) per "QCVN 07:2012-BLDTBXH#4.1"
std.norms.tcvn.cranes_conveyors.qcvn_07_belt_wrap_ok(tight_t: Force, slack_t: Force, friction_mu: Ratio, wrap_angle: Angle) per "QCVN 07:2012-BLDTBXH#4.2"
std.norms.tcvn.cranes_conveyors.tcvn_4244_sheave_ge_drum(rope_d: Length in 6 mm..40 mm) per tcvn_4244_2005.clause("5.2.4")
std.norms.tcvn.cranes_conveyors.qcvn_07_textile_sf_higher_than_steel(breaking_t: Force in 50 kN..500 kN) per "QCVN 07:2012-BLDTBXH#4.1"
std.norms.tcvn.cranes_conveyors.TcvnCranesAndConveyorsSpec per "QCVN 07:2012-BLDTBXH#2.1"
std.norms.tcvn.drafting_3821.TcvnSheetFormat {A0, A1, A2, A3, A4}
std.norms.tcvn.drafting_3821.TcvnLineRole {FrameBorder, VisibleOutline, HiddenOrDimThin}
std.norms.tcvn.drafting_3821.TcvnCalloutStyle {ShelfDot, LeaderArrow, CircleBalloon}
std.norms.tcvn.drafting_3821.TcvnDecimalSep {Comma, Point}
std.norms.tcvn.drafting_3821.TcvnKeywayFit {FreeN9h9, NormalJs9h9, TightP9h9}
std.norms.tcvn.drafting_3821.TcvnProjectionMethod {FirstAngle, ThirdAngle}
std.norms.tcvn.drafting_3821.tcvn_3821_2008: NormStandard
std.norms.tcvn.drafting_3821.tcvn_7284_0_2003: NormStandard
std.norms.tcvn.drafting_3821.tcvn_2261_1977: NormStandard
std.norms.tcvn.drafting_3821.Tcvn3821Drawing: DrawingCode
std.norms.tcvn.drafting_3821.tcvn_title_block_width() -> Length
std.norms.tcvn.drafting_3821.tcvn_title_block_height() -> Length
std.norms.tcvn.drafting_3821.tcvn_sheet_width(fmt: TcvnSheetFormat) -> Length
std.norms.tcvn.drafting_3821.tcvn_sheet_height(fmt: TcvnSheetFormat) -> Length
std.norms.tcvn.drafting_3821.tcvn_margin_left() -> Length
std.norms.tcvn.drafting_3821.tcvn_margin_other() -> Length
std.norms.tcvn.drafting_3821.tcvn_drawable_width(fmt: TcvnSheetFormat) -> Length
std.norms.tcvn.drafting_3821.tcvn_drawable_height(fmt: TcvnSheetFormat) -> Length
std.norms.tcvn.drafting_3821.tcvn_line_weight(role: TcvnLineRole) -> Length
std.norms.tcvn.drafting_3821.tcvn_callout_shelf_height() -> Length
std.norms.tcvn.drafting_3821.tcvn_callout_lattice_pitch() -> Length
std.norms.tcvn.drafting_3821.tcvn_dim_first_offset() -> Length
std.norms.tcvn.drafting_3821.tcvn_dim_row_step() -> Length
std.norms.tcvn.drafting_3821.tcvn_dim_offset_at_row(row_index: Ratio) -> Length
std.norms.tcvn.drafting_3821.tcvn_letter_height(fmt: TcvnSheetFormat) -> Length
std.norms.tcvn.drafting_3821.tcvn_decimal_separator_symbol(sep: TcvnDecimalSep) -> Text
std.norms.tcvn.drafting_3821.tcvn_callout_is_compliant(style: TcvnCalloutStyle) -> Bool
std.norms.tcvn.drafting_3821.tcvn_2261_key_width(shaft_d: Length) -> Length
std.norms.tcvn.drafting_3821.tcvn_2261_key_height(shaft_d: Length) -> Length
std.norms.tcvn.drafting_3821.tcvn_2261_shaft_groove_depth(shaft_d: Length) -> Length
std.norms.tcvn.drafting_3821.tcvn_2261_hub_groove_depth(shaft_d: Length) -> Length
std.norms.tcvn.drafting_3821.tcvn_2261_keyway_fit_tag(fit: TcvnKeywayFit) -> Text
std.norms.tcvn.drafting_3821.tcvn_2261_n9_width_tol(key_b: Length) -> Length
std.norms.tcvn.drafting_3821.tcvn_2261_js9_half_tol(key_b: Length) -> Length
std.norms.tcvn.drafting_3821.tcvn_title_block_frame_exact(width: Length, height: Length) per "TCVN 3821:2008#4.1"
std.norms.tcvn.drafting_3821.tcvn_binding_margins_valid(left: Length, top: Length, right: Length, bottom: Length) per "TCVN 3821:2008#3.2"
std.norms.tcvn.drafting_3821.tcvn_callout_shelf_dot_only(style: TcvnCalloutStyle, shelf_height: Length, lattice_pitch: Length) per "TCVN 3821:2008#5.3"
std.norms.tcvn.drafting_3821.tcvn_dim_spacing_valid(first_offset: Length, row_step: Length) per "TCVN 7583-1:2006#7.2"
std.norms.tcvn.drafting_3821.tcvn_line_weight_hierarchy(frame_w: Length, outline_w: Length, thin_w: Length) per "TCVN 7583-1:2006#4.2"
std.norms.tcvn.drafting_3821.tcvn_projection_first_angle(proj: TcvnProjectionMethod) per "TCVN 7583-1:2006#5.1"
std.norms.tcvn.drafting_3821.tcvn_decimal_comma_enforced(sep: TcvnDecimalSep) per "TCVN 3821:2008#6.1"
std.norms.tcvn.drafting_3821.tcvn_letter_height_min(height: Length) per "TCVN 7284-0:2003#4.1"
std.norms.tcvn.drafting_3821.tcvn_2261_keyway_clearance_sum(key_h: Length, t1: Length, t2: Length) per "TCVN 2261:1977#Table-1"
std.norms.tcvn.drafting_3821.tcvn_key_groove_total_exceeds_height(shaft_d: Length in 6 mm..130 mm) per "TCVN 2261:1977#Table-1"
std.norms.tcvn.drafting_3821.tcvn_dim_offset_monotonic(row_index: Ratio in 1..10) per "TCVN 7583-1:2006#7.2"
std.norms.tcvn.drafting_3821.Tcvn3821DraftingSpec per "TCVN 3821:2008#4.1"
std.norms.tcvn.electrical_qcvn.TcvnEarthingScheme {TN_S, TN_C_S, TT, IT}
std.norms.tcvn.electrical_qcvn.TcvnConductorMetal {Copper, Aluminum}
std.norms.tcvn.electrical_qcvn.TcvnCableInsulation {PVC70, XLPE90}
std.norms.tcvn.electrical_qcvn.TcvnWorkshopEnv {DrySwitchroom, HumidDustyWorkshop, WashdownOutdoor, CoastalHeavyRain}
std.norms.tcvn.electrical_qcvn.TcvnStarterCoordType {Type1, Type2}
std.norms.tcvn.electrical_qcvn.tcvn_7447_4_41_2010: NormStandard
std.norms.tcvn.electrical_qcvn.tcvn_7447_5_52_2010: NormStandard
std.norms.tcvn.electrical_qcvn.tcvn_9385_2012: NormStandard
std.norms.tcvn.electrical_qcvn.qcvn_12_2011_bxd: NormStandard
std.norms.tcvn.electrical_qcvn.tcvn_7447_earth_loop_max(scheme: TcvnEarthingScheme) -> Resistance
std.norms.tcvn.electrical_qcvn.tcvn_9385_lightning_ground_max(explosive_zone: Bool) -> Resistance
std.norms.tcvn.electrical_qcvn.tcvn_7447_tropical_ambient_ref() -> Temp
std.norms.tcvn.electrical_qcvn.tcvn_7447_temp_derating(ambient: Temp, ins: TcvnCableInsulation) -> Ratio
std.norms.tcvn.electrical_qcvn.tcvn_7447_tropical_derating_40c(ins: TcvnCableInsulation) -> Ratio
std.norms.tcvn.electrical_qcvn.tcvn_7447_metal_ampacity_factor(metal: TcvnConductorMetal) -> Ratio
std.norms.tcvn.electrical_qcvn.tcvn_7447_derated_ampacity(base_ampacity: Current, ambient: Temp, ins: TcvnCableInsulation, metal: TcvnConductorMetal, grouping_k: Ratio) -> Current
std.norms.tcvn.electrical_qcvn.tcvn_7447_voltage_drop_limit(is_power_circuit: Bool) -> Ratio
std.norms.tcvn.electrical_qcvn.qcvn_12_min_ip_solid_digit(env: TcvnWorkshopEnv) -> Count
std.norms.tcvn.electrical_qcvn.qcvn_12_min_ip_liquid_digit(env: TcvnWorkshopEnv) -> Count
std.norms.tcvn.electrical_qcvn.qcvn_12_min_ip_code(env: TcvnWorkshopEnv) -> Text
std.norms.tcvn.electrical_qcvn.qcvn_12_touch_voltage_limit_humid() -> Voltage
std.norms.tcvn.electrical_qcvn.qcvn_12_overload_setpoint_min(motor_flc: Current) -> Current
std.norms.tcvn.electrical_qcvn.qcvn_12_overload_setpoint_max(motor_flc: Current) -> Current
std.norms.tcvn.electrical_qcvn.qcvn_12_magnetic_trip_min(motor_flc: Current) -> Current
std.norms.tcvn.electrical_qcvn.qcvn_12_magnetic_trip_max(motor_flc: Current) -> Current
std.norms.tcvn.electrical_qcvn.qcvn_12_min_breaking_capacity(fault_current: Current, coord: TcvnStarterCoordType) -> Current
std.norms.tcvn.electrical_qcvn.tcvn_7447_earth_loop_ok(r_earth: Resistance, scheme: TcvnEarthingScheme) per tcvn_7447_4_41_2010.clause("411.4")
std.norms.tcvn.electrical_qcvn.tcvn_9385_lightning_earth_ok(r_lightning: Resistance, explosive_zone: Bool) per tcvn_9385_2012.clause("5.4.2")
std.norms.tcvn.electrical_qcvn.tcvn_7447_cable_ampacity_ok(load_i: Current, base_ampacity: Current, ambient: Temp, ins: TcvnCableInsulation, metal: TcvnConductorMetal, grouping_k: Ratio) per tcvn_7447_5_52_2010.clause("523.1")
std.norms.tcvn.electrical_qcvn.tcvn_7447_voltage_drop_ok(drop_ratio: Ratio, is_power_circuit: Bool) per tcvn_7447_5_52_2010.clause("525")
std.norms.tcvn.electrical_qcvn.qcvn_12_ip_rating_ok(solid_digit: Count, liquid_digit: Count, env: TcvnWorkshopEnv) per "QCVN 12:2011-BXD#2.3"
std.norms.tcvn.electrical_qcvn.qcvn_12_humid_touch_voltage_ok(u_touch: Voltage) per "QCVN 12:2011-BXD#2.4"
std.norms.tcvn.electrical_qcvn.qcvn_12_overload_setting_ok(i_set: Current, motor_flc: Current) per "QCVN 12:2011-BXD#2.6"
std.norms.tcvn.electrical_qcvn.qcvn_12_magnetic_trip_ok(i_mag: Current, motor_flc: Current) per "QCVN 12:2011-BXD#2.6"
std.norms.tcvn.electrical_qcvn.qcvn_12_breaking_capacity_ok(i_cu: Current, fault_current: Current, coord: TcvnStarterCoordType) per "QCVN 12:2011-BXD#2.6"
std.norms.tcvn.electrical_qcvn.tcvn_7447_xlpe_exceeds_pvc_40c(base_a: Current in 10 A..200 A) per tcvn_7447_5_52_2010.clause("523.1")
std.norms.tcvn.electrical_qcvn.tcvn_7447_copper_exceeds_alu_40c(base_a: Current in 10 A..200 A) per tcvn_7447_5_52_2010.clause("523.1")
std.norms.tcvn.electrical_qcvn.TcvnElectricalTropicalSpec per "QCVN 12:2011-BXD#2.3"
std.norms.tcvn.qcvn_safety.QcvnLiftingDuty {LightDuty, MediumDuty, HeavyDuty, PersonnelLift}
std.norms.tcvn.qcvn_safety.QcvnElecProtectionClass {ClassI, ClassII, ClassIII}
std.norms.tcvn.qcvn_safety.QcvnEmcEnvironment {Residential, Industrial}
std.norms.tcvn.qcvn_safety.QcvnGuardApertureBand {FingerSlot, HandOpening, ArmOpening}
std.norms.tcvn.qcvn_safety.qcvn_01_2008_bldtbxh: NormStandard
std.norms.tcvn.qcvn_safety.qcvn_04_2009_bkhcn: NormStandard
std.norms.tcvn.qcvn_safety.qcvn_09_2019_bkhcn: NormStandard
std.norms.tcvn.qcvn_safety.qcvn_24_2016_byt: NormStandard
std.norms.tcvn.qcvn_safety.qcvn_27_2016_byt: NormStandard
std.norms.tcvn.qcvn_safety.Qcvn01PressureVessel: SafetyCode
std.norms.tcvn.qcvn_safety.Qcvn01LiftingGear: SafetyCode
std.norms.tcvn.qcvn_safety.qcvn_01_hydro_test_pressure(design_p: Pressure, hydro_factor: Ratio) -> Pressure
std.norms.tcvn.qcvn_safety.qcvn_01_wire_rope_sf_min(duty: QcvnLiftingDuty) -> Ratio
std.norms.tcvn.qcvn_safety.qcvn_01_wire_rope_allowable_load(min_breaking_load: Force, duty: QcvnLiftingDuty) -> Force
std.norms.tcvn.qcvn_safety.qcvn_01_static_load_test_factor() -> Ratio
std.norms.tcvn.qcvn_safety.qcvn_01_dynamic_load_test_factor() -> Ratio
std.norms.tcvn.qcvn_safety.qcvn_04_min_insulation_resistance(cls: QcvnElecProtectionClass) -> Resistance
std.norms.tcvn.qcvn_safety.qcvn_04_max_leakage_current(cls: QcvnElecProtectionClass) -> Current
std.norms.tcvn.qcvn_safety.qcvn_04_max_earth_bond_resistance() -> Resistance
std.norms.tcvn.qcvn_safety.qcvn_09_emc_margin_db(env: QcvnEmcEnvironment) -> Ratio
std.norms.tcvn.qcvn_safety.qcvn_09_emc_max_emission_db(limit_db: Ratio, env: QcvnEmcEnvironment) -> Ratio
std.norms.tcvn.qcvn_safety.qcvn_noise_limit_dba(shift_hours: Time) -> Ratio
std.norms.tcvn.qcvn_safety.qcvn_vibration_hand_arm_limit() -> Accel
std.norms.tcvn.qcvn_safety.qcvn_vibration_whole_body_limit() -> Accel
std.norms.tcvn.qcvn_safety.qcvn_guard_min_safety_distance(band: QcvnGuardApertureBand) -> Length
std.norms.tcvn.qcvn_safety.qcvn_01_hydro_factor_cap(factor: Ratio) per "QCVN 01:2008-BLDTBXH#4.3"
std.norms.tcvn.qcvn_safety.qcvn_01_wire_rope_sf_cap(sf: Ratio) per "QCVN 01:2008-BLDTBXH#6.2"
std.norms.tcvn.qcvn_safety.qcvn_04_insulation_ok(r_ins: Resistance, cls: QcvnElecProtectionClass) per "QCVN 04:2009-BKHCN#2.1"
std.norms.tcvn.qcvn_safety.qcvn_04_leakage_ok(i_leak: Current, cls: QcvnElecProtectionClass) per "QCVN 04:2009-BKHCN#2.2"
std.norms.tcvn.qcvn_safety.qcvn_04_earth_bond_ok(r_earth: Resistance) per "QCVN 04:2009-BKHCN#2.3"
std.norms.tcvn.qcvn_safety.qcvn_09_emc_margin_ok(measured_db: Ratio, limit_db: Ratio, env: QcvnEmcEnvironment) per "QCVN 09:2019-BKHCN#2.2"
std.norms.tcvn.qcvn_safety.qcvn_noise_cap_ok(level_dba: Ratio, shift_hours: Time) per "QCVN 24:2016-BYT#2.1"
std.norms.tcvn.qcvn_safety.qcvn_vibration_hand_arm_ok(a_rms: Accel) per "QCVN 27:2016-BYT#2.1"
std.norms.tcvn.qcvn_safety.qcvn_vibration_whole_body_ok(a_rms: Accel) per "QCVN 27:2016-BYT#2.2"
std.norms.tcvn.qcvn_safety.qcvn_guard_clearance_ok(distance: Length, band: QcvnGuardApertureBand) per "TCVN 6720:2000#4.2"
std.norms.tcvn.qcvn_safety.qcvn_01_hydro_exceeds_design(design_p: Pressure in 100 kPa..5 MPa, factor: Ratio in 1.25..2.0) per "QCVN 01:2008-BLDTBXH#4.3"
std.norms.tcvn.qcvn_safety.qcvn_01_wire_rope_load_bounded(mbl: Force in 10 kN..500 kN) per "QCVN 01:2008-BLDTBXH#6.2"
std.norms.tcvn.qcvn_safety.QcvnMandatorySafetySpec per "QCVN 01:2008-BLDTBXH#4.3"
std.norms.tcvn.steel_5575.TcvnWeldElectrode {E42, E46, E50, E55}
std.norms.tcvn.steel_5575.TcvnWeldProcess {ManualArc, SubmergedArcAuto, SemiAuto}
std.norms.tcvn.steel_5575.TcvnWeldPosition {Flat, HorizontalVertical, Overhead}
std.norms.tcvn.steel_5575.TcvnCastIronGrade {GX15_32, GX18_36, GX21_40}
std.norms.tcvn.steel_5575.TcvnGearSteelGrade {C45, Cr40}
std.norms.tcvn.steel_5575.TcvnHeatTreatMode {NormalizedTempered, SurfaceHardened}
std.norms.tcvn.steel_5575.Tcvn5575MemberClass {MainColumn, SecondaryColumn, MainBrace, LightBrace, MainGirder, Purlin}
std.norms.tcvn.steel_5575.tcvn_1659_1975: NormStandard
std.norms.tcvn.steel_5575.tcvn_1766_1975: NormStandard
std.norms.tcvn.steel_5575.tcvn_5575_gamma_m_thick(thickness: Length) -> Ratio
std.norms.tcvn.steel_5575.tcvn_5575_design_f_thick(fy: Stress, thickness: Length) -> Stress
std.norms.tcvn.steel_5575.tcvn_5575_weld_beta_f(process: TcvnWeldProcess, pos: TcvnWeldPosition) -> Ratio
std.norms.tcvn.steel_5575.tcvn_5575_weld_beta_s(process: TcvnWeldProcess, pos: TcvnWeldPosition) -> Ratio
std.norms.tcvn.steel_5575.tcvn_5575_weld_fwf(electrode: TcvnWeldElectrode) -> Stress
std.norms.tcvn.steel_5575.tcvn_5575_weld_fws(fu_parent: Stress) -> Stress
std.norms.tcvn.steel_5575.tcvn_5575_fillet_weld_cap_f(leg_h: Length, length_w: Length, beta_f: Ratio, fwf: Stress, gamma_c: Ratio) -> Force
std.norms.tcvn.steel_5575.tcvn_5575_fillet_weld_cap_s(leg_h: Length, length_w: Length, beta_s: Ratio, fws: Stress, gamma_c: Ratio) -> Force
std.norms.tcvn.steel_5575.tcvn_5575_fillet_weld_shear_cap(leg_h: Length, length_w: Length, process: TcvnWeldProcess, pos: TcvnWeldPosition, electrode: TcvnWeldElectrode, fu_parent: Stress, gamma_c: Ratio) -> Force
std.norms.tcvn.steel_5575.tcvn_5575_member_slenderness_cap(cls: Tcvn5575MemberClass) -> Ratio
std.norms.tcvn.steel_5575.tcvn_cast_iron_tensile_min(grade: TcvnCastIronGrade) -> Stress
std.norms.tcvn.steel_5575.tcvn_cast_iron_bending_min(grade: TcvnCastIronGrade) -> Stress
std.norms.tcvn.steel_5575.tcvn_cast_iron_compressive_min(grade: TcvnCastIronGrade) -> Stress
std.norms.tcvn.steel_5575.tcvn_gear_steel_tensile_min(grade: TcvnGearSteelGrade) -> Stress
std.norms.tcvn.steel_5575.tcvn_gear_steel_yield_min(grade: TcvnGearSteelGrade) -> Stress
std.norms.tcvn.steel_5575.tcvn_gear_hb_min(mode: TcvnHeatTreatMode) -> Ratio
std.norms.tcvn.steel_5575.tcvn_gear_hb_max(mode: TcvnHeatTreatMode) -> Ratio
std.norms.tcvn.steel_5575.tcvn_gear_hrc_min(grade: TcvnGearSteelGrade) -> Ratio
std.norms.tcvn.steel_5575.tcvn_gear_hrc_max(grade: TcvnGearSteelGrade) -> Ratio
std.norms.tcvn.steel_5575.tcvn_5575_drift_cap(drift: Ratio) per "TCVN 5575:2012#Table-31"
std.norms.tcvn.steel_5575.tcvn_5575_fillet_leg_bounds(leg_h: Length) per "TCVN 5575:2012#14.1.7"
std.norms.tcvn.steel_5575.tcvn_5575_weld_length_min(length_w: Length, leg_h: Length) per "TCVN 5575:2012#14.1.8"
std.norms.tcvn.steel_5575.tcvn_5575_member_slenderness_ok(lambda_val: Ratio, cls: Tcvn5575MemberClass) per "TCVN 5575:2012#Table-25"
std.norms.tcvn.steel_5575.tcvn_cast_iron_compressive_ok(sigma_c: Stress, grade: TcvnCastIronGrade) per "TCVN 1659:1975#Table-1"
std.norms.tcvn.steel_5575.tcvn_gear_hb_band_ok(hb: Ratio) per "TCVN 1766:1975#4.2"
std.norms.tcvn.steel_5575.tcvn_gear_hrc_band_ok(hrc: Ratio) per "TCVN 1766:1975#4.3"
std.norms.tcvn.steel_5575.tcvn_5575_design_strength_bounded(fy: Stress in 210 MPa..350 MPa, t: Length in 6 mm..60 mm) per "TCVN 5575:2012#6.1"
std.norms.tcvn.steel_5575.tcvn_5575_weld_shear_cap_positive(leg: Length in 3 mm..16 mm, len: Length in 40 mm..500 mm) per "TCVN 5575:2012#14.1.16"
std.norms.tcvn.steel_5575.Tcvn5575WeldAndGearSpec per "TCVN 5575:2012#14.1.16"
std.norms.tcvn.tcvn.TcvnSteelGrade {CT34, CT38, CT42, Q345, CCT34, CCT38, CCT42, CCT52}
std.norms.tcvn.tcvn.TcvnMemberRole {PrimaryColumn, BracingDiagonal, FloorGirder, SecondaryPurlin}
std.norms.tcvn.tcvn.Tcvn5575Clause {Sec7_1, Sec7_4_1, Table31}
std.norms.tcvn.tcvn.tcvn_2244_1999: NormStandard
std.norms.tcvn.tcvn.tcvn_5575_2012: NormStandard
std.norms.tcvn.tcvn.tcvn_7583_1_2006: NormStandard
std.norms.tcvn.tcvn.en_1993_1_1_2005: NormStandard
std.norms.tcvn.tcvn.TcvnDrawing: DrawingCode
std.norms.tcvn.tcvn.Tcvn7583FirstAngle: DrawingCode
std.norms.tcvn.tcvn.Tcvn5575ToEn1993: StandardBridge
std.norms.tcvn.tcvn.tcvn_5575_clause(clause: Tcvn5575Clause) -> NormRef
std.norms.tcvn.tcvn.tcvn_yield_strength(grade: TcvnSteelGrade) -> Stress
std.norms.tcvn.tcvn.tcvn_slenderness_cap(role: TcvnMemberRole) -> Ratio
std.norms.tcvn.tcvn.tcvn_design_strength(grade: TcvnSteelGrade, gamma_m: Ratio) -> Stress
std.norms.tcvn.tcvn.tcvn_5575_to_en_1993_grade(grade: TcvnSteelGrade) -> Text
std.norms.tcvn.tcvn.tcvn_5575_to_en_1993_design_strength(grade: TcvnSteelGrade, gamma_m0: Ratio) -> Stress
std.norms.tcvn.tcvn.tcvn_column_slenderness(lambda_val: Ratio) per tcvn_5575_2012.clause("7.4.1")
std.norms.tcvn.tcvn.tcvn_brace_slenderness(lambda_val: Ratio) per tcvn_5575_2012.clause("7.4.2")
std.norms.tcvn.tcvn.tcvn_inter_story_drift(drift_ratio: Ratio) per "TCVN 5575:2012#Table-31"
std.norms.tcvn.tcvn.tcvn_tolerance_range(nominal: Length) per tcvn_2244_1999.clause("5.1")
std.norms.tcvn.tcvn.tcvn_drawing_sheet_line(width: Length) per tcvn_7583_1_2006.clause("3.1")
std.norms.tcvn.tcvn.en_1993_gamma_m0_min(gamma_m0: Ratio) per en_1993_1_1_2005.clause("6.1")
std.norms.tcvn.tcvn.TcvnSteelFrameSpec per "TCVN 5575:2012#7.4.1"
std.norms.tcvn.welds_castings.Tcvn1691JointType {Butt, Tee, Corner, Lap}
std.norms.tcvn.welds_castings.TcvnWeldAcceptClass {ClassI, ClassII, ClassIII}
std.norms.tcvn.welds_castings.TcvnCastAlloy {GrayCastIron, CarbonSteel, TinBronze, AluminumAlloy}
std.norms.tcvn.welds_castings.TcvnDraftSurface {ExternalWall, InternalPocket}
std.norms.tcvn.welds_castings.TcvnMachiningClass {Precision, Normal, Rough}
std.norms.tcvn.welds_castings.tcvn_1691_1975: NormStandard
std.norms.tcvn.welds_castings.tcvn_5053_1990: NormStandard
std.norms.tcvn.welds_castings.tcvn_6700_1_2000: NormStandard
std.norms.tcvn.welds_castings.tcvn_1656_1975: NormStandard
std.norms.tcvn.welds_castings.tcvn_3859_1984: NormStandard
std.norms.tcvn.welds_castings.tcvn_1691_fillet_leg_min(t_max: Length) -> Length
std.norms.tcvn.welds_castings.tcvn_1691_fillet_leg_max(t_min: Length) -> Length
std.norms.tcvn.welds_castings.tcvn_1691_effective_throat(leg_h: Length) -> Length
std.norms.tcvn.welds_castings.tcvn_1691_joint_efficiency(joint: Tcvn1691JointType) -> Ratio
std.norms.tcvn.welds_castings.tcvn_1691_overlap_length_min(t_min: Length) -> Length
std.norms.tcvn.welds_castings.tcvn_1691_butt_root_gap_min(t_plate: Length) -> Length
std.norms.tcvn.welds_castings.tcvn_1691_butt_root_gap_max(t_plate: Length) -> Length
std.norms.tcvn.welds_castings.tcvn_1691_intermittent_pitch_max(t_min: Length, compressed: Bool) -> Length
std.norms.tcvn.welds_castings.tcvn_5053_undercut_depth_max(t_plate: Length, cls: TcvnWeldAcceptClass) -> Length
std.norms.tcvn.welds_castings.tcvn_5053_porosity_area_ratio_max(cls: TcvnWeldAcceptClass) -> Ratio
std.norms.tcvn.welds_castings.tcvn_5053_reinforcement_cap_max(cls: TcvnWeldAcceptClass) -> Length
std.norms.tcvn.welds_castings.tcvn_5053_misalignment_max(t_plate: Length, cls: TcvnWeldAcceptClass) -> Length
std.norms.tcvn.welds_castings.tcvn_6700_ndt_coverage_min(cls: TcvnWeldAcceptClass) -> Ratio
std.norms.tcvn.welds_castings.tcvn_1656_shrinkage_ratio(alloy: TcvnCastAlloy) -> Ratio
std.norms.tcvn.welds_castings.tcvn_1656_pattern_dimension(nominal: Length, alloy: TcvnCastAlloy) -> Length
std.norms.tcvn.welds_castings.tcvn_3859_machining_stock(nominal: Length, cls: TcvnMachiningClass) -> Length
std.norms.tcvn.welds_castings.tcvn_3859_min_wall_thickness(span: Length, alloy: TcvnCastAlloy) -> Length
std.norms.tcvn.welds_castings.tcvn_1656_draft_angle(wall_height: Length, surface: TcvnDraftSurface) -> Angle
std.norms.tcvn.welds_castings.tcvn_1691_fillet_leg_range(leg_h: Length, t_min: Length, t_max: Length) per tcvn_1691_1975.clause("3.2")
std.norms.tcvn.welds_castings.tcvn_1691_overlap_ok(overlap: Length, t_min: Length) per tcvn_1691_1975.clause("4.1")
std.norms.tcvn.welds_castings.tcvn_1691_butt_gap_ok(gap: Length, t_plate: Length) per tcvn_1691_1975.clause("2.4")
std.norms.tcvn.welds_castings.tcvn_5053_undercut_ok(depth: Length, t_plate: Length, cls: TcvnWeldAcceptClass) per tcvn_5053_1990.clause("3.1")
std.norms.tcvn.welds_castings.tcvn_5053_porosity_ok(porosity_ratio: Ratio, cls: TcvnWeldAcceptClass) per tcvn_5053_1990.clause("3.3")
std.norms.tcvn.welds_castings.tcvn_5053_cap_height_ok(cap_h: Length, cls: TcvnWeldAcceptClass) per tcvn_5053_1990.clause("3.4")
std.norms.tcvn.welds_castings.tcvn_6700_ndt_ratio_ok(coverage: Ratio, cls: TcvnWeldAcceptClass) per tcvn_6700_1_2000.clause("5.1")
std.norms.tcvn.welds_castings.tcvn_1656_pattern_allowance_ok(pattern_dim: Length, nominal: Length, alloy: TcvnCastAlloy) per tcvn_1656_1975.clause("2.1")
std.norms.tcvn.welds_castings.tcvn_3859_wall_thickness_ok(wall_t: Length, span: Length, alloy: TcvnCastAlloy) per tcvn_3859_1984.clause("4.2")
std.norms.tcvn.welds_castings.tcvn_1656_draft_angle_ok(draft: Angle, wall_height: Length, surface: TcvnDraftSurface) per tcvn_1656_1975.clause("3.1")
std.norms.tcvn.welds_castings.tcvn_1691_throat_below_leg(leg_h: Length in 3 mm..25 mm) per tcvn_1691_1975.clause("3.2")
std.norms.tcvn.welds_castings.tcvn_1656_steel_shrinks_more_than_iron(nominal: Length in 10 mm..1000 mm) per tcvn_1656_1975.clause("2.1")
std.norms.tcvn.welds_castings.TcvnWeldsAndCastingsSpec per tcvn_1691_1975.clause("3.2")
std.paper.drafting.Line(name: Text, colour: Count, width: Length, dash: List<Length> = [])
std.paper.drafting.Standard(code: Text, projection: Text, decimal: Text, general: Text, margins: List<Length>, hatch: List<Length>, text: Length, arrow: Length, pitch: Length, outline: Line, hidden: Line, centre: Line, thin: Line, hatching: Line, size: Line, letters: Line, frame: Line)
std.paper.drafting.Drafting
std.paper.drafting.drafting() -> Standard
std.paper.drafting.Iso: Drafting
std.paper.drafting.Tcvn: Drafting
std.paper.drafting.Asme: Drafting
std.paper.sheet.Cad(sheet: Text = "", scale: Ratio = 1, standard: Text = "", language: Text = "en", projection: Text = "", units: Text = "", views: List<Text> = [], aux: List<Aux> = [], details: List<Detail> = [], sheets: List<SheetOf> = [], style: Style = Style {}, margins: Margins = Margins {}, zones: Bool = false, picture: Bool = false, title: Title = Title {}, corner: List<Text> = [], heading: Text = "", tables: List<Table> = [], tolerance_table: Text = "", iso2768: Text = "", notes: List<Text> = [], requirements: Bool = true, general: Text = "", roughness: Text = "", finish: Text = "", edges: List<Length> = [], accuracy: Text = "", heat: Bool = false, kind: Text = "", whole: Bool = false, hatch: Bool = true, hidden: Bool = false, phantom: Bool = true, thru: Bool = false, teeth: Bool = true, thread: Thread = Thread {}, slant: Angle = 0 deg, knurl: Text = "", throat: Length = 0 mm, hex: Length = 0 mm, hex_both: Bool = false, cast: Bool = false, mend: Bool = true, circles: List<Length> = [], dims: List<Dim> = [], limits: Bool = false, marks: List<Mark> = [], shafts: Bool = true, tolerances: Tolerances = Tolerances {}, section_path: List<List<Length>> = [], half: Text = "", short: List<List<Length>> = [], open: List<Open> = [], medium: List<Medium> = [], ring: Text = "", rolling: Text = "", slope: Angle = 0 deg, carries: Text = "", split: Bool = false)
std.paper.sheet.Margins(left: Length = 10 mm, top: Length = 10 mm, right: Length = 10 mm, bottom: Length = 10 mm)
std.paper.sheet.Aux(of: Text = "", whole: Bool = false, moved: Bool = false)
std.paper.sheet.Thread(size: Text = "", pitch: Length = 0 mm)
std.paper.sheet.Tolerances(d: List<Length> = [], length: List<Length> = [], width: List<Length> = [], height: List<Length> = [])
std.paper.sheet.Style(comma: Bool = false, hatch: List<Length> = [], pitch: Length = 0 mm)
std.paper.sheet.Title(project: Text = "", name: Text = "", number: Text = "", drawn: Text = "", guided: Text = "", organisation: Text = "", quantity: Count = 1, page: Count = 1, pages: Count = 1)
std.paper.sheet.Table(place: Text, title: Text = "", widths: List<Length> = [], row: Length = 7 mm, rows: List<Row> = [])
std.paper.sheet.Row(name: Text, sign: Text = "", value: Text = "")
std.paper.sheet.Dim(diameter: Text = "", kind: Text = "", form: Text = "", side: Text = "", view: Text = "")
std.paper.sheet.Mark(datum: Text = "", tolerance: Text = "", value: Length = 0 mm, to: Text = "", ra: Ratio = 0, machined: Bool = false, face: Text = "", faces: List<Text> = [], side: Text = "", view: Text = "")
std.paper.sheet.Detail(of: Text, view: Text, r: Length, scale: Ratio = 1, boundary: Text = "")
std.paper.sheet.Open(of: Text = "", mode: Text = "", view: Text = "", half: Text = "", span: Ratio = 0.5, pad: Length = 2 mm, at: Length = 0 mm, r: Length = 0 mm, margin: Length = 0 mm, slice: List<Text> = [], outline: List<List<Length>> = [], exclude: List<Text> = [])
std.paper.sheet.Medium(of: Text = "", kind: Text = "", mode: Text = "", low: Length = 0 mm, high: Length = 0 mm, views: List<Text> = [])
std.paper.sheet.SheetOf(of: Text, accuracy: Text = "")
std.paper.sheet.Split(split: List<Text> = [])
std.paper.Paper(size: Text = "", standard: Text = "", language: Text = "en", scale: Ratio = 1, title: List<List<Text>> = [], views: List<View> = [], marks: List<Mark> = [], tables: List<Table> = [], notes: List<Text> = [])
std.paper.View(of: Text = "", from: Text = "", cut: List<Text> = [], scale: Ratio = 0, paper: Text = "", at: Length = 0 mm, r: Length = 0 mm, outline: List<List<Length>> = [], whole: List<Text> = [])
std.paper.Mark(of: Text = "", face: Text = "", faces: List<Text> = [], datum: Text = "", tolerance: Text = "", value: Length = 0 mm, to: Text = "", ra: Ratio = 0, rz: Ratio = 0, machined: Bool = false, sizes: List<Text> = [], diameter: Text = "", form: Text = "", medium: Text = "", low: Length = 0 mm, high: Length = 0 mm, view: Text = "", side: Text = "")
std.paper.Table(place: Text, title: Text = "", widths: List<Length> = [], row: Length = 7 mm, rows: List<List<Text>> = [])
std.physics.body.BodyKind {Rigid, Deformable, Cloth, Fluid}
std.physics.body.Constitutive
std.physics.body.ContinuumBody(kind: BodyKind = .Rigid, mass: Mass = 1 kg, youngs_modulus: Pressure = 205 GPa, poisson: Ratio = 0.29, yield_strength: Pressure = 360 MPa, density: Density = 7850 kg/m3, damping: Ratio = 0.02)
std.physics.body.axial_strain(current_len: Length, rest_len: Length) -> Ratio
std.physics.body.hooke_stress(strain: Ratio, youngs_modulus: Pressure) -> Pressure
std.physics.body.yield_safety_factor(yield_strength: Pressure, peak_stress: Pressure) -> Ratio
std.physics.body.von_mises_plane(sx: Pressure, sy: Pressure, txy: Pressure) -> Pressure
std.physics.cloth.ClothSheet(width: Length = 2.15 m, height: Length = 1.55 m, cols: Count = 54, rows: Count = 34, total_mass: Mass = 1.2 kg, gather: Ratio = 0.82, stretch_stiffness: Ratio = 0.96, bend_stiffness: Ratio = 0.34, pin_every: Count = 5, gravity: GravityField = GravityField(), wind: WindField = WindField(), collision: CollisionSurface = CollisionSurface(kind: .Sphere, margin: 18 mm, self_collide: true))
std.physics.contact.ColliderKind {Plane, Sphere, Capsule, Box, Mesh}
std.physics.contact.CollisionSurface(kind: ColliderKind = .Sphere, margin: Length = 2 mm, friction: Ratio = 0.3, restitution: Ratio = 0.0, self_collide: Bool = false, active: Bool = true)
std.physics.contact.PinConstraint(x: Length = 0 m, y: Length = 0 m, z: Length = 0 m, fixed: Bool = true)
std.physics.contact.coulomb_friction_limit(normal_force: Force, mu: Ratio) -> Force
std.physics.contact.non_penetrating(gap: Length, margin: Length)
std.physics.electromag.SolenoidActuator(turns: Count = 400, current: Current = 2 A, air_gap: Length = 1 mm, pole_area: Area = 200 mm2, coil_resistance: Resistance = 4 Ohm)
std.physics.electromag.IdealTransformer(n_primary: Count = 100, n_secondary: Count = 20, v_primary: Voltage = 240 V, i_secondary: Current = 5 A)
std.physics.electromag.lorentz_wire_force(flux_density: MagneticFluxDensity, current: Current, wire_len: Length) -> Force
std.physics.electromag.airgap_pull_force(flux_density: MagneticFluxDensity, pole_area: Area) -> Force
std.physics.electromag.solenoid_flux_density(turns: Count, current: Current, air_gap: Length) -> MagneticFluxDensity
std.physics.electromag.magnetic_energy_density(flux_density: MagneticFluxDensity) -> Pressure
std.physics.electromag.faraday_emf(turns: Count, flux_delta: MagneticFlux, time_delta: Time) -> Voltage
std.physics.electromag.copper_skin_depth(freq: Frequency, rel_permeability: Ratio) -> Length
std.physics.electromag.transformer_secondary_voltage(v_primary: Voltage, n_primary: Count, n_secondary: Count) -> Voltage
std.physics.electromag.transformer_primary_current(i_secondary: Current, n_primary: Count, n_secondary: Count) -> Current
std.physics.field.ForceField
std.physics.field.GravityField(g: Accel = 9.80665 m/s2, active: Bool = true, name: Text = "Earth gravity")
std.physics.field.WindField(speed: Velocity = 4 m/s, turbulence: Ratio = 0.35, spatial_scale: Length = 0.7 m, seed: Count = 42, air_density: Density = 1.225 kg/m3, active: Bool = true, name: Text = "Seeded curl wind")
std.physics.field.ThermalField(ambient: Temp = 293.15 K, convection_h: Ratio = 10, name: Text = "Ambient thermal")
std.physics.field.gravity_force(mass: Mass, g: Accel) -> Force
std.physics.field.dynamic_wind_pressure(rho: Density, v: Velocity) -> Pressure
std.physics.field.wind_drag_force(rho: Density, v: Velocity, area: Area, cd: Ratio) -> Force
std.physics.fluid.FlowRegime {Laminar, Transitional, Turbulent}
std.physics.fluid.PipeSegment(diameter: Length = 25 mm, length: Length = 2 m, velocity: Velocity = 1.5 m/s, density: Density = 998 kg/m3, viscosity: Viscosity = 0.001 Pa*s, friction_factor: Ratio = 0.025)
std.physics.fluid.reynolds_number(rho: Density, velocity: Velocity, char_len: Length, viscosity: Viscosity) -> Ratio
std.physics.fluid.flow_regime(re: Ratio) -> FlowRegime
std.physics.fluid.poiseuille_friction(re: Ratio) -> Ratio
std.physics.fluid.darcy_pressure_drop(f: Ratio, length: Length, diameter: Length, rho: Density, velocity: Velocity) -> Pressure
std.physics.fluid.continuity_velocity(v1: Velocity, a1: Area, a2: Area) -> Velocity
std.physics.fluid.mach_number(velocity: Velocity, speed_of_sound: Velocity) -> Ratio
std.physics.fluid.bernoulli_pressure(p1: Pressure, rho: Density, v1: Velocity, v2: Velocity, g: Accel, dz: Length) -> Pressure
std.physics.thermal.ThermalResistance = 1 K / 1 W
std.physics.thermal.ThermalWall(thickness: Length = 10 mm, area: Area = 0.05 m2, conductivity: ThermalConductivity = 150 W/m/K)
std.physics.thermal.HeatSink(base_area: Area = 0.01 m2, fin_area: Area = 0.08 m2, convection_h: HeatTransferCoeff = 25 W/m2/K, ambient_temp: Temp = 298.15 K, heat_load: Power = 40 W)
std.physics.thermal.fourier_heat_flow(conductivity: ThermalConductivity, area: Area, delta_t: Temp, thickness: Length) -> Power
std.physics.thermal.newton_convection_flow(h: HeatTransferCoeff, area: Area, delta_t: Temp) -> Power
std.physics.thermal.radiation_heat_flow(emissivity: Ratio, area: Area, t_surface: Temp, t_ambient: Temp) -> Power
std.physics.thermal.biot_number(h: HeatTransferCoeff, char_len: Length, conductivity: ThermalConductivity) -> Ratio
std.physics.thermal.lumped_capacitance_ok(h: HeatTransferCoeff, char_len: Length, conductivity: ThermalConductivity) -> Bool
std.physics.thermal.series_thermal_delta_t(heat_load: Power, r1: ThermalResistance, r2: ThermalResistance) -> Temp
std.physics.waves.AcousticMedium(name: Text = "Air 20C", density: Density = 1.204 kg/m3, sound_speed: Velocity = 343 m/s)
std.physics.waves.ThinLens(focal_length: Length = 50 mm, aperture_diameter: Length = 25 mm, object_distance: Length = 200 mm)
std.physics.waves.wavelength(wave_speed: Velocity, freq: Frequency) -> Length
std.physics.waves.wave_frequency(wave_speed: Velocity, wave_len: Length) -> Frequency
std.physics.waves.spl_db(rms_pressure: Pressure, ref_pressure: Pressure) -> Ratio
std.physics.waves.doppler_observed_freq(source_freq: Frequency, wave_speed: Velocity, observer_speed: Velocity, source_speed: Velocity) -> Frequency
std.physics.waves.thin_lens_image_distance(focal_length: Length, object_distance: Length) -> Length
std.physics.waves.snell_refract_angle(theta_in: Angle, n1: Ratio, n2: Ratio) -> Angle
std.physics.waves.rayleigh_angular_limit(wave_len: Length, aperture: Length) -> Angle
std.physics.waves.total_internal_reflection_ok(theta_in: Angle, n1: Ratio, n2: Ratio) -> Bool
std.robotics.actuators.actuator.ActuatorClass {QddPlanetary, CollaborativeHarmonic, IndustrialCycloidal, DirectDrive}
std.robotics.actuators.actuator.EncoderKind {Magnetic14Bit, Magnetic19Bit, Optical20Bit, DualAbsolute}
std.robotics.actuators.actuator.JointActuatorPort
std.robotics.actuators.actuator.encoder_bits(enc: EncoderKind) -> Count
std.robotics.actuators.actuator.encoder_resolution_deg(enc: EncoderKind) -> Angle
std.robotics.actuators.actuator.actuator_reflected_inertia(j_motor: Inertia, ratio: Ratio) -> Inertia
std.robotics.actuators.actuator.actuator_inertia_mismatch(j_load: Inertia, j_motor: Inertia, ratio: Ratio) -> Ratio
std.robotics.actuators.actuator.actuator_output_torque(i_phase: Current, kt_nm_per_a: Ratio, ratio: Ratio, eff: Ratio) -> Torque
std.robotics.actuators.actuator.actuator_output_speed(omega_motor: AngularVelocity, ratio: Ratio) -> AngularVelocity
std.robotics.actuators.actuator.actuator_backdrive_torque(friction_in: Torque, ratio: Ratio, eff_back: Ratio) -> Torque
std.robotics.actuators.actuator.actuator_copper_loss(i_phase: Current, rm: Resistance) -> Power
std.robotics.actuators.actuator.actuator_winding_temp(t_ambient: Temperature, power_loss: Power, r_th_k_per_w: Ratio) -> Temperature
std.robotics.actuators.actuator.JointActuator(kind: ActuatorClass = .QddPlanetary given "joint actuator architecture", encoder: EncoderKind = .Magnetic19Bit given "joint position feedback encoder", region: BodyRegion = .Chest per "ISO/TS 15066:2016#Table-A.2", ratio: Ratio = 9.0 given "gearbox reduction ratio", gear_eff: Ratio = 0.92 given "forward gearbox efficiency", eff_back: Ratio = 0.85 given "backdrive gearbox efficiency", kt_nm_per_a: Ratio = 0.16 given "motor torque constant in Nm/A", rm: Resistance = 0.18 Ohm given "winding resistance", v_bus: Voltage = 48 V given "DC bus voltage", i_phase: Current = 14 A given "operating phase current", omega_motor: AngularVelocity = 900 rpm given "motor rotor speed", j_motor: Inertia = 0.00018 kg * m2 given "motor rotor inertia", j_load: Inertia = 0.12 kg * m2 given "output link inertia", friction_in: Torque = 0.03 Nm given "motor-side Coulomb friction", max_backdrive_torque: Torque = 2.0 Nm given "backdrivability threshold", r_th_k_per_w: Ratio = 1.1 given "actuator thermal resistance in K/W", t_ambient: Temperature = 30 degC given "ambient operating temperature", t_winding_max: Temperature = 120 degC given "maximum allowable winding temperature", m_robot_seg: Mass = 6.5 kg given "moving robot segment mass", m_payload: Mass = 2.0 kg given "carried payload mass", m_body: Mass = 40.0 kg given "effective human body-region mass", link_len: Length = 0.35 m given "distal link radius to contact point") requires ratio >= 1 && gear_eff > 0 && gear_eff <= 1 && eff_back > 0 && eff_back <= 1 && j_motor > 0 kg * m2, "valid actuator parameters"
std.robotics.actuators.actuator.actuator_reflected_inertia_sq(j: Inertia in 0.0001 kg * m2..0.001 kg * m2)
std.robotics.actuators.ballscrew.BallscrewEndFix {FixedFree, SupportedSupported, FixedSupported, FixedFixed}
std.robotics.actuators.ballscrew.BallscrewSize {BS1204, BS1605, BS2005, BS2510, BS3210, BS4010, BS5020}
std.robotics.actuators.ballscrew.BallscrewGrade {C0, C1, C3, C5, C7}
std.robotics.actuators.ballscrew.BallscrewNut
std.robotics.actuators.ballscrew.bs_d0(s: BallscrewSize) -> Length
std.robotics.actuators.ballscrew.bs_lead(s: BallscrewSize) -> Length
std.robotics.actuators.ballscrew.bs_root_d(s: BallscrewSize) -> Length
std.robotics.actuators.ballscrew.bs_dyn_ca(s: BallscrewSize) -> Force
std.robotics.actuators.ballscrew.bs_stat_c0a(s: BallscrewSize) -> Force
std.robotics.actuators.ballscrew.bs_lead_error_300mm(g: BallscrewGrade) -> Length
std.robotics.actuators.ballscrew.bs_buckling_factor(fix: BallscrewEndFix) -> Ratio
std.robotics.actuators.ballscrew.bs_whirl_lambda_sq(fix: BallscrewEndFix) -> Ratio
std.robotics.actuators.ballscrew.bs_second_moment_area(d_root: Length) -> SecondMomentArea
std.robotics.actuators.ballscrew.bs_buckling_load(d_root: Length, span: Length, e_mod: Stress, fix: BallscrewEndFix) -> Force
std.robotics.actuators.ballscrew.bs_critical_omega(d_root: Length, span: Length, e_mod: Stress, density: Density, fix: BallscrewEndFix) -> AngularVelocity
std.robotics.actuators.ballscrew.bs_l10_revs(ca: Force, f_a: Force, load_factor: Ratio) -> Ratio
std.robotics.actuators.ballscrew.bs_l10_hours(ca: Force, f_a: Force, load_factor: Ratio, omega: AngularVelocity) -> Time
std.robotics.actuators.ballscrew.bs_linear_speed(lead: Length, omega: AngularVelocity) -> Velocity
std.robotics.actuators.ballscrew.bs_driving_torque(f_a: Force, lead: Length, eff: Ratio) -> Torque
std.robotics.actuators.ballscrew.bs_backdrive_torque(f_a: Force, lead: Length, eff_back: Ratio) -> Torque
std.robotics.actuators.ballscrew.Ballscrew(size: BallscrewSize = .BS2510 per "ISO 3408-5:2006#4", grade: BallscrewGrade = .C3 per "ISO 3408-5:2006#4", end_fix: BallscrewEndFix = .FixedSupported per "ISO 3408-5:2006#4", span: Length = 900 mm given "bearing-to-bearing unsupported length", f_axial: Force = 3.5 kN given "equivalent dynamic axial load", f_axial_peak: Force = 6.0 kN given "peak compressive axial load", omega: AngularVelocity = 1500 rpm given "screw rotational speed", load_factor: Ratio = 1.2 per "ISO 3408-5:2006#4", eff: Ratio = 0.90 per "ISO 3408-5:2006#4", e_mod: Stress = 205 GPa per "ISO 3408-5:2006#4", density: Density = 7850 kg/m3 per "ISO 3408-5:2006#4", l10_min_revs: Ratio = 50000000 per "ISO 3408-5:2006#4") requires span > 0 mm && f_axial > 0 N && f_axial_peak >= f_axial && omega > 0 rad/s, "positive ballscrew operating values"
std.robotics.actuators.ballscrew.bs_root_smaller_than_nominal(s: BallscrewSize) per "ISO 3408-5:2006#4"
std.robotics.actuators.ballscrew.bs_buckling_drops_with_span(l: Length in 400 mm..1200 mm) per "ISO 3408-5:2006#4"
std.robotics.actuators.ballscrew.bs_driving_torque_scales_with_load(f: Force in 500 N..8000 N) per "ISO 3408-5:2006#4"
std.robotics.actuators.bldc.MotorForm {Frameless, Housed, Outrunner, Inrunner}
std.robotics.actuators.bldc.MotorDutyClass {S1Continuous, S2ShortTime, S3Intermittent, S6ContinuousPeriodic}
std.robotics.actuators.bldc.MotorFrame {Size40, Size60, Size80, Size90, Size110, Size130}
std.robotics.actuators.bldc.UnitEfficiency = Ratio where self > 0 && self <= 1
std.robotics.actuators.bldc.WindingTemp = Temperature where self >= 233.15 K && self <= 453.15 K
std.robotics.actuators.bldc.MotorMountingFace
std.robotics.actuators.bldc.frame_outer_d(f: MotorFrame) -> Length
std.robotics.actuators.bldc.frame_length(f: MotorFrame) -> Length
std.robotics.actuators.bldc.frame_mass(f: MotorFrame) -> Mass
std.robotics.actuators.bldc.frame_rotor_inertia(f: MotorFrame) -> Inertia
std.robotics.actuators.bldc.frame_r_th_k_per_w(f: MotorFrame) -> Ratio
std.robotics.actuators.bldc.frame_cont_current(f: MotorFrame) -> Current
std.robotics.actuators.bldc.frame_peak_current(f: MotorFrame) -> Current
std.robotics.actuators.bldc.bldc_torque(kt_nm_per_a: Ratio, current: Current) -> Torque
std.robotics.actuators.bldc.bldc_copper_loss(current: Current, rm: Resistance) -> Power
std.robotics.actuators.bldc.bldc_motor_constant(kt_nm_per_a: Ratio, rm: Resistance) -> Ratio
std.robotics.actuators.bldc.bldc_no_load_speed(kv_rpm_per_v: Ratio, v_bus: Voltage) -> AngularVelocity
std.robotics.actuators.bldc.bldc_back_emf(kv_rpm_per_v: Ratio, omega: AngularVelocity) -> Voltage
std.robotics.actuators.bldc.bldc_max_current_at_speed(v_bus: Voltage, kv_rpm_per_v: Ratio, omega: AngularVelocity, rm: Resistance) -> Current
std.robotics.actuators.bldc.bldc_speed_at_load(v_bus: Voltage, current: Current, rm: Resistance, kv_rpm_per_v: Ratio) -> AngularVelocity
std.robotics.actuators.bldc.bldc_mech_power(torque: Torque, omega: AngularVelocity) -> Power
std.robotics.actuators.bldc.bldc_efficiency(torque: Torque, omega: AngularVelocity, current: Current, rm: Resistance, core_loss: Power) -> Ratio
std.robotics.actuators.bldc.bldc_temp_rise(power_loss: Power, r_th_k_per_w: Ratio) -> Temp
std.robotics.actuators.bldc.bldc_winding_temp(t_ambient: Temperature, power_loss: Power, r_th_k_per_w: Ratio) -> Temperature
std.robotics.actuators.bldc.bldc_duty_rms_current(i_peak: Current, duty_cycle: UnitEfficiency) -> Current
std.robotics.actuators.bldc.BldcMotor(frame: MotorFrame = .Size80 given "motor frame size (catalog)", form: MotorForm = .Frameless given "motor construction form", duty: MotorDutyClass = .S1Continuous per "IEC 60034-1:2022#4", kt_nm_per_a: Ratio = 0.19 given "motor torque constant in Nm/A", kv_rpm_per_v: Ratio = 50.0 given "motor velocity constant in rpm/V", rm: Resistance = 0.22 Ohm given "phase-to-phase winding resistance", v_bus: Voltage = 48 V given "DC bus supply voltage", i_cmd: Current = 10 A given "operating phase current", i_peak_cmd: Current = 28 A given "short-time peak current", duty_cycle: UnitEfficiency = 0.18 given "intermittent duty cycle fraction", omega: AngularVelocity = 1500 rpm given "operating shaft speed", core_loss: Power = 8 W given "iron and mechanical drag loss", t_ambient: Temperature = 35 degC given "ambient operating temperature", t_winding_max: WindingTemp = 130 degC given "maximum allowable winding temperature") requires kt_nm_per_a > 0 && kv_rpm_per_v > 0 && rm > 0 Ohm && v_bus > 0 V, "positive electrical constants"
std.robotics.actuators.bldc.frame_peak_exceeds_cont(f: MotorFrame)
std.robotics.actuators.bldc.bldc_copper_loss_quadratic(i: Current in 2 A..20 A, r: Resistance in 0.1 Ohm..2.0 Ohm)
std.robotics.actuators.bldc.bldc_torque_linear_in_current(i: Current in 1 A..30 A)
std.robotics.actuators.linear_rail.RailSize {Size15, Size20, Size25, Size30, Size35, Size45}
std.robotics.actuators.linear_rail.PreloadClass {Z0Light, Z1Medium, Z2Heavy}
std.robotics.actuators.linear_rail.LinearRailCarriage
std.robotics.actuators.linear_rail.rail_width(s: RailSize) -> Length
std.robotics.actuators.linear_rail.rail_height(s: RailSize) -> Length
std.robotics.actuators.linear_rail.rail_bolt_pitch(s: RailSize) -> Length
std.robotics.actuators.linear_rail.rail_carriage_len(s: RailSize) -> Length
std.robotics.actuators.linear_rail.rail_dyn_c(s: RailSize) -> Force
std.robotics.actuators.linear_rail.rail_stat_c0(s: RailSize) -> Force
std.robotics.actuators.linear_rail.rail_allow_mx(s: RailSize) -> Torque
std.robotics.actuators.linear_rail.rail_allow_my(s: RailSize) -> Torque
std.robotics.actuators.linear_rail.rail_allow_mz(s: RailSize) -> Torque
std.robotics.actuators.linear_rail.rail_preload_ratio(p: PreloadClass) -> Ratio
std.robotics.actuators.linear_rail.rail_preload_force(dyn_c: Force, p: PreloadClass) -> Force
std.robotics.actuators.linear_rail.rail_moment_utilization(mx: Torque, my: Torque, mz: Torque, allow_mx: Torque, allow_my: Torque, allow_mz: Torque) -> Ratio
std.robotics.actuators.linear_rail.rail_equiv_load(f_radial: Force, f_lateral: Force, mx: Torque, my: Torque, mz: Torque, stat_c0: Force, allow_mx: Torque, allow_my: Torque, allow_mz: Torque) -> Force
std.robotics.actuators.linear_rail.rail_l10_km(dyn_c: Force, p_equiv: Force, load_factor: Ratio, hardness_factor: Ratio) -> Length
std.robotics.actuators.linear_rail.rail_static_safety(stat_c0: Force, p_equiv: Force) -> Ratio
std.robotics.actuators.linear_rail.rail_travel_life_hours(l10_dist: Length, mean_speed: Velocity) -> Time
std.robotics.actuators.linear_rail.LinearGuideway(size: RailSize = .Size25 per "ISO 14728-1:2017#5", preload: PreloadClass = .Z1Medium per "ISO 14728-1:2017#5", f_radial: Force = 2.4 kN given "normal carriage load", f_lateral: Force = 0.8 kN given "lateral carriage load", mx: Torque = 65 Nm given "roll moment on carriage", my: Torque = 45 Nm given "pitch moment on carriage", mz: Torque = 35 Nm given "yaw moment on carriage", travel_speed: Velocity = 0.8 m/s given "mean carriage travel speed", load_factor: Ratio = 1.2 per "ISO 14728-1:2017#5", hardness_factor: Ratio = 1.0 per "ISO 14728-1:2017#5", l10_min_km: Length = 200 km per "ISO 14728-1:2017#5", min_static_sf: Ratio = 2.0 per "ISO 14728-1:2017#5") requires travel_speed > 0 m/s && load_factor >= 1.0, "valid linear rail operating inputs"
std.robotics.actuators.linear_rail.rail_static_exceeds_dynamic(s: RailSize) per "ISO 14728-1:2017#5"
std.robotics.actuators.linear_rail.rail_l10_decreases_with_load(p: Force in 2 kN..15 kN) per "ISO 14728-1:2017#5"
std.robotics.actuators.wrist_flange.WristFlangeSize {F31_5, F40, F50, F63, F80, F100, F125}
std.robotics.actuators.wrist_flange.RobotToolFlange
std.robotics.actuators.wrist_flange.wrist_flange_pcd(s: WristFlangeSize) -> Length
std.robotics.actuators.wrist_flange.wrist_flange_outer_d(s: WristFlangeSize) -> Length
std.robotics.actuators.wrist_flange.wrist_flange_pilot_d(s: WristFlangeSize) -> Length
std.robotics.actuators.wrist_flange.wrist_flange_pilot_depth(s: WristFlangeSize) -> Length
std.robotics.actuators.wrist_flange.wrist_flange_bolt_count(s: WristFlangeSize) -> Count
std.robotics.actuators.wrist_flange.wrist_flange_bolt_d(s: WristFlangeSize) -> Length
std.robotics.actuators.wrist_flange.wrist_flange_dowel_d(s: WristFlangeSize) -> Length
std.robotics.actuators.wrist_flange.wrist_flange_max_payload(s: WristFlangeSize) -> Mass
std.robotics.actuators.wrist_flange.wrist_flange_max_moment(s: WristFlangeSize) -> Torque
std.robotics.actuators.wrist_flange.wrist_flange_max_torque(s: WristFlangeSize) -> Torque
std.robotics.actuators.wrist_flange.wrist_flange_radial_margin(s: WristFlangeSize) -> Length
std.robotics.actuators.wrist_flange.wrist_flange_pilot_wall(s: WristFlangeSize) -> Length
std.robotics.actuators.wrist_flange.wrist_flange_bolt_tension(moment: Torque, axial_f: Force, s: WristFlangeSize) -> Force
std.robotics.actuators.wrist_flange.wrist_flange_bolt_shear(torque: Torque, radial_f: Force, s: WristFlangeSize) -> Force
std.robotics.actuators.wrist_flange.wrist_flange_payload_moment(payload_mass: Mass, com_offset: Length, g_accel: Acceleration) -> Torque
std.robotics.actuators.wrist_flange.wrist_flange_envelope_ok(s: WristFlangeSize, payload_mass: Mass, moment: Torque, torque: Torque) -> Bool
std.robotics.actuators.wrist_flange.WristFlange(size: WristFlangeSize = .F50 per "ISO 9409-1:2004#5", payload_mass: Mass = 6 kg given "end-effector plus workpiece mass", com_offset: Length = 0.14 m given "payload center of mass lever arm", accel_peak: Acceleration = 15 m/s2 given "peak robot wrist acceleration", applied_torque: Torque = 28 Nm given "peak torsional tool load", axial_force: Force = 120 N given "peak axial process force", radial_force: Force = 90 N given "peak radial process force", bolt_allow_tension: Force = 4500 N given "allowable axial tension per flange bolt", bolt_allow_shear: Force = 2800 N given "allowable shear load per flange bolt") requires payload_mass >= 0 kg && com_offset >= 0 m && accel_peak >= 0 m/s2, "non-negative wrist load inputs"
std.robotics.actuators.wrist_flange.wrist_flange_diameters_ordered(s: WristFlangeSize) per "ISO 9409-1:2004#5"
std.robotics.actuators.wrist_flange.wrist_flange_bolt_tension_monotonic(m: Torque in 5 Nm..150 Nm)
std.robotics.drives.cycloidal.CycloidalSize {C10, C20, C40, C80, C110, C160}
std.robotics.drives.cycloidal.PinCount = Count where self >= 12 && self <= 120
std.robotics.drives.cycloidal.CycloidalFlange
std.robotics.drives.cycloidal.cycloidal_outer_d(s: CycloidalSize) -> Length
std.robotics.drives.cycloidal.cycloidal_pin_pitch_r(s: CycloidalSize) -> Length
std.robotics.drives.cycloidal.cycloidal_disc_width(s: CycloidalSize) -> Length
std.robotics.drives.cycloidal.cycloidal_rated_torque(s: CycloidalSize) -> Torque
std.robotics.drives.cycloidal.cycloidal_shock_limit(rated_torque: Torque) -> Torque
std.robotics.drives.cycloidal.cycloidal_stiffness_nm_per_rad(s: CycloidalSize) -> Ratio
std.robotics.drives.cycloidal.cycloidal_max_input_rpm(s: CycloidalSize) -> AngularVelocity
std.robotics.drives.cycloidal.cycloidal_ratio(z_pins: PinCount) -> Count
std.robotics.drives.cycloidal.cycloidal_output_speed(omega_in: AngularVelocity, z_pins: PinCount) -> AngularVelocity
std.robotics.drives.cycloidal.cycloidal_short_width_factor(eccentricity: Length, pin_pitch_r: Length, z_pins: PinCount) -> Ratio
std.robotics.drives.cycloidal.cycloidal_pin_force_peak(torque_out: Torque, z_pins: PinCount, pin_pitch_r: Length) -> Force
std.robotics.drives.cycloidal.cycloidal_hertz_contact_stress(f_pin: Force, e_eff: Stress, r_eff: Length, disc_width: Length) -> Stress
std.robotics.drives.cycloidal.cycloidal_contact_margin(allow_stress: Stress, contact_stress: Stress) -> Ratio
std.robotics.drives.cycloidal.cycloidal_shock_factor(shock_torque: Torque, rated_torque: Torque) -> Ratio
std.robotics.drives.cycloidal.cycloidal_twist_angle(torque_out: Torque, stiffness_nm_per_rad: Ratio) -> Angle
std.robotics.drives.cycloidal.cycloidal_power_loss(torque_out: Torque, omega_out: AngularVelocity, eff: Ratio) -> Power
std.robotics.drives.cycloidal.CycloidalDrive(size: CycloidalSize = .C40 given "cycloidal frame size (catalog)", z_pins: PinCount = 42 given "outer ring pin count", eccentricity: Length = 0.8 mm given "cam eccentricity", pin_radius: Length = 3.0 mm given "outer ring pin radius", omega_in: AngularVelocity = 2000 rpm given "input shaft speed", torque_out: Torque = 350 Nm given "nominal output torque", shock_torque_out: Torque = 1800 Nm given "peak emergency shock torque", eff: Ratio = 0.88 given "nominal meshing efficiency", e_eff: Stress = 113 GPa given "effective Hertzian contact modulus", allow_contact: Stress = 1500 MPa given "allowable pin-lobe Hertzian contact stress", max_twist: Angle = 0.15 deg given "maximum torsional windup budget") requires eccentricity > 0 mm && pin_radius > 0 mm && torque_out > 0 Nm && omega_in > 0 rad/s, "positive cycloidal parameters"
std.robotics.drives.cycloidal.cycloidal_pin_force_scales(t: Torque in 100 Nm..800 Nm)
std.robotics.drives.harmonic.HarmonicSize {H14, H17, H20, H25, H32, H40}
std.robotics.drives.harmonic.HarmonicRatioCode {R50, R80, R100, R120, R160}
std.robotics.drives.harmonic.HarmonicRatio = Ratio where self >= 50 && self <= 160
std.robotics.drives.harmonic.LostMotionAngle = Angle where self >= 0 deg && self <= (1 deg) / 60
std.robotics.drives.harmonic.HarmonicFlange
std.robotics.drives.harmonic.harmonic_ratio_value(code: HarmonicRatioCode) -> HarmonicRatio
std.robotics.drives.harmonic.harmonic_outer_d(s: HarmonicSize) -> Length
std.robotics.drives.harmonic.harmonic_axial_len(s: HarmonicSize) -> Length
std.robotics.drives.harmonic.harmonic_rated_torque(s: HarmonicSize) -> Torque
std.robotics.drives.harmonic.harmonic_peak_repeat_torque(s: HarmonicSize) -> Torque
std.robotics.drives.harmonic.harmonic_momentary_torque(s: HarmonicSize) -> Torque
std.robotics.drives.harmonic.harmonic_stiffness_nm_per_rad(s: HarmonicSize) -> Ratio
std.robotics.drives.harmonic.harmonic_max_input_rpm(s: HarmonicSize) -> AngularVelocity
std.robotics.drives.harmonic.harmonic_efficiency_nom(ratio: HarmonicRatioCode) -> Ratio
std.robotics.drives.harmonic.harmonic_lost_motion_arcmin(s: HarmonicSize) -> Ratio
std.robotics.drives.harmonic.harmonic_output_speed(omega_in: AngularVelocity, ratio: HarmonicRatio) -> AngularVelocity
std.robotics.drives.harmonic.harmonic_input_torque(torque_out: Torque, ratio: HarmonicRatio, eff: Ratio) -> Torque
std.robotics.drives.harmonic.harmonic_twist_angle(torque_out: Torque, stiffness_nm_per_rad: Ratio) -> Angle
std.robotics.drives.harmonic.harmonic_power_loss(torque_out: Torque, omega_out: AngularVelocity, eff: Ratio) -> Power
std.robotics.drives.harmonic.harmonic_flexspline_life_rev(rated_torque: Torque, load_torque: Torque, base_life_rev: Ratio) -> Ratio
std.robotics.drives.harmonic.harmonic_flexspline_life_hours(rated_torque: Torque, load_torque: Torque, omega_out: AngularVelocity, base_life_rev: Ratio) -> Time
std.robotics.drives.harmonic.harmonic_reflected_inertia(j_motor: Inertia, ratio: HarmonicRatio) -> Inertia
std.robotics.drives.harmonic.HarmonicDrive(size: HarmonicSize = .H20 given "harmonic drive frame size (catalog)", ratio_code: HarmonicRatioCode = .R100 given "harmonic drive reduction ratio code", omega_in: AngularVelocity = 3000 rpm given "input wave-generator speed", torque_out: Torque = 32 Nm given "nominal output torque", peak_torque_out: Torque = 70 Nm given "peak acceleration torque", momentary_torque_out: Torque = 120 Nm given "emergency stop torque", lost_motion: LostMotionAngle = 0.01 deg given "allowable lost motion", base_life_rev: Ratio = 20000000 given "catalog L10 base fatigue life in revolutions", life_min: Time = 10000 h given "minimum target service life", max_twist: Angle = 0.25 deg given "maximum torsional windup budget") requires torque_out > 0 Nm && omega_in > 0 rad/s, "positive operating load and speed"
std.robotics.drives.harmonic.harmonic_torques_ordered(s: HarmonicSize)
std.robotics.drives.harmonic.harmonic_ratio_in_band(c: HarmonicRatioCode)
std.robotics.drives.harmonic.harmonic_twist_linear(t: Torque in 10 Nm..100 Nm)
std.robotics.drives.tendon.TendonMaterial {Uhmwpe, Steel7x19, Steel7x7, TungstenWire}
std.robotics.drives.tendon.BendFatigueRatio = Ratio where self >= 16
std.robotics.drives.tendon.TendonAnchor
std.robotics.drives.tendon.tendon_mbl_stress(m: TendonMaterial) -> Stress
std.robotics.drives.tendon.tendon_modulus(m: TendonMaterial) -> Stress
std.robotics.drives.tendon.tendon_min_dd_ratio(m: TendonMaterial) -> BendFatigueRatio
std.robotics.drives.tendon.tendon_capstan_mu(m: TendonMaterial) -> Ratio
std.robotics.drives.tendon.tendon_area(cable_d: Length) -> Area
std.robotics.drives.tendon.tendon_mbl(m: TendonMaterial, cable_d: Length) -> Force
std.robotics.drives.tendon.tendon_dd_ratio(pulley_d: Length, cable_d: Length) -> Ratio
std.robotics.drives.tendon.tendon_bending_strain(cable_d: Length, pulley_d: Length) -> Ratio
std.robotics.drives.tendon.tendon_capstan_gain(mu: Ratio, wrap_angle: Angle) -> Ratio
std.robotics.drives.tendon.tendon_slack_tension(tight_tension: Force, mu: Ratio, wrap_angle: Angle) -> Force
std.robotics.drives.tendon.tendon_peak_load(pretension: Force, peak_pinch_load: Force) -> Force
std.robotics.drives.tendon.tendon_safety_factor(mbl: Force, pretension: Force, peak_pinch_load: Force) -> Ratio
std.robotics.drives.tendon.tendon_axial_stretch(load: Force, cable_len: Length, cable_d: Length, m: TendonMaterial) -> Length
std.robotics.drives.tendon.tendon_drive_torque(tension_diff: Force, pulley_d: Length) -> Torque
std.robotics.drives.tendon.TendonDrive(material: TendonMaterial = .Uhmwpe given "tendon cable material", cable_d: Length = 1.2 mm given "nominal tendon diameter", pulley_d: Length = 24 mm given "capstan or routing pulley pitch diameter", cable_len: Length = 420 mm given "active tendon span length", wrap_angle: Angle = 180 deg given "capstan pulley wrap angle", pretension: Force = 60 N given "static tendon pretension", peak_pinch_load: Force = 220 N given "peak grasp or pinch load", min_safety_factor: Ratio = 4.0 given "minimum breaking load safety factor", max_stretch: Length = 1.5 mm given "elastic elongation budget") requires cable_d > 0 mm && pulley_d > 0 mm && cable_len > 0 mm && wrap_angle >= 0 deg, "positive tendon drive dimensions"
std.robotics.drives.tendon.tendon_min_dd_at_least_16(m: TendonMaterial)
std.robotics.drives.tendon.tendon_capstan_monotonic(wrap: Angle in 30 deg..360 deg)
std.robotics.drives.tendon.tendon_mbl_grows_with_diameter(d: Length in 0.6 mm..3.0 mm)
std.robotics.kinematics.JointKind {Revolute, Prismatic, Continuous, Fixed, Spherical}
std.robotics.kinematics.gravity_torque(mass: Mass, lever: Length, g: Accel) -> Torque
std.robotics.kinematics.joint_power(torque: Torque, omega: AngularVelocity) -> Power
std.robotics.kinematics.reflected_motor_torque(load_torque: Torque, gear_ratio: Ratio, efficiency: Ratio) -> Torque
std.robotics.kinematics.tangential_speed(omega: AngularVelocity, radius: Length) -> Velocity
std.robotics.kinematics.within_angle_limits(q: Angle, lower: Angle, upper: Angle) -> Bool
std.robotics.kinematics.torque_margin_ok(required: Torque, rated: Torque, factor: Ratio) -> Bool
std.robotics.kinematics.RigidLink(name: Text = "link", mass: Mass = 1 kg, length: Length = 200 mm, com_ratio: Ratio = 0.5)
std.robotics.kinematics.RevoluteJoint(name: Text = "joint", lower: Angle = -90 deg, upper: Angle = 90 deg, max_torque: Torque = 30 Nm, max_speed: AngularVelocity = 10 rad/s, gear_ratio: Ratio = 10, efficiency: Ratio = 0.9)
std.robotics.kinematics.gravity_torque_linear_in_lever(l: Length in 50 mm..1000 mm)
std.robotics.kinematics.reflected_torque_decreases_with_ratio(n: Ratio in 2..50)
std.robotics.safety.BodyRegion {SkullForehead, Neck, BackShoulders, Chest, Abdomen, UpperArm, ForearmWrist, HandFingers}
std.robotics.safety.cobot_max_force_quasi(region: BodyRegion) -> Force
std.robotics.safety.cobot_spring_k_n_per_mm(region: BodyRegion) -> Ratio
std.robotics.safety.cobot_effective_mass(m_robot: Mass, m_payload: Mass) -> Mass
std.robotics.safety.cobot_reduced_mass(m_eff: Mass, m_body: Mass) -> Mass
std.robotics.safety.cobot_max_force_transient(region: BodyRegion) -> Force
std.robotics.safety.cobot_safe_speed_limit(region: BodyRegion, m_eff: Mass, m_body: Mass) -> Velocity
std.robotics.safety.cobot_impact_force(v_rel: Velocity, region: BodyRegion, m_eff: Mass, m_body: Mass) -> Force
std.robotics.safety.cobot_impact_scales_with_speed(v: Velocity in 0.05 m/s..0.4 m/s)
