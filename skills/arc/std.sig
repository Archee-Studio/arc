# arc-dev gen-sig std (2034 symbols) @generated
# query: rg -i 'WORD' skills/arc/std.sig
std.cam.casting.campbell_gate_velocity_ok(v_gate: Velocity) -> Bool per "Campbell Rule 2"
std.cam.casting.chvorinov_riser_modulus_ok(m_hotspot: Length, m_riser: Length) -> Bool
std.cam.casting.pattern_shrink_scale(linear_shrink_pct: Ratio) -> Ratio
std.cam.casting.pattern_dimension(nominal: Length, linear_shrink_pct: Ratio) -> Length
std.cam.casting.stress_relief_ok(soak_temp: Temperature, soak_time: Time) -> Bool
std.cam.casting.casting_stock_check(machining_stock: Length, min_rma_stock: Length, soak_temp: Temperature, soak_time: Time) -> Bool per "ISO 8062-3:2007"
std.cam.casting.line_bore_ready(stress_relieved: Bool, ut_passed: Bool, pinned_together: Bool) -> Bool
std.cam.metrology.involute_rad(alpha: Angle) -> Ratio
std.cam.metrology.inv_involute(y: Ratio) -> Angle
std.cam.metrology.transverse_pressure_angle(alpha_n: Angle, beta: Angle) -> Angle
std.cam.metrology.base_helix_angle(alpha_n: Angle, beta: Angle) -> Angle
std.cam.metrology.optimal_span_teeth(z: Count, alpha_n: Angle, beta: Angle) -> Ratio
std.cam.metrology.base_tangent_span_wk(m_n: Length, z: Count, alpha_n: Angle, beta: Angle, k: Count, x: Ratio) -> Length per "DIN 3960:1987"
std.cam.metrology.span_min_face_width(w_k: Length, alpha_n: Angle, beta: Angle) -> Length
std.cam.metrology.span_fits_face(w_k: Length, alpha_n: Angle, beta: Angle, face_width: Length) -> Bool
std.cam.metrology.over_pin_mdk(m_n: Length, z: Count, alpha_n: Angle, beta: Angle, d_pin: Length, x: Ratio) -> Length per "DIN 3960:1987"
std.cam.metrology.iso_1328_g7_fpt(m_n: Length, d: Length) -> Length per "ISO 1328-1:2013"
std.cam.metrology.iso_1328_g7_f_alpha(m_n: Length, d: Length) -> Length per "ISO 1328-1:2013"
std.cam.metrology.iso_1328_g7_f_beta(d: Length, face_width: Length) -> Length per "ISO 1328-1:2013"
std.cam.process.ToolKind {EndMill, FaceMill, Drill, BallNose, Tap}
std.cam.process.CuttingTool(kind: ToolKind = .EndMill, diameter: Length = 10 mm, flutes: Count = 4, stickout: Length = 30 mm, youngs_modulus: Pressure = 600 GPa) [spec]
std.cam.process.MillingPass(tool: CuttingTool = CuttingTool(), surface_speed: Velocity = 180 m/min, chip_load: Length = 0.05 mm, axial_depth: Length = 2 mm, radial_width: Length = 5 mm, specific_cutting_energy: Pressure = 800 MPa) [spec]
std.cam.process.spindle_omega(surface_speed: Velocity, diameter: Length) -> AngularVelocity
std.cam.process.feed_velocity(flutes: Count, chip_load: Length, omega: AngularVelocity) -> Velocity
std.cam.process.cutting_power(axial_depth: Length, radial_width: Length, feed: Velocity, specific_energy: Pressure) -> Power
std.cam.process.tool_slenderness(stickout: Length, diameter: Length) -> Ratio
std.cam.process.tool_tip_deflection(cutting_force: Force, stickout: Length, diameter: Length, youngs_modulus: Pressure) -> Length
std.cam.process.chatter_slenderness_ok(stickout: Length, diameter: Length, max_ratio: Ratio) -> Bool
std.cam.process.ProcessOp {Cast, StressRelieve, RoughTurn, QuenchTemper, FinishTurn, HobGear, InductionHarden, FinishGrind, LineBore}
std.cam.process.Workpiece(od: Length = 65 mm, length: Length = 300 mm, min_wall: Length = 0 mm, stress_relieved: Bool = false, heat_treated: Bool = false, stock_radial: Length = 2.5 mm, stock_axial: Length = 5.0 mm) [spec]
std.cam.process.stock_encloses_part(raw_od: Length, raw_len: Length, part_od: Length, part_len: Length, min_radial_stock: Length, min_axial_stock: Length) -> Bool
std.cam.process.pre_grind_stock_ok(stock_before_grind: Length, heat_treat_distortion: Length, heat_treated_before_grind: Bool) -> Bool
std.cam.process.process_order_ok(op: ProcessOp, stress_relieved: Bool, heat_treated: Bool, stock_before_grind: Length, heat_treat_distortion: Length) -> Bool
std.cam.process.kienzle_cutting_force(kc11: Pressure, mc: Ratio, depth_of_cut: Length, feed_per_rev: Length) -> Force
std.cam.process.turning_shaft_deflection(radial_force: Force, span: Length, diameter: Length, youngs_modulus: Pressure) -> Length
std.cam.process.turning_deflection_ok(delta_turn: Length, it_tol: Length) -> Bool
std.cam.process.shop_wall_ok(wall: Length) -> Bool
std.core.budget.margin_fraction(allocated: Ratio, limit: Ratio) -> Ratio
std.core.budget.within_budget(allocated: Ratio, limit: Ratio) -> Bool
std.core.budget.growth_allocated(base: Ratio, growth_pct: Ratio) -> Ratio
std.core.budget.MassBudget(dry_mass: Mass = 10 kg, growth_factor: Ratio = 0.15, max_mass: Mass = 12 kg) [spec]
std.core.budget.PowerBudget(nominal_power: Power = 120 W, peak_factor: Ratio = 1.5, supply_limit: Power = 250 W) [spec]
std.core.budget.budget_margin_ok(allocated: Ratio, limit: Ratio, min_margin: Ratio) -> Bool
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
std.core.dimension.WorkloadContract(primary: DimensionRealm = .Dim2, max_dim: DimensionRealm = .Dim2, allow_3d_lift: Bool = false, allow_4d_sim: Bool = false) [spec]
std.core.dimension.DimBridgeContract(from_dim: DimensionRealm = .Dim2, to_dim: DimensionRealm = .Dim3, direction: BridgeDirection = .Lift, fidelity: BridgeFidelity = .Enriched, residual: Ratio = 0, tolerance: Ratio = 1e-6) [spec]
std.core.dimension.bridge_witness_ok(residual: Ratio, tolerance: Ratio) -> Bool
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
std.core.ports.PortDirection {Inlet, Outlet, Bidirectional}
std.core.ports.FluidPhase {Liquid, Gas, TwoPhase, Supercritical}
std.core.ports.PositiveLength = Length require self > 0 m
std.core.ports.PositiveArea = Area require self > 0 m2
std.core.ports.PositivePressure = Pressure require self > 0 Pa
std.core.ports.PositiveMassFlow = MassFlow require self >= 0 kg/s
std.core.ports.PositiveVoltage = Voltage require self >= 0 V
std.core.ports.PositiveCurrent = Current require self >= 0 A
std.core.ports.PositiveResistance = Resistance require self > 0 Ohm
std.core.ports.PositiveTemp = Temp require self > 0 K
std.core.ports.UnitRatio = Ratio require self >= 0 && self <= 1
std.core.ports.Rotational
std.core.ports.Frame6Dof
std.core.ports.quat_norm_sq(qx: Ratio, qy: Ratio, qz: Ratio, qw: Ratio) -> Ratio
std.core.ports.AxialLoad
std.core.ports.Duct
std.core.ports.ThermalFace
std.core.ports.Rail
std.core.ports.SignalBus
std.core.ports.compatible_pressure_rating(p_src: Pressure, p_dst: Pressure) -> Bool
std.core.ports.compatible_voltage_rail(v_src: Voltage, v_dst: Voltage, tol: Ratio) -> Bool
std.core.reliability.system_availability(mtbf: Time, mttr: Time) -> Ratio
std.core.reliability.exponential_reliability(mission_time: Time, mtbf: Time) -> Ratio
std.core.reliability.weibull_reliability(t: Time, scale_eta: Time, shape_beta: Ratio) -> Ratio
std.core.reliability.series_reliability_2(r1: Ratio, r2: Ratio) -> Ratio
std.core.reliability.parallel_reliability_2(r1: Ratio, r2: Ratio) -> Ratio
std.core.reliability.miner_damage_2(n1: Count, life1: Count, n2: Count, life2: Count) -> Ratio
std.core.reliability.ReliabilityTarget(mtbf: Time = 10000 h, mttr: Time = 2 h, mission_time: Time = 1000 h, min_reliability: Ratio = 0.9) [spec]
std.core.reliability.miner_damage_ok(damage: Ratio, limit: Ratio) -> Bool
std.core.safety.Mode {Yield, Fatigue, Pitting, Bending, BearingLife, Thermal, Buckling, StaticLoad, FilmThickness, Deflection, Slip}
std.core.safety.Consequence {Low, Medium, High, Critical}
std.core.safety.utilization_ratio(sf: Ratio, required_sf: Ratio) -> Ratio
std.core.safety.margin_passes(sf: Ratio, required_sf: Ratio) -> Bool
std.core.safety.recommended_min_sf(mode: Mode, consequence: Consequence) -> Ratio
std.core.safety.Margin(mode: Mode = .Yield, consequence: Consequence = .Medium, sf: Ratio = 1.5, required_sf: Ratio = 1.2, label: Text = "", norm: Text = "") [spec]
std.core.safety.check_margin(mode: Mode, consequence: Consequence, sf: Ratio, required_sf: Ratio, label: Text, norm: Text) -> Margin
std.core.safety.check_stress_margin(mode: Mode, consequence: Consequence, allowable: Stress, actual: Stress, required_sf: Ratio, label: Text, norm: Text) -> Margin
std.core.safety.check_life_margin(consequence: Consequence, actual_life: Time, required_life: Time, required_sf: Ratio, label: Text, norm: Text) -> Margin
std.core.safety.check_temp_margin(consequence: Consequence, t_limit: Temperature, t_actual: Temperature, t_ambient: Temperature, required_sf: Ratio, label: Text, norm: Text) -> Margin
std.core.solver.SolverForm {Algebraic, Elliptic, Eigen, DynamicsContact, ConservationFlow, ProofOpt}
std.core.solver.VerificationPolicy(form: SolverForm = .Elliptic, residual_tol: Ratio = 1e-6, conservation_tol: Ratio = 1e-6, min_safety_factor: Ratio = 1.5, max_iterations: Count = 2000, allow_surrogate_warmstart: Bool = true) [spec]
std.core.solver.residual_passed(residual: Ratio, conservation_err: Ratio, tol: Ratio) -> Bool
std.core.solver.safety_margin_ok(actual_sf: Ratio, required_sf: Ratio) -> Bool
std.core.solver.hybrid_accept_direct(residual: Ratio, conservation_err: Ratio, tol: Ratio) -> Bool
std.core.solver.verification_bounds_ok(residual: Ratio, conservation_err: Ratio, tol: Ratio) -> Bool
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
std.env.fluid.SupplyLine(bore: Length = 38 mm, length: Length = 6 m, velocity: Velocity = 3 m/s, friction: Ratio = 0.025) needs [spec]
std.env.shop.Shop
std.env.shop.Cnc5Axis: Shop
std.kits.gearbox.assembly.WormHelicalReducer(duty: Duty, choices: Choices) [solid]
std.kits.gearbox.calc.drive.Drive(duty: Duty, gears: GearChoices, losses: LossChoices) [spec]
std.kits.gearbox.calc.drive.WormPair(gears: GearChoices) [spec]
std.kits.gearbox.calc.drive.ToothPair(ratio: Ratio, gears: GearChoices) [spec]
std.kits.gearbox.calc.duty.Duty(power: Power, speed: AngularVelocity, years: Ratio, days: Count, shifts: Count, shift_hours: Ratio, shock: Ratio) [spec]
std.kits.gearbox.calc.fits.ShaftFit {H6, H7, J6, K6, M6, N6}
std.kits.gearbox.calc.fits.apply_shaft_fit(d: Length, fit: ShaftFit) -> Length
std.kits.gearbox.calc.keys.KeySeat(place: Text, shaft_d: Length, hub: Length, setback: Length, torque: Torque, limit: Stress, given_width: Length = 0 mm, given_length: Length = 0 mm, given_at: Length = -1 mm) [spec]
std.kits.gearbox.calc.line.setback() -> Length
std.kits.gearbox.calc.line.steel_hub_crush_limit() -> Stress
std.kits.gearbox.calc.line.iron_hub_crush_limit() -> Stress
std.kits.gearbox.calc.line.shaft_twist_limit() -> Stress
std.kits.gearbox.calc.line.WormLine(pair: WormPair, drive: Drive, choices: Choices) [spec]
std.kits.gearbox.calc.line.MiddleLine(tooth_pair: ToothPair, worm_pair: WormPair, drive: Drive, choices: Choices) [spec]
std.kits.gearbox.calc.line.OutputLine(pair: ToothPair, middle: MiddleLine, drive: Drive, choices: Choices) [spec]
std.kits.gearbox.calc.loads.hypot_force(a: Force, b: Force) -> Force
std.kits.gearbox.calc.loads.tooth_angle() -> Angle
std.kits.gearbox.calc.loads.AngularFactor(lean: Angle, fill: Ratio) [spec]
std.kits.gearbox.calc.loads.BearingLife(place: Text, load: Force, dynamic: Force, speed: AngularVelocity, power: Ratio, duty: Duty) [spec]
std.kits.gearbox.calc.loads.AngularPair(first: Force, second: Force, push: Force, lean: Angle, dynamic: Force, static: Force) [spec]
std.kits.gearbox.calc.loads.WormLoads(pair: WormPair, drive: Drive, line: WormLine, duty: Duty, choices: Choices) [spec]
std.kits.gearbox.calc.loads.MiddleSide(turn: Ratio, tooth_pair: ToothPair, worm_pair: WormPair, drive: Drive, line: MiddleLine, choices: Choices) [spec]
std.kits.gearbox.calc.loads.MiddleLoads(tooth_pair: ToothPair, worm_pair: WormPair, drive: Drive, line: MiddleLine, duty: Duty, choices: Choices) [spec]
std.kits.gearbox.calc.loads.OutputLoads(pair: ToothPair, drive: Drive, line: OutputLine, duty: Duty, choices: Choices) [spec]
std.kits.gearbox.choices.GearChoices(motor_speed: AngularVelocity, belt_ratio: Ratio, worm_ratio: Ratio, worm_starts: Count, worm_module: Length, worm_q: Ratio, centre: Length, module: Length, pinion_teeth: Count = 0, gear_teeth: Count = 0, helix: Angle = 0 deg, width: Length, gear_hand: Text) [spec]
std.kits.gearbox.choices.LossChoices(belt: Ratio, worm: Ratio, helical: Ratio, bearings: Ratio, coupling: Ratio) [spec]
std.kits.gearbox.choices.WormShaftChoices(end_d: Length, end_length: Length, sleeve_length: Length, seat_d: Length, step_d: Length, shoulder_d: Length, inset: Length, ring_length: Length, left_step: Length, left_shoulder: Length, right_shoulder: Length, right_step: Length, far_play: Length, tail: Length, fixed_bearing: TaperedRollerCode, fixed_code: Text, fixed_rating: Force, fixed_lean: Angle, far_bearing: DeepGrooveCode, far_code: Text, far_rating: Force, belt_pull: Force, key_length: Length = 0 mm, key_at: Length = -1 mm) [spec]
std.kits.gearbox.choices.MiddleShaftChoices(seat_d: Length, gear_seat_d: Length, collar_d: Length, collar_length: Length, left_gap: Length, right_gap: Length, bearing: AngularContactCode, bearing_code: Text, bearing_rating: Force, bearing_static: Force, bearing_lean: Angle, key_width: Length = 0 mm, pinion_key: Length = 0 mm, pinion_key_at: Length = -1 mm, wheel_key: Length = 0 mm, wheel_key_at: Length = -1 mm) [spec]
std.kits.gearbox.choices.OutputShaftChoices(end_d: Length, end_length: Length, sleeve_length: Length, seat_d: Length, gear_seat_d: Length, hub_length: Length, left_gap: Length, right_gap: Length, tail: Length, bearing: AngularContactCode, bearing_code: Text, bearing_rating: Force, bearing_static: Force, bearing_lean: Angle, coupling_pull: Force, end_key: Length = 0 mm, end_key_at: Length = -1 mm, gear_key: Length = 0 mm, gear_key_at: Length = -1 mm) [spec]
std.kits.gearbox.choices.FitChoices(bearing: ShaftFit, hub: ShaftFit, end: ShaftFit) [spec]
std.kits.gearbox.choices.MaterialChoices(worm_shaft: Text = "", shafts: Text = "", gears: Text = "", keys: Text = "", wheel_rim: Text = "", wheel_hub: Text = "") [spec]
std.kits.gearbox.choices.LayoutChoices(worm_on_top: Bool = true, input_left: Bool = true, output_front: Bool = true, pinion_first: Bool = true) [spec]
std.kits.gearbox.choices.ReportedData(power_motor: Text = "", power_i: Text = "", power_ii: Text = "", power_iii: Text = "", power_out: Text = "", torque_motor: Text = "", torque_i: Text = "", torque_ii: Text = "", torque_iii: Text = "", torque_out: Text = "") [spec]
std.kits.gearbox.choices.SheetChoices(sheet: Text = "A0", scale: Ratio = 0.5, views: List<Text> = ["front", "left", "section"], open: List<Open> = [], reported: ReportedData = ReportedData()) [spec]
std.kits.gearbox.choices.Choices(gears: GearChoices, losses: LossChoices, worm_shaft: WormShaftChoices, middle_shaft: MiddleShaftChoices, output_shaft: OutputShaftChoices, fits: FitChoices, materials: MaterialChoices, layout: LayoutChoices = LayoutChoices(), housing: HousingChoices = HousingChoices(), hardware: HardwareChoices = HardwareChoices(), sheet: SheetChoices = SheetChoices()) [spec]
std.kits.gearbox.common.PositiveLen = Length require self > 0 mm
std.kits.gearbox.common.OilFlinger(item_name: Text, bore: PositiveLen, outer_d: PositiveLen, flange_d: PositiveLen, total_len: PositiveLen, flange_at: Length, flange_len: PositiveLen) [solid]
std.kits.gearbox.common.PlainSleeve(item_name: Text, bore: PositiveLen, d: PositiveLen, length: PositiveLen, mat: Text = "GX15") [solid]
std.kits.gearbox.common.BomShim(item_name: Text, bore: PositiveLen, d: PositiveLen, thick: PositiveLen, pcd: PositiveLen, bolts: Count, bolt_d: PositiveLen, turn: Angle = 0 deg) [solid]
std.kits.gearbox.common.BomSeal(item_name: Text, bore: PositiveLen, outside: PositiveLen, width: PositiveLen) [solid]
std.kits.gearbox.common.BomBolt(item_name: Text, size: BoltSize, length: PositiveLen, mat: Text = "Steel CT3") [solid]
std.kits.gearbox.common.BomKey(item_name: Text, item_code: Text, width: PositiveLen, height: PositiveLen, length: PositiveLen, mat: Text = "Steel C45") [solid]
std.kits.gearbox.common.BomKeyway(width: PositiveLen, depth: PositiveLen, length: PositiveLen) [spec]
std.kits.gearbox.common.BomHubKeyway(bore: PositiveLen, width: PositiveLen, hub_depth: PositiveLen, length: PositiveLen) [spec]
std.kits.gearbox.common.BomTaperBearing(item_name: Text, size: TaperedRollerCode, bom_code: Text) [spec]
std.kits.gearbox.common.BomAngularBearing(item_name: Text, size: AngularContactCode, bom_code: Text) [spec]
std.kits.gearbox.common.BomBallBearing(item_name: Text, size: DeepGrooveCode, bom_code: Text) [spec]
std.kits.gearbox.golden.ConveyorSpec() [spec]
std.kits.gearbox.golden.Golden() [spec]
std.kits.gearbox.golden_gear.GoldenGear() [spec]
std.kits.gearbox.housing.base.HousingBase(layout: HousingLayout, hw: HousingHardware) [solid]
std.kits.gearbox.housing.fittings.InspectionGasket(opening_w: Length = 100 mm, opening_h: Length = 120 mm, margin_x: Length = 18 mm, margin_y: Length = 15 mm, thick: Length = 1.5 mm, corner_r: Length = 6 mm, bolt_hole_d: Length = 9 mm, bolt_edge_x: Length = 8 mm, bolt_edge_y: Length = 11.5 mm) [solid]
std.kits.gearbox.housing.fittings.InspectionCover(opening_w: Length = 100 mm, opening_h: Length = 120 mm, margin_x: Length = 18 mm, margin_y: Length = 15 mm, thick: Length = 5.7 mm, corner_r: Length = 6 mm, bolt_hole_d: Length = 9 mm, bolt_edge_x: Length = 8 mm, bolt_edge_y: Length = 11.5 mm) [solid]
std.kits.gearbox.housing.fittings.BreatherGasket(thread_d: Length = 27 mm per "ARC REDUCER-1:2026#breather-plug", od: Length = 38.3 mm per "ARC REDUCER-1:2026#breather-plug", thick: Length = 1.0 mm per "ARC REDUCER-1:2026#breather-plug") [solid]
std.kits.gearbox.housing.fittings.BreatherBody(thread_d: Length = 27 mm per "ARC REDUCER-1:2026#breather-plug", pitch: Length = 2 mm per "ARC REDUCER-1:2026#breather-plug", stem_len: Length = 14.5 mm per "ARC REDUCER-1:2026#breather-plug", collar_d: Length = 36.3 mm per "ARC REDUCER-1:2026#breather-plug", collar_len: Length = 5.6 mm per "ARC REDUCER-1:2026#breather-plug", neck_d: Length = 25.0 mm per "ARC REDUCER-1:2026#breather-plug", neck_len: Length = 13.0 mm per "ARC REDUCER-1:2026#breather-plug", bore_d: Length = 15.3 mm per "ARC REDUCER-1:2026#breather-plug") [solid]
std.kits.gearbox.housing.fittings.BreatherCap(collar_d: Length = 36.3 mm per "ARC REDUCER-1:2026#breather-plug", head_len: Length = 6.0 mm per "ARC REDUCER-1:2026#breather-plug", skirt_d: Length = 32.3 mm per "ARC REDUCER-1:2026#breather-plug", skirt_bore: Length = 25.1 mm per "ARC REDUCER-1:2026#breather-plug", skirt_len: Length = 15.5 mm per "ARC REDUCER-1:2026#breather-plug", vent_d: Length = 3.0 mm per "ARC REDUCER-1:2026#breather-plug") [solid]
std.kits.gearbox.housing.fittings.BreatherPlug(thread_d: Length = 27 mm per "ARC REDUCER-1:2026#breather-plug", pitch: Length = 2 mm per "ARC REDUCER-1:2026#breather-plug", lift: Length = 18.0 mm per "ARC REDUCER-1:2026#breather-plug", stem_len: Length = 14.5 mm per "ARC REDUCER-1:2026#breather-plug", collar_d: Length = 36.3 mm per "ARC REDUCER-1:2026#breather-plug", collar_len: Length = 5.6 mm per "ARC REDUCER-1:2026#breather-plug", neck_d: Length = 25.0 mm per "ARC REDUCER-1:2026#breather-plug", neck_len: Length = 13.0 mm per "ARC REDUCER-1:2026#breather-plug", bore_d: Length = 15.3 mm per "ARC REDUCER-1:2026#breather-plug", head_len: Length = 6.0 mm per "ARC REDUCER-1:2026#breather-plug", skirt_d: Length = 32.3 mm per "ARC REDUCER-1:2026#breather-plug", skirt_bore: Length = 25.1 mm per "ARC REDUCER-1:2026#breather-plug", skirt_len: Length = 15.5 mm per "ARC REDUCER-1:2026#breather-plug", vent_d: Length = 3.0 mm per "ARC REDUCER-1:2026#breather-plug") [solid]
std.kits.gearbox.housing.fittings.OilScraper(length: Length = 12.6 mm, width: Length = 6.5 mm, height: Length = 10 mm) [solid]
std.kits.gearbox.housing.fittings.DrainPlug(thread_d: Length = 20 mm per "ARC REDUCER-1:2026#drain-plug", pitch: Length = 1.5 mm per "ARC REDUCER-1:2026#drain-plug", thread_len: Length = 14.1 mm per "ARC REDUCER-1:2026#drain-plug", flange_d: Length = 30 mm per "ARC REDUCER-1:2026#drain-plug", flange_len: Length = 4.4 mm per "ARC REDUCER-1:2026#drain-plug", hex_af: Length = 21 mm per "ARC REDUCER-1:2026#drain-plug", head_len: Length = 9 mm per "ARC REDUCER-1:2026#drain-plug") [solid]
std.kits.gearbox.housing.fittings.DrainGasket(thread_d: Length = 20 mm per "ARC REDUCER-1:2026#drain-plug", od: Length = 30 mm per "ARC REDUCER-1:2026#drain-plug", thick: Length = 2.6 mm per "ARC REDUCER-1:2026#drain-plug") [solid]
std.kits.gearbox.housing.fittings.dipstick_stem_len(tip_len: Length, gauge_len: Length, top_len: Length) -> Length
std.kits.gearbox.housing.fittings.Dipstick(thread_d: Length = 12 mm per "ARC REDUCER-1:2026#oil-dipstick", pitch: Length = 1.5 mm per "ARC REDUCER-1:2026#oil-dipstick", stem_d: Length = 6 mm per "ARC REDUCER-1:2026#oil-dipstick", tip_len: Length = 15.6 mm per "ARC REDUCER-1:2026#oil-dipstick", gauge_len: Length = 22.5 mm per "ARC REDUCER-1:2026#oil-dipstick", top_len: Length = 74.8 mm per "ARC REDUCER-1:2026#oil-dipstick", neck_len: Length = 11.0 mm per "ARC REDUCER-1:2026#oil-dipstick", washer_d: Length = 18 mm per "ARC REDUCER-1:2026#oil-dipstick", washer_t: Length = 1.2 mm per "ARC REDUCER-1:2026#oil-dipstick", knob_d: Length = 18 mm per "ARC REDUCER-1:2026#oil-dipstick", knob_len: Length = 6 mm per "ARC REDUCER-1:2026#oil-dipstick") [solid]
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
std.kits.gearbox.housing.hardware.jam_nut(size: BoltSize, given_height: Length = 0 mm, mat: Text = "Steel CT3") [solid]
std.kits.gearbox.housing.hardware.FastenerSpec(size: BoltSize, length: Length, given_hole_d: Length = 0 mm, given_spotface_d: Length = 0 mm, given_tap: Length = 0 mm, given_drill: Length = 0 mm) [spec]
std.kits.gearbox.housing.hardware.CoverHardware(bearing_od: Length, flange_thick: Length = 13 mm, given_d: Length = 0 mm, given_count: Count = 0, given_pcd: Length = 0 mm, given_flange_od: Length = 0 mm, given_shim_od: Length = 0 mm, given_len: Length = 0 mm, given_tap: Length = 0 mm, given_shim: Length = 0 mm) [spec]
std.kits.gearbox.housing.hardware.SealSpec(shaft_d: Length, given_od: Length = 0 mm, given_width: Length = 0 mm) [spec]
std.kits.gearbox.housing.hardware.PinSpec(flange_bolt_d: Length, grip: Length = 35 mm, given_d: Length = 0 mm, given_len: Length = 0 mm, given_hole_d: Length = 0 mm) [spec]
std.kits.gearbox.housing.hardware.HardwareChoices(foundation_d: Length = 0 mm, foot_hole_d: Length = 0 mm, foot_hole_depth: Length = 0 mm, spotface_d: Length = 0 mm, spotface_depth: Length = 0 mm, lug_d: Length = 0 mm, lug_len: Length = 0 mm, lug_hole_depth: Length = 0 mm, flange_d: Length = 0 mm, flange_len: Length = 0 mm, flange_depth_base: Length = 0 mm, flange_depth_lid: Length = 0 mm, pin_d: Length = 0 mm, pin_len: Length = 0 mm, pin_hole_d: Length = 0 mm, pin_depth_base: Length = 0 mm, pin_depth_lid: Length = 0 mm, jack_d: Length = 0 mm, jack_len: Length = 0 mm, jack_nut_h: Length = 0 mm, win_d: Length = 0 mm, win_len: Length = 0 mm, win_tap: Length = 0 mm, win_drill: Length = 0 mm, worm_d: Length = 0 mm, worm_n: Count = 0, worm_pcd: Length = 0 mm, worm_od: Length = 0 mm, worm_len: Length = 0 mm, worm_tap: Length = 0 mm, worm_shim: Length = 0 mm, worm_cart_shim: Length = 0 mm, mid_d: Length = 0 mm, mid_n: Count = 0, mid_pcd: Length = 0 mm, mid_od: Length = 0 mm, mid_len: Length = 0 mm, mid_tap: Length = 0 mm, mid_shim: Length = 0 mm, out_d: Length = 0 mm, out_n: Count = 0, out_pcd: Length = 0 mm, out_od: Length = 0 mm, out_shim_od: Length = 0 mm, out_len: Length = 0 mm, out_tap: Length = 0 mm, out_shim: Length = 0 mm, worm_seal_od: Length = 0 mm, worm_seal_w: Length = 0 mm, out_seal_od: Length = 0 mm, out_seal_w: Length = 0 mm) [spec]
std.kits.gearbox.housing.hardware.HousingHardware(centre: Length, worm_bearing_od: Length, mid_bearing_od: Length, out_bearing_od: Length, worm_seal_d: Length, out_seal_d: Length, choices: HardwareChoices, foot_grip: Length = 28 mm, lug_grip: Length = 140 mm, flange_grip: Length = 35 mm) [spec]
std.kits.gearbox.housing.layout.HousingChoices(wall: Length = 0 mm, inner_half: Length = 0 mm, base_x_left: Length = 0 mm, base_x_right: Length = 0 mm, lid_x_left: Length = 0 mm, z_bot: Length = 0 mm, z_foot_top: Length = 0 mm, z_recess: Length = 0 mm, z_top: Length = 0 mm, foot_x_left: Length = 0 mm, foot_width: Length = 0 mm, flange_width: Length = 0 mm, flange_x_left: Length = 0 mm, flange_x_right: Length = 0 mm, base_rim_h: Length = 0 mm, lid_rim_h: Length = 0 mm, boss2_od: Length = 0 mm, boss3_od: Length = 0 mm, boss_proj: Length = 0 mm, lug_z_bot: Length = 0 mm, lug_z_top: Length = 0 mm, lug_proj: Length = 0 mm, lug2_l_x: Length = 0 mm, lug2_r_x: Length = 0 mm, lug3_l_x: Length = 0 mm, lug3_r_x: Length = 0 mm, lug_bolt_x0: Length = 0 mm, lug_bolt_x1: Length = 0 mm, lug_bolt_x2: Length = 0 mm, lug_bolt_x3: Length = 0 mm, lug_bolt_back_off: Length = 0 mm, end_x_l: Length = 0 mm, end_x_r: Length = 0 mm, end_y_off: Length = 0 mm, pin_l_x: Length = 0 mm, pin_l_y_off: Length = 0 mm, pin_r_x: Length = 0 mm, pin_r_y_off: Length = 0 mm, jack_x: Length = 0 mm, foot_bolt_x0: Length = 0 mm, foot_bolt_x1: Length = 0 mm, foot_bolt_x2: Length = 0 mm, foot_bolt_y_off: Length = 0 mm, worm_y_g: Length = 0 mm, worm_bore_d: Length = 0 mm, post_bore_x_g: Length = 0 mm, post_end_bore_d: Length = 0 mm, post_end_bore_x_g: Length = 0 mm, worm_bolt_half: Length = 0 mm, boss2_bolt_xy: Length = 0 mm, boss3_bolt_x_off: Length = 0 mm, boss3_bolt_y_low: Length = 0 mm, boss3_bolt_y_high: Length = 0 mm, oil_low: Length = 0 mm, oil_high: Length = 0 mm, mid_join_off: Length = 0 mm, out_join_off: Length = 0 mm, worm_join_x: Length = 0 mm) [spec]
std.kits.gearbox.housing.layout.HousingLayout(worm_pair: WormPair, tooth_pair: ToothPair, worm_line: WormLine, middle_line: MiddleLine, output_line: OutputLine, choices: Choices, housing: HousingChoices = HousingChoices()) [spec]
std.kits.gearbox.housing.lid.HousingLid(layout: HousingLayout, hw: HousingHardware) [solid]
std.kits.gearbox.second_duty.CompactReducer() [spec]
std.kits.gearbox.shafts.mid.MidShaftSolid(line: MiddleLine, choices: Choices) [solid]
std.kits.gearbox.shafts.mid.HelicalPinion(pair: ToothPair, key: KeySeat, choices: Choices) [solid]
std.kits.gearbox.shafts.mid.WormWheelRim(pair: WormPair, choices: Choices) [solid]
std.kits.gearbox.shafts.mid.WormWheelHub(pair: WormPair, key: KeySeat, choices: Choices) [solid]
std.kits.gearbox.shafts.mid.WormWheel(pair: WormPair, key: KeySeat, choices: Choices) [solid]
std.kits.gearbox.shafts.mid.MidClosedCover(item_name: Text, bearing_od: Length, flange_d: Length, across: Length, bolt_hole_d: Length, bolts: Count, turn: Angle, flange_len: Length = 13.0 mm, spigot_x: Length = 15.0 mm, spigot_len: Length = 3.5 mm) [solid]
std.kits.gearbox.shafts.mid.MidAssembly(tooth_pair: ToothPair, worm_pair: WormPair, line: MiddleLine, choices: Choices, hw: HousingHardware) [solid]
std.kits.gearbox.shafts.out.OutShaftSolid(line: OutputLine, choices: Choices) [solid]
std.kits.gearbox.shafts.out.DrivenHelicalGear(pair: ToothPair, key: KeySeat, choices: Choices) [solid]
std.kits.gearbox.shafts.out.OutOpenCover(bearing_od: Length, seal_bore: Length, seal_od: Length, seal_w: Length, flange_d: Length, across: Length, bolt_hole_d: Length, bolts: Count, turn: Angle, seal_x: Length = 4.8 mm, spigot_len: Length = 2.8 mm) [solid]
std.kits.gearbox.shafts.out.OutClosedCover(bearing_od: Length, flange_d: Length, across: Length, bolt_hole_d: Length, bolts: Count, turn: Angle, face_off: Length = 2.0 mm, flange_end: Length = 21.0 mm, spigot_x: Length = 27.0 mm, spigot_len: Length = 8.3 mm) [solid]
std.kits.gearbox.shafts.out.OutAssembly(pair: ToothPair, line: OutputLine, choices: Choices, hw: HousingHardware) [solid]
std.kits.gearbox.shafts.worm.WormShaftSolid(pair: WormPair, line: WormLine, choices: Choices) [solid]
std.kits.gearbox.shafts.worm.WormCartridge(bearing_od: Length, barrel_d: Length, flange_d: Length, across: Length, bolt_hole_d: Length, bolts: Count, turn: Angle, body_len: Length = 6.7 mm, barrel_len: Length = 61.4 mm, lip_len: Length = 13.94 mm, lip_bore_gap: Length = 7 mm) [solid]
std.kits.gearbox.shafts.worm.WormOpenCover(bearing_od: Length, seal_bore: Length, seal_od: Length, seal_w: Length, flange_d: Length, across: Length, bolt_hole_d: Length, bolts: Count, turn: Angle, flange_len: Length = 7.1 mm, body_len: Length = 14.2 mm, spigot_len: Length = 11.12 mm) [solid]
std.kits.gearbox.shafts.worm.WormAssembly(pair: WormPair, line: WormLine, choices: Choices, hw: HousingHardware) [solid]
std.kits.gearbox.sheet.gear.DrivenGear(pair: ToothPair, shift: Count = 0, rim_width: Length = 100 mm, hub_len: Length = 196 mm, bore_d: Length = 120 mm, hole_pcd: Length = 296 mm, rim_id: Length = 415 mm, web_recess: Length = 20 mm, hole_d: Length = 40 mm, hub_r: Length = 0 mm, kw_w: Length = 0 mm, kw_depth_total: Length = 131 mm, chamfer: Length = 2 mm, fillet_r: Length = 8 mm, end_fillet_r: Length = 4 mm, draft: Angle = 7 deg, accuracy: Text = "8", material_name: Text = "STEEL C45", title_project: Text = "CHAIN CONVEYOR DRIVE SYSTEM DESIGN", title_name: Text = "DRIVEN HELICAL GEAR", title_number: Text = "ARCHEE-L01-01", title_drawn: Text = "Archee", title_guided: Text = "", title_organisation: Text = "Archee Studio") [solid]
std.kits.gearbox.sheet.tables.or_text(pick: Text, fallback: Text) -> Text
std.kits.gearbox.sheet.tables.comma_num(x: Ratio, decimals: Count) -> Text
std.kits.gearbox.sheet.tables.shaft_fit_code(fit: ShaftFit) -> Text
std.kits.gearbox.sheet.tables.fit_note(fits: FitChoices) -> Text
std.kits.gearbox.sheet.tables.assembly_notes(fits: FitChoices) -> List<Text>
std.kits.gearbox.sheet.tables.TechData(duty: Duty, drive: Drive, gears: GearChoices, tooth_pair: ToothPair, reported: ReportedData = ReportedData()) [spec]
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
std.mcad.bearings.bearing.DeepGrooveBearing(code: DeepGrooveCode = .B6207 per "ISO 15:2017#4", torque: Torque = 120 Nm, omega: AngularVelocity = 1500 rpm, p_dyn: Force = 2.7 kN, p_stat: Force = 4.0 kN, span: Length = 220 mm, delta_t: Temp = 50 dK, float_gap: Length = 0.8 mm, life_min: Time = 10000 h per "ISO 281:2007#5.2") require p_dyn > 0 N && p_stat > 0 N, "positive loads" [spec] ports: shaft_seat:Rotational, housing_seat:BearingHousingSeat, left_face:BearingHousingSeat, right_face:BearingHousingSeat, inner_bore:Rotational, outer_od:BearingHousingSeat
std.mcad.bearings.bearing.AngularContactBearing(code: AngularContactCode = .B7210 per "ISO 15:2017#4", torque: Torque = 350 Nm, omega: AngularVelocity = 1200 rpm, p_dyn: Force = 4.4 kN, p_stat: Force = 7.0 kN, span: Length = 280 mm, delta_t: Temp = 55 dK, float_gap: Length = 1.0 mm, life_min: Time = 10000 h per "ISO 281:2007#5.2") require p_dyn > 0 N && p_stat > 0 N, "positive loads" [spec] ports: shaft_seat:Rotational, housing_seat:BearingHousingSeat, left_face:BearingHousingSeat, right_face:BearingHousingSeat, inner_bore:Rotational, outer_od:BearingHousingSeat
std.mcad.bearings.bearing.TaperedRollerBearing(code: TaperedRollerCode = .T30208 per "ISO 355:2019#4", torque: Torque = 480 Nm, omega: AngularVelocity = 900 rpm, p_dyn: Force = 8.0 kN, p_stat: Force = 14.0 kN, span: Length = 320 mm, delta_t: Temp = 60 dK, float_gap: Length = 1.2 mm, life_min: Time = 15000 h per "ISO 281:2007#5.2") require p_dyn > 0 N && p_stat > 0 N, "positive loads" [spec] ports: shaft_seat:Rotational, housing_seat:BearingHousingSeat, left_face:BearingHousingSeat, right_face:BearingHousingSeat, inner_bore:Rotational, outer_od:BearingHousingSeat
std.mcad.bearings.bearing.dgb_outer_exceeds_bore(c: DeepGrooveCode) -> Bool per "ISO 15:2017#4"
std.mcad.bearings.bearing.crb_outer_exceeds_bore(c: CylindricalRollerCode) -> Bool per "ISO 15:2017#4"
std.mcad.bearings.bearing.trb_cone_width(c: TaperedRollerCode) -> Length
std.mcad.bearings.bearing.trb_cup_width(c: TaperedRollerCode) -> Length
std.mcad.bearings.rolling.dgb_number(c: DeepGrooveCode) -> Text
std.mcad.bearings.rolling.acb_number(c: AngularContactCode) -> Text
std.mcad.bearings.rolling.trb_number(c: TaperedRollerCode) -> Text
std.mcad.bearings.rolling.ball_inner(d: Length, outside: Length, width: Length, corner: Length) -> Outline
std.mcad.bearings.rolling.ball_outer(d: Length, outside: Length, width: Length, corner: Length) -> Outline
std.mcad.bearings.rolling.ball_circle(d: Length, outside: Length) -> Outline
std.mcad.bearings.rolling.cage_half(d: Length, outside: Length) -> Length
std.mcad.bearings.rolling.ball_cage(d: Length, outside: Length) -> Outline
std.mcad.bearings.rolling.ball_bearing(d: Length, outside: Length, width: Length, corner: Length = 1.5 mm, title: Text = "Ball bearing", number: Text = "") require outside > d && d > 0 mm && width > 0.33 * (outside - d), "a ball bearing is wider than its balls" [solid] ports: left_face:BearingHousingSeat, right_face:BearingHousingSeat, inner_bore:Rotational, outer_od:BearingHousingSeat
std.mcad.bearings.rolling.roller_bearing(d: Length, outside: Length, width: Length, corner: Length = 1.5 mm, title: Text = "Cylindrical roller bearing", number: Text = "") require outside > d && d > 0 mm && width > 0 mm, "a roller bearing needs a bore, a wall and a width" [solid] ports: left_face:BearingHousingSeat, right_face:BearingHousingSeat, inner_bore:Rotational, outer_od:BearingHousingSeat
std.mcad.bearings.rolling.taper_roller(d: Length, outside: Length, width: Length, cone: Length, cup: Length, contact: Angle) -> Outline
std.mcad.bearings.rolling.taper_inner(d: Length, outside: Length, width: Length, cone: Length, cup: Length, contact: Angle, corner: Length) -> Outline
std.mcad.bearings.rolling.taper_outer(d: Length, outside: Length, width: Length, cone: Length, cup: Length, contact: Angle, corner: Length) -> Outline
std.mcad.bearings.rolling.tapered_bearing(d: Length, outside: Length, width: Length, cone: Length, cup: Length, contact: Angle = 20 deg, corner: Length = 1.5 mm, title: Text = "Tapered roller bearing", number: Text = "") require outside > d && d > 0 mm && cone <= width && cup < width, "the rings of a tapered bearing lie inside its width" [solid] ports: left_face:BearingHousingSeat, right_face:BearingHousingSeat, inner_bore:Rotational, outer_od:BearingHousingSeat
std.mcad.bearings.rolling.bearing_size(size: DeepGrooveCode) [spec]
std.mcad.bearings.rolling.bearing(size: DeepGrooveCode, corner: Length = 1.5 mm) [solid] ports: left_face:BearingHousingSeat, right_face:BearingHousingSeat, inner_bore:Rotational, outer_od:BearingHousingSeat
std.mcad.bearings.rolling.angular_size(size: AngularContactCode) [spec]
std.mcad.bearings.rolling.angular_bearing(size: AngularContactCode, corner: Length = 1.5 mm) [solid] ports: left_face:BearingHousingSeat, right_face:BearingHousingSeat, inner_bore:Rotational, outer_od:BearingHousingSeat
std.mcad.bearings.rolling.taper_bearing_size(size: TaperedRollerCode) [spec]
std.mcad.bearings.rolling.taper_bearing(size: TaperedRollerCode, corner: Length = 1.5 mm, contact: Angle = 20 deg) [solid] ports: left_face:BearingHousingSeat, right_face:BearingHousingSeat, inner_bore:Rotational, outer_od:BearingHousingSeat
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
std.mcad.drives.belt.BeltDrive(profile: BeltProfile = .VBeltSPA per "ISO 4184:1992", d1: Length = 125 mm, d2: Length = 250 mm, center_dist: Length = 500 mm, belt_count: Count = 3, rated_power_per_belt: Power = 4.5 kW, service_factor: Ratio = 1.2, power_in: Power = 7.5 kW, omega1: AngularVelocity = 1450 rpm) require d1 > 0 mm && d2 > 0 mm && center_dist > 0.5 * (d1 + d2), "pulleys must clear each other" require belt_count >= 1 && service_factor >= 1.0 && power_in >= 0 W, "valid belt count, service factor, and power" [spec] ports: driver_shaft:Rotational, driven_shaft:Rotational, span:BeltSpan
std.mcad.drives.belt.belt_equal_pulleys_full_wrap(d: Length, c: Length) -> Bool
std.mcad.drives.bevel.BevelToothForm {Straight, Spiral, Zerol}
std.mcad.drives.bevel.BevelModule = Length require self >= 1 mm && self <= 25 mm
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
std.mcad.drives.bevel.BevelGearPair(form: BevelToothForm = .Straight, m: BevelModule = 4 mm, z1: Count = 18, z2: Count = 36, face_width: Length = 24 mm, pressure_angle: Angle = 20 deg, pinion_torque: Torque = 120 Nm, pinion_omega: AngularVelocity = 900 rpm, pinion_bore: Length = 24 mm, gear_bore: Length = 40 mm) require z1 >= 12 && z2 >= 12 && face_width > 0 mm && pressure_angle > 0 deg && pressure_angle <= 30 deg, "valid gear geometry" require pinion_torque >= 0 Nm && pinion_omega >= 0 rpm && pinion_bore > 0 mm && gear_bore > 0 mm, "valid load and bores" [spec] ports: pinion_shaft:Rotational, gear_shaft:Rotational, mesh:BevelMesh
std.mcad.drives.bevel.bevel_gear(module: Length, teeth: Count, mate: Count, width: Length, bore: Length, bore_fit: Text = "H7", pressure_angle: Angle = 20 deg, hub_d: Length = 0 mm, hub_length: Length = 0 mm, bore_chamfer: Length = 0 mm) require module > 0 mm && teeth >= 8 && mate >= 8 && width > 0 mm && bore > 0 mm && pressure_angle > 0 deg && pressure_angle < 45 deg && hub_d >= 0 mm && hub_length >= 0 mm && bore_chamfer >= 0 mm, "a bevel gear needs positive module, teeth >= 8, mate >= 8, width and bore" [solid]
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
std.mcad.drives.chain.RollerChainDrive(code: ChainCode = .C08B per "ISO 606:2015#4", z1: Count = 19 per "ISO 606:2015#4", z2: Count = 38 per "ISO 606:2015#4", center_dist: Length = 400 mm per "ISO 606:2015#4", power_in: Power = 4.0 kW, omega1: AngularVelocity = 960 rpm, min_sf: Ratio = 7.0 per "ISO 606:2015#4") require z1 >= 17 && z2 >= z1, "driver needs at least 17 teeth and ratio >= 1" require center_dist > 0 mm && power_in > 0 W && min_sf >= 5.0, "valid center distance, power, and safety factor" [spec] ports: driver_shaft:Rotational, driven_shaft:Rotational, strand:ChainStrand
std.mcad.drives.chain.chain_roller_below_pitch(code: ChainCode) -> Bool per "ISO 606:2015#4"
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
std.mcad.drives.coupling.ShaftCoupling(kind: CouplingType = .ElasticPin per "DIN 740-1:1986#4", size: CouplingSize = .S100 per "DIN 740-1:1986#4", bore_d: Length = 35 mm @ H7/k6 per "ISO 286-2:2010#Table-1", torque: Torque = 220 Nm, service_factor: Ratio = 1.4 per "DIN 740-1:1986#4", omega: AngularVelocity = 1500 rpm, misalign_ang: Angle = 0.2 deg, misalign_rad: Length = 0.1 mm, allow_bolt_shear: Stress = 120 MPa per "DIN 740-1:1986#4") require torque >= 0 Nm && service_factor >= 1.0 && omega >= 0 rpm, "valid load and speed inputs" require misalign_ang >= 0 deg && misalign_rad >= 0 mm, "non-negative misalignments" [spec] ports: input_shaft:Rotational, output_shaft:Rotational, hub:CouplingHub
std.mcad.drives.coupling.coupling_bore_ordered(size: CouplingSize) -> Bool per "DIN 740-1:1986#4"
std.mcad.drives.coupling.coupling_pcd_inside_od(size: CouplingSize) -> Bool per "DIN 740-1:1986#4"
std.mcad.drives.coupling.reflected_inertia(j_load: Inertia, ratio: Ratio) -> Inertia
std.mcad.drives.coupling.torsional_natural_freq_hz(k_tors: Torque, j1: Inertia, j2: Inertia) -> Frequency
std.mcad.drives.coupling.ic411_vfd_torque_factor(freq_hz: Frequency, rated_hz: Frequency) -> Ratio per "IEC 60034-30-1:2014"
std.mcad.drives.coupling.motor_startup_time_s(j_total: Inertia, omega_nom: AngularVelocity, t_start_excess: Torque) -> Time
std.mcad.drives.coupling.modal_clearance_ok(f_mode: Frequency, f_excite: Frequency, margin_ratio: Ratio) -> Bool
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
std.mcad.drives.elastic_coupling.ElasticPinCoupling(torque: Torque = 180 Nm, service_factor: Ratio = 1.25, bore1: Length = 32 mm @ H7/k6 per "ISO 286-2:2010#Table-1", bore2: Length = 32 mm @ H7/k6 per "ISO 286-2:2010#Table-1", omega: AngularVelocity = 1500 rpm, allow_pin_shear: Stress = 60 MPa, allow_bush_pressure: Stress = 3.0 MPa) require torque >= 0 Nm && service_factor >= 1.0 && omega >= 0 rpm, "valid coupling duty inputs" require bore1 > 0 mm && bore2 > 0 mm, "positive shaft bores" [spec] ports: input_shaft:Rotational, output_shaft:Rotational, coupling:ElasticCouplingPort
std.mcad.drives.elastic_coupling.ep_pitch_inside_outside(size: ElasticPinSize) -> Bool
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
std.mcad.drives.flange.PipeFlange(dn: FlangeDN = .DN80 per "ISO 7005-1:2011#5", pn: FlangePN = .PN16 per "ISO 7005-1:2011#5", work_pressure: Pressure = 12 bar, bolt_preload_each: Force = 28 kN, min_seating_stress: Stress = 12 MPa per "ISO 7005-1:2011#5", hydro_factor: Ratio = 1.5 per "ISO 7005-1:2011#5") require work_pressure > 0 bar && bolt_preload_each > 0 N && hydro_factor >= 1.5, "positive operating pressure, preload, and hydro factor" [spec] ports: pipe_duct:Duct, face:FlangeFace
std.mcad.drives.flange.flange_envelope_ordered(dn: FlangeDN, pn: FlangePN) -> Bool per "ISO 7005-1:2011#5"
std.mcad.drives.gear.GearHand {Spur, LeftHand, RightHand}
std.mcad.drives.gear.GearModule = Length require self >= 0.5 mm && self <= 25 mm
std.mcad.drives.gear.GearHelix = Angle require self >= 0 deg && self <= 45 deg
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
std.mcad.drives.gear.HelicalGear(m: GearModule = 4 mm per "ISO 53-1:1998#4", z: Count = 24, beta: GearHelix = 15 deg, hand: GearHand = .RightHand, b: Length = 48 mm, bore_d: Length = 35 mm @ H7/k6 per "ISO 286-2:2010#Table-1", torque: Torque = 320 Nm, omega: AngularVelocity = 900 rpm, y_form: Ratio = 2.6 per "AGMA 2001-D04:2004", allow_bending: Stress = 240 MPa) require z >= 17, "ISO 53 undercut guard requires at least 17 teeth" require b > 0 mm && bore_d > 0 mm, "positive face width and bore diameter" [spec] ports: shaft_bore:Rotational, mesh:GearToothMesh
std.mcad.drives.gear.gear_circles_ordered(m: GearModule, z: Count, beta: GearHelix) -> Bool
std.mcad.drives.gear.gear(module: Length, teeth: Count, width: Length, bore: Length, bore_fit: Text = "H7", helix: Angle = 0 deg, chamfer: Length = 0 mm, bore_chamfer: Length = chamfer, solid: Bool = false) [solid]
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
std.mcad.drives.planetary.PlanetaryGearset(m: Length = 2 mm, z_s: Count = 18, z_p: Count = 18, z_r: Count = 54, n_p: Count = 3, mode: PlanetaryMode = .RingFixed, sun_torque: Torque = 30 Nm, sun_omega: AngularVelocity = 1200 rpm, bore_d: Length = 16 mm, share_factor: Ratio = 1.15) require m > 0 mm && z_s >= 6 && z_p >= 6 && z_r > z_s && n_p >= 2, "valid tooth and planet counts" require sun_torque >= 0 Nm && sun_omega >= 0 rpm && bore_d > 0 mm && share_factor >= 1, "valid operating inputs" [spec] ports: sun_input:Rotational, carrier_output:Rotational, mesh:PlanetaryMesh
std.mcad.drives.worm.WormProfile {ZA, ZN, ZI, ZK}
std.mcad.drives.worm.WormModule = Length require self >= 1 mm && self <= 25 mm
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
std.mcad.drives.worm.WormShaft(m: WormModule = 6 mm per "ISO 10828:2012#5", z1: Count = 2 per "ISO 10828:2012#5", q: Ratio = 11 per "DIN 3975-1:2017#4", profile: WormProfile = .ZI per "ISO 10828:2012#5", thread_len: Length = 84 mm, shaft_d: Length = 30 mm @ H7/k6 per "ISO 286-2:2010#Table-1", torque_in: Torque = 95 Nm, omega_in: AngularVelocity = 1450 rpm, z2_mate: Count = 39 per "DIN 3975-1:2017#4") require z1 >= 1 && z1 <= 6, "standard worm start count" require q >= 6 && q <= 25, "standard diametral quotient" [spec] ports: drive:Rotational, mesh:WormMesh
std.mcad.drives.worm.WormWheel(m: WormModule = 6 mm per "ISO 10828:2012#5", z1: Count = 2 per "ISO 10828:2012#5", q: Ratio = 11 per "DIN 3975-1:2017#4", z2: Count = 39 per "DIN 3975-1:2017#4", face_width: Length = 52 mm per "DIN 3975-1:2017#4", bore_d: Length = 65 mm @ H7/k6 per "ISO 286-2:2010#Table-1", torque_out: Torque = 1480 Nm, omega_out: AngularVelocity = 74.36 rpm, friction_angle: Angle = 3.5 deg per "DIN 3996:2019") require z2 >= 20, "minimum worm wheel teeth" require face_width > 0 mm, "positive face width" [spec] ports: output_bore:Rotational, mesh:WormMesh
std.mcad.drives.worm.worm_center_matches_radii(m: WormModule, q: Ratio, z2: Count) -> Bool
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
std.mcad.fasteners.bolt.HexBolt(size: BoltSize = .M10 per "ISO 4014:2022#4", grade: BoltGrade = .Class8_8 per "ISO 898-1:2013#Table-3", length: Length = 40 mm per "ISO 4014:2022#4", fully_threaded: Bool = false per "ISO 4017:2022#4", preload: Force = 22 kN) require length >= 2 * bolt_nominal_dia(size), "bolt length must be at least twice nominal diameter" require preload >= 0 N, "preload must be non-negative" [spec] ports: shank_load:AxialLoad, joint:BoltJoint
std.mcad.fasteners.bolt.bolt_head_clears_shank(size: BoltSize) -> Bool per "ISO 4014:2022#4"
std.mcad.fasteners.bolt.bolt_minor_below_nominal(size: BoltSize) -> Bool per "ISO 724:1993#4"
std.mcad.fasteners.bolt.bolt_nut_size(size: BoltSize) -> NutSize
std.mcad.fasteners.bolt.bolt_washer_size(size: BoltSize) -> WasherSize
std.mcad.fasteners.bolt.bolt_clearance_hole(size: BoltSize) -> Length
std.mcad.fasteners.bolt.bolt_tap_minor_dia(size: BoltSize) -> Length
std.mcad.fasteners.bolt.iso4014_standard_length(min_len: Length) -> Length per "ISO 4014:2022#4"
std.mcad.fasteners.bolt.is_iso4014_length(len: Length) -> Bool per "ISO 4017:2022#4"
std.mcad.fasteners.bolt.iso4014_thread_length(d: Length, len: Length) -> Length per "ISO 4014:2022#4"
std.mcad.fasteners.bolt.bolt_row_length(length: Length) -> Length
std.mcad.fasteners.bolt.bolt_length_through(size: BoltSize, grip: Length, washer: Length = 0 mm) -> Length
std.mcad.fasteners.bolt.bolt_stock_length(size: BoltSize, grip: Length, washer: Length = 0 mm) -> Length
std.mcad.fasteners.bolt.thread_size(size: BoltSize) [spec]
std.mcad.fasteners.bolt.bolt(size: BoltSize, length: Length, full: Bool = false, title: Text = "Bolt", metal: Text = "") [solid] ports: under_head:BoltJoint, thread_tip:AxialLoad
std.mcad.fasteners.bolt.seated_bolt(size: BoltSize, length: Length, full: Bool = false, title: Text = "Bolt", metal: Text = "") [solid] ports: under_head:BoltJoint, thread_tip:AxialLoad
std.mcad.fasteners.bolt.stud(size: BoltSize, length: Length, into: Length = 1.25 * bolt_nominal_dia(size) per "DIN 939:1995", title: Text = "Stud", metal: Text = "") require length > into && into > 0 mm, "a stud stands further out than it is screwed in" [solid] ports: seat_face:BoltJoint, tip_face:AxialLoad
std.mcad.fasteners.hole.hole(d: Length, depth: Length) [spec]
std.mcad.fasteners.hole.tapped_hole(size: BoltSize, thread: Length, depth: Length = thread + bolt_nominal_dia(size) / 2) [spec]
std.mcad.fasteners.hole.relief_groove(d: Length) require d >= 10 mm, "a groove needs a seat of 10 mm or more" [spec]
std.mcad.fasteners.key.KeySize {K2x2, K3x3, K4x4, K5x5, K6x6, K8x7, K10x8, K12x8, K14x9, K16x10, K18x11, K20x12, K22x14, K25x14, K28x16, K32x18, K36x20, K40x22, K45x25, K50x28, K56x32, K63x32, K70x36, K80x40, K90x45, K100x50}
std.mcad.fasteners.key.key_width(key: KeySize) -> Length
std.mcad.fasteners.key.key_height(key: KeySize) -> Length
std.mcad.fasteners.key.key_shaft_depth(key: KeySize) -> Length
std.mcad.fasteners.key.key_hub_depth(key: KeySize) -> Length
std.mcad.fasteners.key.key_top_d(key: KeySize) -> Length
std.mcad.fasteners.key.key_for(d: Length) -> KeySize
std.mcad.fasteners.key.key_of_width(width: Length) -> KeySize
std.mcad.fasteners.key.key_stock(room: Length) -> Length
std.mcad.fasteners.key.key_section(size: KeySize) [spec]
std.mcad.fasteners.key.parallel_key(shaft_d: Length, length: Length, square: Bool = false, metal: Text = "C45") [solid]
std.mcad.fasteners.key.shaft_keyway(shaft_d: Length, length: Length, square: Bool = false) [spec]
std.mcad.fasteners.key.hub_keyway(bore: Length, length: Length) [spec]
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
std.mcad.fasteners.locknut.BearingLocknut(code: LocknutCode = .KM08 per "DIN 981:2009#4", axial_preload: Force = 28 kN, allow_shear: Stress = 120 MPa per "DIN 981:2009#4") require axial_preload >= 0 N && allow_shear > 0 MPa, "non-negative preload and positive allowable shear" [spec] ports: axial_port:AxialLoad, seat:LocknutSeat
std.mcad.fasteners.locknut.TabLockWasher(code: LocknutCode = .KM08 per "DIN 5406:1970#4", axial_preload: Force = 28 kN) require axial_preload >= 0 N, "non-negative preload" [spec] ports: seat:LocknutSeat
std.mcad.fasteners.locknut.locknut_od_exceeds_thread(code: LocknutCode) -> Bool per "DIN 981:2009#4"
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
std.mcad.fasteners.nut.HexNut(size: NutSize = .M10 per "ISO 4032:2023#4", clamp_force: Force = 22 kN, allow_bearing: Stress = 350 MPa per "ISO 4032:2023#4") require clamp_force >= 0 N, "clamp force must be non-negative" [spec] ports: axial:AxialLoad, seat:NutSeat
std.mcad.fasteners.nut.JamNut(size: NutSize = .M10 per "DIN 439:1987#4", lock_force: Force = 10 kN, allow_bearing: Stress = 350 MPa per "ISO 4032:2023#4") require lock_force >= 0 N, "lock force must be non-negative" [spec] ports: axial:AxialLoad, seat:NutSeat
std.mcad.fasteners.nut.nut_style1_taller_than_jam(size: NutSize) -> Bool per "ISO 4032:2023#4"
std.mcad.fasteners.nut.nut_corners_exceed_flats(size: NutSize) -> Bool per "ISO 4032:2023#4"
std.mcad.fasteners.nut.nut_bolt_size(size: NutSize) -> BoltSize
std.mcad.fasteners.nut.nut(size: NutSize, metal: Text = "") [solid] ports: seat_face:NutSeat, top_face:NutSeat
std.mcad.fasteners.pin.PinShearJoint
std.mcad.fasteners.pin.taper_pin_ratio() -> Ratio
std.mcad.fasteners.pin.taper_pin_large_dia(d_small: Length, length: Length) -> Length
std.mcad.fasteners.pin.taper_pin_mean_dia(d_small: Length, length: Length) -> Length
std.mcad.fasteners.pin.pin_double_shear_stress(shear_force: Force, pin_dia: Length) -> Stress
std.mcad.fasteners.pin.dowel_pin_chamfer(pin_dia: Length) -> Length
std.mcad.fasteners.pin.TaperPin(d_small: Length = 8 mm per "ISO 2339:1986#4", length: Length = 50 mm per "ISO 2339:1986#4", shear_force: Force = 6 kN, allow_shear: Stress = 120 MPa per "ISO 2339:1986#4") require d_small >= 2 mm && length >= 3 * d_small, "ISO 2339 taper pin proportions" [spec] ports: shear_joint:PinShearJoint
std.mcad.fasteners.pin.DowelPin(diameter: Length = 10 mm @ m6 per "ISO 8734:1997#4", length: Length = 40 mm per "ISO 8734:1997#4", shear_force: Force = 14 kN, allow_shear: Stress = 180 MPa per "ISO 8734:1997#4") require diameter >= 2 mm && diameter <= 25 mm, "ISO 8734 dowel pin diameter range" require length >= 2 * diameter, "minimum dowel pin engagement length" [spec] ports: shear_joint:PinShearJoint
std.mcad.fasteners.pin.taper_pin(d: Length, length: Length, metal: Text = "") [solid] ports: seat_face:PinShearJoint, tip_face:PinShearJoint
std.mcad.fasteners.pin.taper_pin_hole(d: Length, length: Length, depth: Length, sunk: Length = 0 mm) require depth > 0 mm && sunk >= 0 mm && sunk < length, "the hole lies along the pin" [spec]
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
std.mcad.fasteners.retaining_ring.ExternalCirclip(code: CirclipCodeExt = .S30 per "DIN 471:2011#4", axial_thrust: Force = 8 kN, allow_groove_bearing: Stress = 240 MPa per "DIN 471:2011#4", allow_ring_shear: Stress = 360 MPa per "DIN 471:2011#4") require axial_thrust >= 0 N && allow_groove_bearing > 0 MPa && allow_ring_shear > 0 MPa, "valid thrust load and allowable stresses" [spec] ports: axial_port:AxialLoad, groove:CirclipGroove
std.mcad.fasteners.retaining_ring.InternalCirclip(code: CirclipCodeInt = .B62 per "DIN 472:2011#4", axial_thrust: Force = 25 kN, allow_groove_bearing: Stress = 240 MPa per "DIN 472:2011#4", allow_ring_shear: Stress = 360 MPa per "DIN 472:2011#4") require axial_thrust >= 0 N && allow_groove_bearing > 0 MPa && allow_ring_shear > 0 MPa, "valid thrust load and allowable stresses" [spec] ports: axial_port:AxialLoad, groove:CirclipGroove
std.mcad.fasteners.retaining_ring.ext_groove_below_shaft(code: CirclipCodeExt) -> Bool per "DIN 471:2011#4"
std.mcad.fasteners.retaining_ring.int_groove_above_bore(code: CirclipCodeInt) -> Bool per "DIN 472:2011#4"
std.mcad.fasteners.spline.SplinePressureAngle {PA30, PA37_5, PA45}
std.mcad.fasteners.spline.SplineModule = Length require self >= 0.5 mm && self <= 10 mm
std.mcad.fasteners.spline.SplineMesh
std.mcad.fasteners.spline.spline_angle_val(pa: SplinePressureAngle) -> Angle
std.mcad.fasteners.spline.spline_pitch_dia(m: SplineModule, z_teeth: Count) -> Length
std.mcad.fasteners.spline.spline_base_dia(m: SplineModule, z_teeth: Count, pa: SplinePressureAngle) -> Length
std.mcad.fasteners.spline.spline_major_dia(m: SplineModule, z_teeth: Count, pa: SplinePressureAngle) -> Length
std.mcad.fasteners.spline.spline_minor_dia(m: SplineModule, z_teeth: Count, pa: SplinePressureAngle) -> Length
std.mcad.fasteners.spline.spline_eff_tooth_height(m: SplineModule, pa: SplinePressureAngle) -> Length
std.mcad.fasteners.spline.spline_flank_pressure(torque: Torque, m: SplineModule, z_teeth: Count, pa: SplinePressureAngle, engage_len: Length, dist_factor: Ratio) -> Stress
std.mcad.fasteners.spline.spline_shaft_shear(torque: Torque, m: SplineModule, z_teeth: Count, pa: SplinePressureAngle) -> Stress
std.mcad.fasteners.spline.InvoluteSpline(m: SplineModule = 2.0 mm per "ISO 4156-1:2021#5", z_teeth: Count = 20 per "ISO 4156-1:2021#5", pa: SplinePressureAngle = .PA30 per "ISO 4156-1:2021#5", engage_len: Length = 36 mm per "ISO 4156-1:2021#5", torque: Torque = 650 Nm, omega: AngularVelocity = 800 rpm, dist_factor: Ratio = 0.75 per "ISO 4156-1:2021#5", allow_flank: Stress = 120 MPa per "ISO 4156-1:2021#5", allow_shear: Stress = 100 MPa per "ISO 4156-1:2021#5") require z_teeth >= 6 && engage_len > 0 mm && torque >= 0 Nm, "valid spline tooth count, length, and torque" require dist_factor > 0 && dist_factor <= 1.0, "load distribution factor in (0, 1]" [spec] ports: drive:Rotational, mesh:SplineMesh
std.mcad.fasteners.spline.spline_circles_ordered(m: SplineModule, z: Count, pa: SplinePressureAngle) -> Bool per "ISO 4156-1:2021#5"
std.mcad.fasteners.spring.SpringEndType {OpenNotGround, OpenGround, ClosedNotGround, ClosedGround}
std.mcad.fasteners.spring.SpringMaterial {MusicWire, OilTempered, ChromeVanadium, Stainless302}
std.mcad.fasteners.spring.SpringRate = 1 N / 1 mm
std.mcad.fasteners.spring.SpringIndex = Ratio require self >= 4 && self <= 16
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
std.mcad.fasteners.spring.HelicalCompressionSpring(d_wire: Length = 3.0 mm per "DIN EN 13906-1:2013#5", d_mean: Length = 24.0 mm per "DIN EN 13906-1:2013#5", n_active: Ratio = 10.0 per "DIN EN 13906-1:2013#5", free_len: Length = 75.0 mm per "DIN EN 13906-1:2013#5", end_type: SpringEndType = .ClosedGround per "DIN EN 13906-1:2013#5", material: SpringMaterial = .MusicWire per "DIN EN 13906-1:2013#5", working_load: Force = 180 N) require d_wire > 0 mm && d_mean > d_wire, "mean diameter must exceed wire diameter" require n_active >= 2.0 && working_load >= 0 N, "valid coil count and non-negative load" [spec] ports: load_port:AxialLoad, seat:SpringSeat
std.mcad.fasteners.spring.spring_wahl_exceeds_unity(c: SpringIndex) -> Bool per "DIN EN 13906-1:2013#5"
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
std.mcad.fasteners.washer.PlainWasher(size: WasherSize = .M10 per "ISO 7089:2000#4", clamp_force: Force = 22 kN, allow_bearing: Stress = 300 MPa per "ISO 7089:2000#4") require clamp_force >= 0 N, "clamp force must be non-negative" [spec] ports: axial:AxialLoad, seat:WasherFace
std.mcad.fasteners.washer.SpringWasher(size: WasherSize = .M10 per "DIN 127:1987#4", split_angle: Angle = 60 deg per "DIN 127:1987#4", clamp_force: Force = 18 kN, allow_bearing: Stress = 350 MPa per "ISO 7089:2000#4") require clamp_force >= 0 N, "clamp force must be non-negative" [spec] ports: axial:AxialLoad, seat:WasherFace
std.mcad.fasteners.washer.plain_washer_clears_bolt(size: WasherSize) -> Bool per "ISO 7089:2000#4"
std.mcad.fasteners.washer.spring_washer_clears_bolt(size: WasherSize) -> Bool per "DIN 127:1987#4"
std.mcad.fasteners.washer.slim_washer_thick(size: WasherSize) -> Length
std.mcad.fasteners.washer.slim_washer_od(size: WasherSize) -> Length
std.mcad.fasteners.washer.spring_washer(size: WasherSize, standard: Text = "DIN 127", metal: Text = "") [solid] ports: seat_face:WasherFace, top_face:WasherFace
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
std.mcad.fittings.BreatherPlug(thread_d: Length = 27 mm per "ARC REDUCER-1:2026#breather-plug", pitch: Length = 2 mm per "ARC REDUCER-1:2026#breather-plug", stem_len: Length = 14.5 mm per "ARC REDUCER-1:2026#breather-plug", collar_d: Length = 36.3 mm per "ARC REDUCER-1:2026#breather-plug", collar_len: Length = 5.6 mm per "ARC REDUCER-1:2026#breather-plug", neck_d: Length = 25.0 mm per "ARC REDUCER-1:2026#breather-plug", neck_len: Length = 13.0 mm per "ARC REDUCER-1:2026#breather-plug", bore_d: Length = 15.3 mm per "ARC REDUCER-1:2026#breather-plug", skirt_d: Length = 32.3 mm per "ARC REDUCER-1:2026#breather-plug", skirt_bore: Length = 25.1 mm per "ARC REDUCER-1:2026#breather-plug", vent_d: Length = 3.0 mm per "ARC REDUCER-1:2026#breather-plug", vent_count: Count = 4 per "ARC REDUCER-1:2026#breather-plug") require thread_d > 0 mm && pitch > 0 mm && bore_d > 0 mm, "positive breather thread and bore" require stem_len > 0 mm && collar_len > 0 mm && neck_len > 0 mm, "positive breather lengths" [solid] ports: housing:HousingPort
std.mcad.fittings.BreatherGasket(thread_d: Length = 27 mm per "ARC REDUCER-1:2026#breather-plug", od: Length = 38.3 mm per "ARC REDUCER-1:2026#breather-plug", thick: Length = 1.0 mm per "ARC REDUCER-1:2026#breather-plug") require thread_d > 0 mm && thick > 0 mm, "positive breather gasket size" [spec]
std.mcad.fittings.DrainPlug(kind: DrainPlugKind = .Cylindrical per "DIN 910:2001#4", thread_d: Length = 20 mm per "DIN 910:2001#4", pitch: Length = 1.5 mm per "DIN 910:2001#4", thread_len: Length = 15 mm per "DIN 910:2001#4", flange_d: Length = 30 mm per "DIN 910:2001#4", flange_len: Length = 4.4 mm per "DIN 910:2001#4", hex_af: Length = 22 mm per "DIN 910:2001#4", head_len: Length = 9 mm per "DIN 910:2001#4") require thread_d > 0 mm && pitch > 0 mm && thread_len > 0 mm, "positive drain plug thread" require head_len > 0 mm && hex_af > 0 mm, "positive drain plug drive head" [solid] ports: housing:HousingPort
std.mcad.fittings.DrainGasket(thread_d: Length = 20 mm per "ARC REDUCER-1:2026#drain-plug", od: Length = 30 mm per "ARC REDUCER-1:2026#drain-plug", thick: Length = 2.6 mm per "ARC REDUCER-1:2026#drain-plug") require thread_d > 0 mm && thick > 0 mm, "positive drain gasket size" [spec]
std.mcad.fittings.OilDipstick(thread_d: Length = 12 mm per "ARC REDUCER-1:2026#oil-dipstick", pitch: Length = 1.5 mm per "ARC REDUCER-1:2026#oil-dipstick", stem_d: Length = 6 mm per "ARC REDUCER-1:2026#oil-dipstick", tip_len: Length = 15.6 mm per "ARC REDUCER-1:2026#oil-dipstick", gauge_len: Length = 22.5 mm per "ARC REDUCER-1:2026#oil-dipstick", top_len: Length = 74.8 mm per "ARC REDUCER-1:2026#oil-dipstick", neck_len: Length = 11.0 mm per "ARC REDUCER-1:2026#oil-dipstick", washer_d: Length = 18 mm per "ARC REDUCER-1:2026#oil-dipstick", washer_t: Length = 1.2 mm per "ARC REDUCER-1:2026#oil-dipstick", knob_d: Length = 18 mm per "ARC REDUCER-1:2026#oil-dipstick", knob_len: Length = 6 mm per "ARC REDUCER-1:2026#oil-dipstick") require stem_d > 0 mm && thread_d > stem_d && neck_len > 0 mm, "valid dipstick stem and threaded neck" [solid] ports: housing:HousingPort
std.mcad.fittings.OilSightGlass(kind: OilSightGlassKind = .Flat per "GOST 12851:1967#4", aperture_d: Length = 32 mm per "GOST 12851:1967#4", body_t: Length = 8 mm per "GOST 12851:1967#4", flange_len: Length = 12 mm per "GOST 12851:1967#4", bolt_count: Count = 4 per "GOST 12851:1967#4") require aperture_d >= 12 mm && aperture_d <= 80 mm && body_t > 0 mm && flange_len > 0 mm, "valid sight glass envelope" [spec]
std.mcad.fittings.InspectionCover(opening_w: Length = 100 mm per "ARC REDUCER-1:2026#inspection-cover", opening_h: Length = 120 mm per "ARC REDUCER-1:2026#inspection-cover", margin_x: Length = 18 mm per "ARC REDUCER-1:2026#inspection-cover", margin_y: Length = 15 mm per "ARC REDUCER-1:2026#inspection-cover", thick: Length = 5.7 mm per "ARC REDUCER-1:2026#inspection-cover", corner_r: Length = 6 mm per "ARC REDUCER-1:2026#inspection-cover", bolt_hole_d: Length = 9 mm per "ISO 273:1979#4", bolt_edge_x: Length = 8 mm per "ARC REDUCER-1:2026#inspection-cover", bolt_edge_y: Length = 11.5 mm per "ARC REDUCER-1:2026#inspection-cover") require opening_w > 0 mm && opening_h > 0 mm && thick > 0 mm, "positive inspection cover dimensions" require margin_x > 0 mm && margin_y > 0 mm && corner_r >= 0 mm, "positive inspection cover margins" [spec]
std.mcad.fittings.InspectionGasket(opening_w: Length = 100 mm per "ARC REDUCER-1:2026#inspection-cover", opening_h: Length = 120 mm per "ARC REDUCER-1:2026#inspection-cover", margin_x: Length = 18 mm per "ARC REDUCER-1:2026#inspection-cover", margin_y: Length = 15 mm per "ARC REDUCER-1:2026#inspection-cover", thick: Length = 1.5 mm per "ARC REDUCER-1:2026#inspection-cover", bolt_hole_d: Length = 9 mm per "ISO 273:1979#4", bolt_edge_x: Length = 8 mm per "ARC REDUCER-1:2026#inspection-cover", bolt_edge_y: Length = 11.5 mm per "ARC REDUCER-1:2026#inspection-cover") require opening_w > 0 mm && opening_h > 0 mm && thick > 0 mm, "positive inspection gasket dimensions" [spec]
std.mcad.fittings.GreaseNipple(size: GreaseNippleSize = .M10x1 per "DIN 71412:2005#4", head_d: Length = 6.7 mm per "DIN 71412:2005#4", check_ball_d: Length = 2.5 mm per "DIN 71412:2005#4") require head_d > 0 mm && check_ball_d > 0 mm, "positive grease nipple ball and head" [spec] ports: housing:HousingPort
std.mcad.fittings.oil_ring(d: Length, hub: Length, seat: Length, length: Length, wall: Length, out: Length = 2 mm, rim: Length = 6 mm, teeth: Count = 3, edge: Length = 0.5 mm, gap: Length = 0.4 mm, title: Text = "Oil ring", metal: Text = "CT3") [solid]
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
std.mcad.hardware.LiftingEyebolt(size: EyeboltSize = .M12 per "DIN 580:2010#4", thread_len: Length = 20.5 mm per "DIN 580:2010#4", load_force: Force = 2.5 kN, safety_factor: Ratio = 1.0, sling_angle: Angle = 0 deg) require thread_len > 0 mm && load_force >= 0 kN && safety_factor >= 1.0, "valid eyebolt load inputs" require sling_angle >= 0 deg && sling_angle <= 45 deg, "DIN 580 limits sling angle to 45 degrees" [spec]
std.mcad.hardware.BearingCap(kind: BearingCoverKind = .Open per "ARC REDUCER-1:2026#cover-fasteners", bearing_od: Length = 80 mm @ H7 per "ISO 286-2:2010#Table-1", shaft_d: Length = 35 mm, flange_t: Length = 10 mm per "ARC REDUCER-1:2026#cover-fasteners", pilot_len: Length = 8 mm per "ARC REDUCER-1:2026#cover-fasteners", wall_t: Length = 7 mm per "ARC REDUCER-1:2026#cover-fasteners", seal_od: Length = 55 mm per "DIN 3760:1976#4") require bearing_od >= 30 mm && flange_t > 0 mm && pilot_len > 0 mm && wall_t > 0 mm, "positive bearing cap dimensions" [spec] ports: seat:BearingCapSeat
std.mcad.hardware.BearingSleeve(bearing_od: Length = 80 mm @ H7 per "ISO 286-2:2010#Table-1", sleeve_od: Length = 100 mm @ h6 per "ISO 286-2:2010#Table-1", flange_od: Length = 136 mm per "ARC REDUCER-1:2026#bearing-sleeve", sleeve_len: Length = 52 mm, flange_t: Length = 12 mm per "ARC REDUCER-1:2026#bearing-sleeve", bolt_count: Count = 6 per "ARC REDUCER-1:2026#bearing-sleeve") require bearing_od > 0 mm && sleeve_len > flange_t && flange_t > 0 mm && bolt_count >= 4, "valid bearing sleeve envelope" [spec] ports: seat:BearingCapSeat
std.mcad.hardware.ShaftEndPlate(kind: ShaftEndPlateKind = .DoubleScrew per "TCVN 1890:1976#4", shaft_d: Length = 40 mm @ h6 per "ISO 286-2:2010#Table-1", plate_od: Length = 54 mm per "TCVN 1890:1976#4", plate_t: Length = 6 mm per "TCVN 1890:1976#4", screw_d: Length = 8 mm per "ISO 4017:2022#4", axial_load: Force = 2.0 kN, allow_bearing: Stress = 120 MPa) require shaft_d >= 12 mm && plate_od > shaft_d && plate_t > 0 mm && screw_d > 0 mm && axial_load >= 0 kN, "valid shaft end plate geometry" [spec]
std.mcad.material.EngineeringMaterial(name: Text, youngs_modulus: Pressure, poisson: Ratio, yield_strength: Pressure, density: Density, friction: Ratio = 0.2) [spec]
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
std.mcad.mechanisms.FourBarLinkage(ground: Length = 120 mm, crank: Length = 40 mm, coupler: Length = 100 mm, rocker: Length = 80 mm) [spec]
std.mcad.mechanisms.brake_effective_radius(r_in: Length, r_out: Length, model: FrictionPadModel) -> Length
std.mcad.mechanisms.disk_brake_torque(mu: Ratio, f_n: Force, r_eff: Length) -> Torque
std.mcad.mechanisms.rotational_stopping_energy(inertia: Inertia, omega: AngularVelocity) -> Energy
std.mcad.mechanisms.disk_brake_stopping_time(inertia: Inertia, omega: AngularVelocity, torque: Torque) -> Time
std.mcad.mechanisms.DiskBrake(model: FrictionPadModel = .UniformWear, r_inner: Length = 100 mm, r_outer: Length = 150 mm, clamp_force: Force = 5000 N, mu: Ratio = 0.4, inertia: Inertia = 0.5 kg * m2, omega_init: AngularVelocity = 100 rad/s, max_stop_energy: Energy = 5000 J, max_stop_time: Time = 0.5 s) require r_inner > 0 mm && r_outer > r_inner && clamp_force >= 0 N && mu > 0 && mu <= 1 && inertia > 0 kg * m2 && omega_init >= 0 rad/s && max_stop_energy > 0 J && max_stop_time > 0 s, "valid brake" [spec] ports: rotor:Rotational
std.mcad.mechanisms.cam_max_pressure_angle(profile: CamMotionProfile, lift: Length, base_r: Length, roller_r: Length, rise_ang: Angle) -> Angle
std.mcad.mechanisms.cam_pressure_angle_ok(alpha: Angle) -> Bool
std.mcad.mechanisms.cam_peak_follower_velocity(profile: CamMotionProfile, lift: Length, rise_ang: Angle, omega: AngularVelocity) -> Velocity
std.mcad.mechanisms.CamFollower(profile: CamMotionProfile = .Harmonic, lift: Length = 20 mm, base_radius: Length = 45 mm, roller_radius: Length = 10 mm, rise_angle: Angle = 90 deg, omega: AngularVelocity = 600 rpm) require lift > 0 mm && base_radius > 0 mm && roller_radius >= 0 mm && rise_angle > 0 deg && rise_angle < 360 deg && omega >= 0 rpm, "valid cam" [spec]
std.mcad.mesh.MeshTopology {SurfaceTri, VolumeTet, VolumeHex}
std.mcad.mesh.MeshPolicy(topology: MeshTopology = .SurfaceTri, max_aspect: Ratio = 10, min_jacobian: Ratio = 0.05, require_watertight: Bool = true, require_manifold: Bool = true, alternating_diagonals: Bool = true) [spec]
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
std.mcad.seals.seal.LipSeal(material: SealElastomer = .NBR, shaft_d: Length = 45 mm @ h11 per "ISO 6194-1:2007#5", housing_d: Length = 65 mm @ H8 per "ISO 6194-1:2007#5", width: Length = 8 mm per "DIN 3760:1976#4", omega: AngularVelocity = 1500 rpm, oil_temp: Temperature = 80 degC, shaft_ra: Length = 0.4 um per "ISO 6194-1:2007#6") require shaft_d >= 6 mm && housing_d > shaft_d, "valid rotary seal diameters" require width >= 5 mm, "minimum axial lip seal width" [spec] ports: shaft:Rotational, interface:SealInterface, seat_face:SealInterface, outer_od:SealInterface, inner_lip:Rotational
std.mcad.seals.seal.lip_seal(d: Length, outside: Length, width: Length, title: Text = "Shaft seal", number: Text = "", metal: Text = "NBR") require outside > d && d > 0 mm && width > 0 mm, "a shaft seal needs a wall and a width" [solid] ports: seat_face:SealInterface, outer_od:SealInterface, inner_lip:Rotational
std.mcad.seals.seal.ORing(cs: ORingSection = .CS3_53 per "ISO 3601-1:2012#4", service: ORingService = .Static per "ISO 3601-2:2012#6", ring_id: Length = 40.87 mm per "ISO 3601-1:2012#4", groove_dia: Length = 42.0 mm, gland_depth: Length = 2.8 mm per "ISO 3601-2:2012#6", gland_width: Length = 4.6 mm per "ISO 3601-2:2012#6") require ring_id > 0 mm && groove_dia >= ring_id, "groove diameter must seat O-ring without buckling" [spec] ports: gland:ORingGland
std.mcad.seals.seal.fkm_velocity_exceeds_nbr() -> Bool
std.mcad.semantic_mates.SemanticMateFlange() [solid]
std.mcad.shape.Outline = List<List<Length>>
std.mcad.shape.hex(across: Length) -> Outline
std.mcad.shape.cylinder(d: Length, length: Length, start_chamfer: Length = 0 mm, end_chamfer: Length = 0 mm, start_round: Length = 0 mm, end_round: Length = 0 mm, start_fillet: Length = 0 mm, end_fillet: Length = 0 mm, view: Text = "", cad: Cad = Cad {}) require d > 0 mm && length > 0 mm, "a cylinder needs a size" [solid]
std.mcad.shape.tube(d: Length, bore: Length, length: Length, start_chamfer: Length = 0 mm, end_chamfer: Length = 0 mm, start_mouth: Length = 0 mm, end_mouth: Length = 0 mm, start_round: Length = 0 mm, end_round: Length = 0 mm, view: Text = "", cad: Cad = Cad {}, mesh: Teeth = Teeth {}) require d > bore && bore > 0 mm && length > 0 mm, "a tube needs a wall and a length" [solid]
std.mcad.shape.cone(d: Length, d_end: Length, length: Length, view: Text = "", cad: Cad = Cad {}) require d >= 0 mm && d_end >= 0 mm && length > 0 mm, "a cone needs a size" [solid]
std.mcad.shape.block(length: Length, width: Length, height: Length, round: Length = 0 mm, chamfer: Length = 0 mm, corners: List<Text> = [], start_round: Length = 0 mm, end_round: Length = 0 mm, start_chamfer: Length = 0 mm, end_chamfer: Length = 0 mm, draft: Angle = 0 deg, pull: Text = "", cad: Cad = Cad {}) require length > 0 mm && width > 0 mm && height > 0 mm, "a block needs a size" [solid]
std.mcad.shape.extrude(outline: Outline, length: Length, start_round: Length = 0 mm, end_round: Length = 0 mm, start_chamfer: Length = 0 mm, end_chamfer: Length = 0 mm, draft: Angle = 0 deg, pull: Text = "", view: Text = "", along: Text = "", cad: Cad = Cad {}) require length > 0 mm, "an extrusion needs a length" [solid]
std.mcad.shape.revolve(outline: Outline, sweep: Angle = 360 deg, view: Text = "", along: Text = "", cad: Cad = Cad {}) require sweep > 0 deg && sweep <= 360 deg, "a revolve sweep must be in (0, 360] deg" [solid]
std.mcad.shape.sweep(path: Outline, d: Length = 0 mm, bore: Length = 0 mm, bend: Length = 0 mm, outline: Outline = [], holes: List<Outline> = [], twist: Angle = 0 deg, scale: Ratio = 1, cad: Cad = Cad {}) require scale > 0, "a sweep needs a positive scale" [solid]
std.mcad.shape.loft(sections: List<Outline>, steps: Count = 1, smooth: Bool = false, cad: Cad = Cad {}) require steps >= 1, "a loft needs at least one axial step" [spec]
std.mcad.shape.fillet(r: Length, edges: List<Text>) require r > 0 mm, "a fillet needs a radius" [solid]
std.mcad.shape.chamfer(size: Length, edges: List<Text>) require size > 0 mm, "a chamfer needs a size" [solid]
std.mcad.shape.Teeth(section: Outline = [], count: Count = 0, twist: Angle = 0 deg) [spec]
std.mcad.shape.Arc(at: List<Length> = [], r: Length = 0 mm, from: List<Length> = [], to: List<Length> = [], hollow: Bool = false, round: Length = 0 mm) [spec]
std.mcad.shape.involute(module: Length, teeth: Count, shift: Ratio = 0, helix: Angle = 0 deg, cone: Angle = 0 deg) require module > 0 mm && teeth >= 6, "an involute tooth needs a module and at least six teeth" require cone >= 0 deg && cone < 90 deg && (helix == 0 deg || cone == 0 deg), "an involute cone angle must be in [0, 90) deg and cannot combine with helix" [spec]
std.mcad.tolerance.ToleranceBand(nominal: Length, plus: Length = 0.1 mm, minus: Length = 0.1 mm) [spec]
std.mcad.tolerance.worst_case_margin(nominal_gap: Length, total_half_tol: Length) -> Length
std.mcad.tolerance.rss_half_band_2(t1: Length, t2: Length) -> Length
std.mcad.tolerance.rss_half_band_3(t1: Length, t2: Length, t3: Length) -> Length
std.mcad.tolerance.min_clearance(hole_min: Length, shaft_max: Length) -> Length
std.mcad.tolerance.max_clearance(hole_max: Length, shaft_min: Length) -> Length
std.mcad.tolerance.StackupResult(nominal_gap: Length = 0 mm, wc_min: Length = 0 mm, wc_max: Length = 0 mm, rss_sigma: Length = 0 mm, rss_min: Length = 0 mm, rss_max: Length = 0 mm, cpk: Ratio = 0, wc_clear: Bool = true) [spec]
std.mcad.tolerance.FitClearanceResult(nominal: Length = 10 mm, min_clearance: Length = 0 um, max_clearance: Length = 0 um, is_interference: Bool = false, is_transition: Bool = false, is_clearance: Bool = true) [spec]
std.mcad.tolerance.axial_stackup_wc_rss(nominal_gap: Length, tols: List<Length>, cpk_proc: Ratio = 1.33) -> StackupResult per "ASME Y14.5:2018#3"
std.mcad.tolerance.differential_thermal_growth(span: Length, alpha_shaft: Ratio, alpha_housing: Ratio, delta_t: Temperature) -> Length per "ISO 286-1:2010#4"
std.mcad.tolerance.iso286_fit_clearance(nominal: Length, hole_es: Length, hole_ei: Length, shaft_es: Length, shaft_ei: Length) -> FitClearanceResult per "ISO 286-1:2010#3"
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
std.norms.asme.asme.bpvc_shell_wall_adequate(actual_wall: Length, pressure: Pressure, inner_radius: Length, allowable_stress: Stress, joint_eff: Ratio) -> Bool per asme_bpvc_viii_1.clause("UG-27")
std.norms.asme.asme.gdt_position_tolerance(pos_tol: Length) -> Bool per "ASME Y14.5-2018#5.3"
std.norms.asme.asme.datum_flatness(flat: Length) -> Bool per asme_y14_5_2018.clause("8.4.2")
std.norms.asme.asme.asme_rule1_bridge_explicit(principle: AsmePrinciple) -> Bool per asme_y14_5_2018.clause("5.8.1")
std.norms.asme.asme.PressureVesselSpec(burst_margin: Ratio, joint_eff: Ratio, datum_tol: Length) per "ASME BPVC-VIII-1:2023#UG-27" [spec]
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
std.norms.asme.bpvc_viii.ug27_cyl_wall_adequate_ca(actual_wall: Length, pressure: Pressure, inner_radius: Length, allowable_stress: Stress, joint_eff: Ratio, corrosion_allowance: Length) -> Bool per "ASME BPVC-VIII-1:2023#UG-27"
std.norms.asme.bpvc_viii.ug27_thin_wall_validity(pressure: Pressure, allowable_stress: Stress, joint_eff: Ratio) -> Bool per asme_bpvc_viii_1_2023.clause("UG-27")
std.norms.asme.bpvc_viii.ug32_hemi_head_adequate(actual_wall: Length, pressure: Pressure, inner_dia: Length, allowable_stress: Stress, joint_eff: Ratio, corrosion_allowance: Length) -> Bool per "ASME BPVC-VIII-1:2023#UG-32"
std.norms.asme.bpvc_viii.ug32_ellipsoidal_head_adequate(actual_wall: Length, pressure: Pressure, inner_dia: Length, allowable_stress: Stress, joint_eff: Ratio, corrosion_allowance: Length) -> Bool per asme_bpvc_viii_1_2023.clause("UG-32")
std.norms.asme.bpvc_viii.uw12_efficiency_discrete(rt: WeldJointRadiography) -> Bool per "ASME BPVC-VIII-1:2023#UW-12"
std.norms.asme.bpvc_viii.ug99_hydro_test_minimum(test_pressure: Pressure, mawp: Pressure) -> Bool per "ASME BPVC-VIII-1:2023#UG-99"
std.norms.asme.bpvc_viii.BpvcViiiVesselSpec(design_pressure: Pressure, allowable_stress: Pressure, joint_eff: Ratio, hydro_test_pressure: Pressure, mawp: Pressure, corrosion_allowance: Length) per "ASME BPVC-VIII-1:2023#UG-27" [spec]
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
std.norms.asme.bridges.bridge_y145_iso_envelope_explicit(has_rule1: Bool, has_i: Bool) -> Bool per "ASME Y14.5-2018#5.8.1"
std.norms.asme.bridges.bridge_r1506_iso10218_harmonized(max_stopping_distance: Length, minimum_safe_distance: Length) -> Bool per "ANSI/RIA R15.06:2012#5.1"
std.norms.asme.bridges.bridge_b41_iso286_mm_positive(nominal_in: Ratio) -> Bool per "ASME B4.1:1967-R2020#Table-1"
std.norms.asme.bridges.bridge_agma_kv_ge_unity(pitch_line_velocity: Velocity, quality_qv: Ratio) -> Bool per agma_2001_d04_2004.clause("10")
std.norms.asme.bridges.AsmeIsoBridgeSpec(stop_margin: Length, agma_kv: Ratio, nominal_mm: Length) per "ANSI/RIA R15.06:2012#5.1" [spec]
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
std.norms.asme.fits_b4.b41_clearance_ordered(nominal: Length, fit: B41FitClass) -> Bool per "ASME B4.1:1967-R2020#Table-1"
std.norms.asme.fits_b4.b41_rc4_positive_clearance(nominal: Length) -> Bool per asme_b4_1_1967.clause("Table-1")
std.norms.asme.fits_b4.b41_lc1_non_negative_clearance(nominal: Length) -> Bool per "ASME B4.1:1967-R2020#Table-2"
std.norms.asme.fits_b4.b41_lt3_is_transition(nominal: Length) -> Bool per "ASME B4.1:1967-R2020#Table-3"
std.norms.asme.fits_b4.b41_ln2_is_interference(nominal: Length) -> Bool per "ASME B4.1:1967-R2020#Table-4"
std.norms.asme.fits_b4.b41_fn5_is_interference(nominal: Length) -> Bool per "ASME B4.1:1967-R2020#Table-5"
std.norms.asme.fits_b4.AsmeB41FitSpec(nominal_dia: Length, rc_min_clearance: Length, fn_max_clearance: Length) per "ASME B4.1:1967-R2020#Table-1" [spec]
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
std.norms.asme.piping_b31.b31_nominal_wall_adequate(t_nom: Length, p: Pressure, od: Length, s: Stress, e: Ratio, w: Ratio, y: Ratio, ca: Length) -> Bool per asme_b31_3_2022.clause("304.1.2")
std.norms.asme.piping_b31.b31_mill_tol_enforced(t_nom: Length, t_min: Length) -> Bool per "ASME B31.3:2022#304.1.2"
std.norms.asme.piping_b31.b31_expansion_range_ok(se_calc: Stress, cycles: Ratio, sc: Stress, sh: Stress) -> Bool per asme_b31_3_2022.clause("302.3.5")
std.norms.asme.piping_b31.b31_hydro_test_meets_min(p_test: Pressure, p_design: Pressure, st: Stress, s_design: Stress) -> Bool per "ASME B31.3:2022#345.4.2"
std.norms.asme.piping_b31.b165_rating_adequate(op_p: Pressure, cls: FlangeClassB165, mat: FlangeMaterialB165, temp_c: Ratio) -> Bool per asme_b16_5_2020.clause("Table-2-1.1")
std.norms.asme.piping_b31.b165_bolt_circle_clears_gasket(pcd: Length, bore_d: Length, gasket_od: Length, bolt_d: Length) -> Bool per "ASME B16.5:2020#6.4"
std.norms.asme.piping_b31.b165_gasket_seated(bolt_force: Force, gasket_mean_d: Length, eff_width_b: Length, seating_y: Stress) -> Bool per "ASME B16.5:2020#6.4"
std.norms.asme.piping_b31.AsmeB313PipingSpec(nominal_wall: Length, t_min: Length, expansion_stress: Pressure, s_allow_exp: Pressure, hydro_pressure: Pressure, design_pressure: Pressure) per "ASME B31.3:2022#304.1.2" [spec]
std.norms.asme.piping_b31.AsmeB165FlangeSpec(operating_pressure: Pressure, rated_pressure: Pressure, bolt_circle: Length, gasket_od: Length, bolt_dia: Length, bolt_preload: Force, gasket_seating_force: Force) per "ASME B16.5:2020#Table-2-1.1" [spec]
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
std.norms.asme.shafts_keys_b17.b17_width_gt_rect_height(sz: KeySizeB17) -> Bool per asme_b17_1_r2018.clause("Table-1")
std.norms.asme.shafts_keys_b17.b17_key_shear_adequate(torque: Torque, shaft_d: Length, key_w: Length, key_l: Length, allow_shear: Stress) -> Bool per "ASME B17.1:1967-R2018#Table-1"
std.norms.asme.shafts_keys_b17.b17_key_crush_adequate(torque: Torque, shaft_d: Length, key_h: Length, key_l: Length, allow_bear: Stress) -> Bool per "ASME B17.1:1967-R2018#Table-1"
std.norms.asme.shafts_keys_b17.b17_key_len_meets_min(key_l: Length, torque: Torque, shaft_d: Length, key_w: Length, key_h: Length, allow_shear: Stress, allow_bear: Stress) -> Bool per asme_b17_1_r2018.clause("Table-1")
std.norms.asme.shafts_keys_b17.b106_goodman_adequate(sigma_a: Stress, sigma_m: Stress, se: Stress, sut: Stress, sf_min: Ratio) -> Bool per asme_b106_1m_1985.clause("3.2")
std.norms.asme.shafts_keys_b17.b106_soderberg_adequate(sigma_a: Stress, sigma_m: Stress, se: Stress, sy: Stress, sf_min: Ratio) -> Bool per "ASME B106.1M:1985#3.2"
std.norms.asme.shafts_keys_b17.b106_whirl_margin_safe(op_speed: AngularVelocity, crit_speed: AngularVelocity) -> Bool per "ASME B106.1M:1985#4.1"
std.norms.asme.shafts_keys_b17.AsmeB17KeySpec(key_shear: Pressure, allow_shear: Pressure, key_bearing: Pressure, allow_bearing: Pressure, hub_depth: Length, key_height: Length) per "ASME B17.1:1967-R2018#Table-1" [spec]
std.norms.asme.shafts_keys_b17.AsmeB106ShaftFatigueSpec(goodman_sf: Ratio, soderberg_sf: Ratio, op_speed: AngularVelocity, crit_speed: AngularVelocity) per "ASME B106.1M:1985#3.2" [spec]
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
std.norms.asme.springs_welds.b183_counterbore_clears_head(sz: ShcsSizeB183) -> Bool per asme_b18_3_2012.clause("Table-1A")
std.norms.asme.springs_welds.b183_normal_ge_close_hole(sz: ShcsSizeB183) -> Bool per "ASME B18.3:2012#Table-1A"
std.norms.asme.springs_welds.aws_fillet_leg_ok(leg: Length, thickest_plate: Length) -> Bool per aws_d1_1_2020.clause("Table-5.8")
std.norms.asme.springs_welds.aws_fillet_shear_ok(load: Force, leg: Length, weld_len: Length, el: WeldElectrode) -> Bool per "AWS D1.1:2020#Table-2.3"
std.norms.asme.springs_welds.bpvc_ix_thickness_qualified(prod_t: Length, test_coupon_t: Length) -> Bool per asme_bpvc_ix_2023.clause("QW-451")
std.norms.asme.springs_welds.spring_index_in_range(mean_d: Length, wire_d: Length) -> Bool per sae_hs795_2017.clause("4.2")
std.norms.asme.springs_welds.spring_no_solid_clash(free_len: Length, deflection: Length, active_coils: Ratio, wire_d: Length, ends: SpringEndType) -> Bool per "SAE HS-795:2017#4.4"
std.norms.asme.springs_welds.spring_buckling_ok(free_len: Length, mean_d: Length) -> Bool per "SAE HS-795:2017#4.6"
std.norms.asme.springs_welds.AsmeB183FastenerSpec(counterbore_dia: Length, head_dia: Length, hole_dia: Length, nominal_dia: Length) per "ASME B18.3:2012#Table-1A" [spec]
std.norms.asme.springs_welds.AwsD11WeldSpec(fillet_leg: Length, min_fillet_leg: Length, fillet_shear: Pressure, allowable_shear: Pressure, prod_thickness: Length, qualified_max_t: Length) per "AWS D1.1:2020#Table-2.3" [spec]
std.norms.asme.springs_welds.HelicalSpringSpec(spring_index: Ratio, working_height: Length, solid_height: Length, slenderness: Ratio) per "SAE HS-795:2017#4.2" [spec]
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
std.norms.asme.threads_b1.b11_thread_order_valid(major_dia: Length, pitch: Length) -> Bool per "ASME B1.1-2019#8.2"
std.norms.asme.threads_b1.b11_engagement_steel_ok(engaged_len: Length, major_dia: Length) -> Bool per asme_b1_1_2019.clause("8.2")
std.norms.asme.threads_b1.b11_engagement_aluminum_ok(engaged_len: Length, major_dia: Length) -> Bool per "ASME B1.1-2019#8.2"
std.norms.asme.threads_b1.b11_class_pair_compatible(ext_cls: ThreadClass, int_cls: ThreadClass) -> Bool per asme_b1_1_2019.clause("6.2")
std.norms.asme.threads_b1.b1821_hex_flats_exceeds_shank(size: UnifiedSize) -> Bool per asme_b18_2_1_2012.clause("Table-1")
std.norms.asme.threads_b1.AsmeB11ThreadSpec(pitch_dia: Length, major_dia: Length, steel_engagement: Length, aluminum_engagement: Length, hex_flats: Length) per "ASME B1.1-2019#8.2" [spec]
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
std.norms.asme.y14_5_gdt.y145_rule1_envelope_bounded(form_error: Length, kind: Y145FeatureKind, actual_size: Length, mmc_size: Length) -> Bool per "ASME Y14.5-2018#5.8.1"
std.norms.asme.y14_5_gdt.y145_rule2_rfs_zero_bonus(kind: Y145FeatureKind, actual_size: Length, mmc_size: Length, lmc_size: Length) -> Bool per asme_y14_5_gdt_std.clause("5.8.2")
std.norms.asme.y14_5_gdt.y145_composite_frtzf_within_pltzf(pltzf_tol: Length, frtzf_tol: Length) -> Bool per "ASME Y14.5-2018#10.5.1"
std.norms.asme.y14_5_gdt.y145_projected_zone_covers_mate(zone_height: Length, mating_max_thickness: Length) -> Bool per "ASME Y14.5-2018#5.9.5"
std.norms.asme.y14_5_gdt.y145_third_angle_projection(proj: Y145Projection) -> Bool per "ASME Y14.3-2012#3.1"
std.norms.asme.y14_5_gdt.y145_vc_hole_positive(mmc_hole: Length, geom_tol: Length) -> Bool per asme_y14_5_gdt_std.clause("5.10.2")
std.norms.asme.y14_5_gdt.AsmeY145DeltaSpec(frtzf_tol: Length, pltzf_tol: Length, proj_height: Length, mating_thickness: Length, rfs_bonus: Length, hole_vc: Length) per "ASME Y14.5-2018#5.8" [spec]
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
std.norms.iec.batteries_sensors.cell_voltage_window(v_cell: Voltage, chem: LiIonChemistry) -> Bool per "IEC 62133-2:2017#7.3.1"
std.norms.iec.batteries_sensors.nmc_cell_cutoff_window(v_cell: Voltage) -> Bool per "IEC 62133-2:2017#7.3.1"
std.norms.iec.batteries_sensors.pack_charge_temp_window(t_cell: Temp) -> Bool per "IEC 62133-2:2017#5.6.2"
std.norms.iec.batteries_sensors.pack_discharge_temp_window(t_cell: Temp) -> Bool per "IEC 62133-2:2017#5.6.2"
std.norms.iec.batteries_sensors.pack_cell_balance_delta(v_max_cell: Voltage, v_min_cell: Voltage) -> Bool per "IEC 62133-2:2017#5.6.3"
std.norms.iec.batteries_sensors.pack_discharge_c_rate_limit(i_disch: Current, capacity_ah: amp_hour, max_c: Ratio) -> Bool per "IEC 62133-2:2017#7.3.2"
std.norms.iec.batteries_sensors.pack_fuse_short_circuit_margin(i_fuse: Current, i_cont: Current, i_short: Current) -> Bool per "IEC 62133-2:2017#7.3.2"
std.norms.iec.batteries_sensors.pack_voltage_sag_above_cutoff(v_ocv: Voltage, i_peak: Current, r_int: Resistance, chem: LiIonChemistry) -> Bool per "IEC 62133-2:2017#7.3.1"
std.norms.iec.batteries_sensors.plc_input_logic_low(v_in: Voltage, kind: PlcInputType) -> Bool per "IEC 61131-2:2017#Table-22"
std.norms.iec.batteries_sensors.plc_input_logic_high(v_in: Voltage, kind: PlcInputType) -> Bool per "IEC 61131-2:2017#Table-22"
std.norms.iec.batteries_sensors.plc_input_on_current_band(i_in: Current, kind: PlcInputType) -> Bool per "IEC 61131-2:2017#Table-22"
std.norms.iec.batteries_sensors.plc_supply_24v_band(v_supply: Voltage) -> Bool per "IEC 61131-2:2017#Table-6"
std.norms.iec.batteries_sensors.rtd_error_within_class(err_k: Temp, cls: RtdAccuracyClass, temp_k: Temp) -> Bool per "IEC 60751:2022#5.1.2"
std.norms.iec.batteries_sensors.rtd_self_heating_limited(i_sense: Current, sensor: RtdSensorType, temp_k: Temp) -> Bool per "IEC 60751:2022#6.2"
std.norms.iec.batteries_sensors.IecBatteriesSensorsSpec(nmc_max_v: Voltage, balance_delta: Voltage, plc_low: Voltage, plc_high_t1: Voltage, pt100_0c: Resistance) per "IEC 62133-2:2017#5.6" [spec]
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
std.norms.iec.emc.esd_contact_immunity(rating: Voltage, level: EsdLevel) -> Bool per "IEC 61000-4-2:2008#Table-1"
std.norms.iec.emc.esd_air_immunity(rating: Voltage, level: EsdLevel) -> Bool per "IEC 61000-4-2:2008#Table-1"
std.norms.iec.emc.eft_burst_immunity(rating: Voltage, level: EftLevel, emc_port: EmcPortType) -> Bool per "IEC 61000-4-4:2012#Table-1"
std.norms.iec.emc.surge_immunity_le(rating: Voltage, level: SurgeLevel) -> Bool per "IEC 61000-4-5:2014#Table-1"
std.norms.iec.emc.surge_immunity_ll(rating: Voltage, level: SurgeLevel) -> Bool per "IEC 61000-4-5:2014#Table-1"
std.norms.iec.emc.conducted_emission_qp_cap(measured_dbuv: Ratio, cls: EmissionClass, freq: Frequency) -> Bool per "CISPR 32:2015#Table-A.10"
std.norms.iec.emc.conducted_emission_avg_cap(measured_dbuv: Ratio, cls: EmissionClass, freq: Frequency) -> Bool per "CISPR 32:2015#Table-A.10"
std.norms.iec.emc.radiated_emission_cap(measured_dbuv_m: Ratio, cls: EmissionClass, freq: Frequency) -> Bool per "CISPR 32:2015#Table-A.4"
std.norms.iec.emc.decoupling_placement_rule(cap_to_pin_dist: Length, edge_freq: Frequency) -> Bool per "IEC 61000-6-2:2016#9.1"
std.norms.iec.emc.ground_return_loop_height(trace_to_plane_h: Length, trace_width: Length) -> Bool per "IEC 61000-6-2:2016#9.2"
std.norms.iec.emc.ground_stitch_via_pitch(pitch: Length) -> Bool per "IEC 61000-6-2:2016#9.2"
std.norms.iec.emc.IecEmcComplianceSpec(esd_contact: Voltage, esd_air: Voltage, eft_mains: Voltage, surge_le: Voltage, rad_3m_dbuv_m: Ratio) per "IEC 61000-6-2:2016#8.1" [spec]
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
std.norms.iec.enclosure_ip.solid_protection_gap(max_opening: Length, solid: IpSolidDigit) -> Bool per "IEC 60529:2013#Table-2"
std.norms.iec.enclosure_ip.dust_tight_seal_ip6x(gap_after_compression: Length, compression_ratio: Ratio) -> Bool per "IEC 60529:2013#13.6"
std.norms.iec.enclosure_ip.submersion_depth_ipx7(depth: Length, duration: Time) -> Bool per "IEC 60529:2013#14.2.7"
std.norms.iec.enclosure_ip.continuous_submersion_ipx8(depth: Length, duration: Time) -> Bool per "IEC 60529:2013#14.2.8"
std.norms.iec.enclosure_ip.high_pressure_jet_ipx9k(pressure: Pressure, flow: lpm) -> Bool per "IEC 60529:2013#14.2.9"
std.norms.iec.enclosure_ip.gasket_compression_band(compression_ratio: Ratio, rating: IpRating) -> Bool per "IEC 60529:2013#13.4"
std.norms.iec.enclosure_ip.Iec60529EnclosureSpec(probe_dia_ip2x: Length, seal_comp_ip67: Ratio, immersion_ipx7: Length, immersion_time_ipx7: Time) per "IEC 60529:2013#4.1" [spec]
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
std.norms.iec.insulation.impulse_meets_category(rated_v_imp: Voltage, v_nominal: Voltage, ov_cat: OvervoltageCategory) -> Bool per "IEC 60664-1:2020#Table-F.1"
std.norms.iec.insulation.clearance_meets_iec_60664(clearance: Length, v_impulse: Voltage, pollution: PollutionDegree) -> Bool per "IEC 60664-1:2020#Table-F.2"
std.norms.iec.insulation.clearance_altitude_derated(clearance: Length, v_impulse: Voltage, pollution: PollutionDegree, altitude: Length) -> Bool per "IEC 60664-1:2020#Table-A.2"
std.norms.iec.insulation.basic_insulation_clearance(clearance: Length, v_impulse: Voltage, pollution: PollutionDegree, altitude: Length) -> Bool per "IEC 60664-1:2020#5.1.6"
std.norms.iec.insulation.reinforced_insulation_clearance_2x(clearance: Length, v_impulse: Voltage, pollution: PollutionDegree, altitude: Length) -> Bool per "IEC 60664-1:2020#5.1.6"
std.norms.iec.insulation.creepage_meets_iec_60664(creepage: Length, v_rms: Voltage, pollution: PollutionDegree, mat_group: MaterialGroup) -> Bool per "IEC 60664-1:2020#Table-F.5"
std.norms.iec.insulation.reinforced_insulation_creepage_2x(creepage: Length, v_rms: Voltage, pollution: PollutionDegree, mat_group: MaterialGroup) -> Bool per "IEC 60664-1:2020#5.2.4"
std.norms.iec.insulation.material_cti_valid(cti: Voltage, mat_group: MaterialGroup) -> Bool per "IEC 60664-1:2020#4.8.1.3"
std.norms.iec.insulation.Iec60664InsulationSpec(air_clearance: Length, alt_factor: Ratio, creepage_pd2: Length, reinforced_ratio: Ratio) per "IEC 60664-1:2020#5.1" [spec]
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
std.norms.iec.machine_safety.control_voltage_ac_limit(v_ctrl: Voltage) -> Bool per "IEC 60204-1:2016#9.1.1"
std.norms.iec.machine_safety.control_voltage_dc_limit(v_ctrl: Voltage) -> Bool per "IEC 60204-1:2016#9.1.1"
std.norms.iec.machine_safety.pe_bonding_continuity(r_pe: Resistance) -> Bool per "IEC 60204-1:2016#18.2.2"
std.norms.iec.machine_safety.insulation_resistance_min(r_ins: Resistance) -> Bool per "IEC 60204-1:2016#18.3"
std.norms.iec.machine_safety.pe_cross_section_ok(pe_area: Area, phase_area: Area) -> Bool per "IEC 60204-1:2016#5.2"
std.norms.iec.machine_safety.estop_category_valid(cat: StopCategory) -> Bool per "IEC 60204-1:2016#9.2.3.4.2"
std.norms.iec.machine_safety.sil_pfh_in_band(pfh: Frequency, sil: SilLevel) -> Bool per "IEC 61508-1:2010#Table-3"
std.norms.iec.machine_safety.sil3_pfh_bound(pfh: Frequency) -> Bool per "IEC 62061:2021#Table-3"
std.norms.iec.machine_safety.safe_touch_voltage(v_touch: Voltage, is_wet: Bool) -> Bool per "IEC 60204-1:2016#6.2"
std.norms.iec.machine_safety.IecMachineSafetySpec(control_v: Voltage, pe_resistance: Resistance, insulation_r: Resistance, pfh_sil3: Frequency) per "IEC 60204-1:2016#4.1" [spec]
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
std.norms.iec.power_motors.motor_meets_ie_efficiency(eff: Ratio, cls: MotorEfficiencyClass, poles: MotorPoleCount, p_rated: Power) -> Bool per "IEC 60034-30-1:2014#Table-6"
std.norms.iec.power_motors.motor_temp_rise_within_class(delta_t: Temp, cls: MotorInsulationClass) -> Bool per "IEC 60034-1:2022#Table-7"
std.norms.iec.power_motors.motor_hotspot_within_class(t_hotspot: Temp, cls: MotorInsulationClass) -> Bool per "IEC 60034-1:2022#Table-7"
std.norms.iec.power_motors.motor_rise_derated_ambient(delta_t: Temp, cls: MotorInsulationClass, t_ambient: Temp) -> Bool per "IEC 60034-1:2022#8.10"
std.norms.iec.power_motors.motor_service_factor_band(sf: Ratio) -> Bool per "IEC 60034-1:2022#5.2"
std.norms.iec.power_motors.motor_slip_operating_band(omega_sync: AngularVelocity, omega_rotor: AngularVelocity) -> Bool per "IEC 60034-1:2022#9.4"
std.norms.iec.power_motors.motor_torque_meets_load(t_load: Torque, p_mech: Power, omega_rotor: AngularVelocity) -> Bool per "IEC 60034-1:2022#9.3"
std.norms.iec.power_motors.motor_duty_s1_or_s6_continuous(duty: MotorDutyType) -> Bool per "IEC 60034-1:2022#4.2"
std.norms.iec.power_motors.mains_voltage_tolerance_iec_60038(v_actual: Voltage, sys: MainsNominalSystem) -> Bool per "IEC 60038:2009#Table-1"
std.norms.iec.power_motors.breaker_icu_clears_fault(i_cu: Current, i_sc_prospective: Current) -> Bool per "IEC 60947-2:2016#4.3.6.2"
std.norms.iec.power_motors.breaker_ics_meets_ratio(i_cs: Current, i_cu: Current, is_industrial_heavy: Bool) -> Bool per "IEC 60947-2:2016#4.3.6.3"
std.norms.iec.power_motors.breaker_magnetic_trip_band(i_trip: Current, curve: BreakerTripCurve, i_n: Current) -> Bool per "IEC 60947-2:2016#8.3.3.3"
std.norms.iec.power_motors.overload_trip_time_in_class(t_trip: Time, cls: OverloadTripClass) -> Bool per "IEC 60947-4-1:2018#Table-2"
std.norms.iec.power_motors.contactor_thermal_current_margin(i_th: Current, i_motor_flc: Current) -> Bool per "IEC 60947-4-1:2018#5.7.4"
std.norms.iec.power_motors.IecPowerMotorsSpec(ie3_7_5kw: Ratio, class_f_rise: Temp, mains_400v_min: Voltage, mains_400v_max: Voltage, class_10_trip: Time) per "IEC 60034-1:2022#4.1" [spec]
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
std.norms.iso.bearings.iso_281_roller_exponent_exact() -> Bool per "ISO 281:2007#5.2"
std.norms.iso.bearings.iso_281_ball_exponent_exact() -> Bool per "ISO 281:2007#5.2"
std.norms.iso.bearings.iso_76_min_static_safety(c0: Force, p0: Force) -> Bool per "ISO 76:2006#5"
std.norms.iso.bearings.iso_15_dn_within_limit(bore_d: Length, outer_d: Length, speed: AngularVelocity, lub: IsoLubrication, kind: IsoBearingType) -> Bool per "ISO 15:2017#4"
std.norms.iso.bearings.IsoBearingsSpec(dyn_c: Force, equiv_p: Force, speed: AngularVelocity, kind: IsoBearingType, min_life_h: Time, c0: Force, p0: Force, bore_d: Length, outer_d: Length, lub: IsoLubrication) per "ISO 281:2007#5.2" [spec]
std.norms.iso.bearings.iso_walther_viscosity_cst(temp: Temperature, nu_40_cst: Ratio, nu_100_cst: Ratio) -> Ratio
std.norms.iso.bearings.iso_281_nu1_cst(d_m: Length, speed: AngularVelocity) -> Ratio per "ISO 281:2007#6.3"
std.norms.iso.bearings.iso_281_a_iso(kind: IsoBearingType, kappa: Ratio, e_c: Ratio, c_u: Force, equiv_p: Force) -> Ratio per "ISO 281:2007#6.3"
std.norms.iso.bearings.BearingModifiedLifeResult(nu_1_cst: Ratio = 20, nu_cst: Ratio = 60, kappa: Ratio = 3.0, a1: Ratio = 1.0, a_iso: Ratio = 1.0, l10h: Time = 10000 h, l10mh: Time = 10000 h) [spec]
std.norms.iso.bearings.bearing_modified_life_hours(dyn_c: Force, c_u: Force, equiv_p: Force, speed: AngularVelocity, bore_d: Length, outer_d: Length, kind: IsoBearingType, e_c: Ratio, nu_cst: Ratio, reliability_pct: Ratio) -> BearingModifiedLifeResult per "ISO 281:2007#6.3"
std.norms.iso.din7190.din_7190_2017: NormStandard
std.norms.iso.din7190.InterferenceFitResult(interference_min: Length = 0 um, interference_max: Length = 30 um, p_min: Stress = 0 MPa, p_max: Stress = 50 MPa, hub_hoop_max: Stress = 100 MPa, press_force_min: Force = 0 kN, press_force_max: Force = 30 kN, friction_torque_min: Torque = 0 Nm, delta_t_heat: Temperature = 80 dK, t_heat: Temperature = 373.15 K) [spec]
std.norms.iso.din7190.interference_fit_din7190(d_nom: Length, d_outer: Length, engage_len: Length, hole_lo: Length, hole_hi: Length, shaft_lo: Length, shaft_hi: Length, mu: Ratio, e_mod: Stress, alpha_th_inv_k: Ratio, clear_margin: Length, t_amb: Temperature) -> InterferenceFitResult per "DIN 7190:2017#1-4"
std.norms.iso.din743.din_743_2012: NormStandard
std.norms.iso.din743.din_743_neuber_kf(k_t: Ratio, notch_r: Length, r_m: Stress) -> Ratio per "DIN 743:2012#2-5"
std.norms.iso.din743.din_743_size_k2(dia: Length) -> Ratio per "DIN 743:2012#2-6"
std.norms.iso.din743.din_743_surface_kf(rz: Length, r_m: Stress) -> Ratio per "DIN 743:2012#2-7"
std.norms.iso.din743.din_743_keyway_kf_b(r_m: Stress) -> Ratio per "DIN 743:2012#2-5"
std.norms.iso.din743.din_743_keyway_kf_t(r_m: Stress) -> Ratio per "DIN 743:2012#2-5"
std.norms.iso.din743.ShaftFatigueResult(k_f_b: Ratio = 1.65, k_f_t: Ratio = 1.30, k_2: Ratio = 0.88, k_f_sigma: Ratio = 0.91, k_f_tau: Ratio = 0.95, sigma_bwk: Stress = 152 MPa, tau_twk: Stress = 114 MPa, sigma_ba: Stress = 0 MPa, tau_m: Stress = 30 MPa, tau_a: Stress = 4.4 MPa, s_d: Ratio = 7.5) [spec]
std.norms.iso.din743.shaft_fatigue_din743(dia: Length, r_m: Stress, sigma_bw: Stress, tau_tw: Stress, k_f_b: Ratio, k_f_t: Ratio, rz: Length, m_b: Torque, t_mean: Torque, t_alt: Torque) -> ShaftFatigueResult per "DIN 743:2012#1-5"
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
std.norms.iso.drafting.iso_128_hierarchy_exact(grp: IsoLineGroup) -> Bool per "ISO 128-20:2022#5.2"
std.norms.iso.drafting.iso_216_a0_is_one_sqm() -> Bool per "ISO 216:2007#3"
std.norms.iso.drafting.iso_3098_type_b_ratio(h: IsoLetterHeight) -> Bool per "ISO 3098-2:2000#4"
std.norms.iso.drafting.IsoDraftingSpec(thick: Length, thin: Length, hatch_angle: Angle, char_h: Length) per "ISO 128-20:2022#5.2" [spec]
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
std.norms.iso.drives_springs.iso_606_pitch_ordered() -> Bool per "ISO 606:2015#Table-1"
std.norms.iso.drives_springs.iso_606_breaking_load_ordered() -> Bool per "ISO 606:2015#Table-1"
std.norms.iso.drives_springs.iso_606_roller_lt_pitch(size: IsoChainSize) -> Bool per "ISO 606:2015#Table-1"
std.norms.iso.drives_springs.iso_606_teeth_floor(teeth: Count) -> Bool per "ISO 606:2015#6"
std.norms.iso.drives_springs.iso_5296_pitch_ordered() -> Bool per "ISO 5296-1:2012#Table-1"
std.norms.iso.drives_springs.iso_4184_wrap_floor(wrap: Angle) -> Bool per "ISO 4184:1992#5"
std.norms.iso.drives_springs.IsoDrivesSpringsSpec(teeth: Count, pulley_dia: Length, omega: AngularVelocity, wrap: Angle, free_len: Length, work_defl: Length, solid_height: Length, min_clearance: Length) per "ISO 606:2015#6" [spec]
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
std.norms.iso.fasteners.iso_898_proof_below_yield(cls: IsoBoltClass) -> Bool per "ISO 898-1:2013#Table-3"
std.norms.iso.fasteners.iso_key_width_ge_height(shaft_d: Length) -> Bool per "ISO 2491:1974#4"
std.norms.iso.fasteners.IsoFastenersSpec(cls: IsoBoltClass, preload: Force, area_s: Area, proof: Stress, ft: Force, width: Length, key_len: Length, allow_shear: Pressure) per "ISO 898-1:2013#Table-3" [spec]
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
std.norms.iso.fits.iso_286_tol_unit_positive(nominal: Length) -> Bool per "ISO 286-1:2010#4.2.2"
std.norms.iso.fits.iso_2768_2_class_ordered(nominal: Length) -> Bool per "ISO 2768-2:1989#Table-1"
std.norms.iso.fits.IsoFitsSpec(nominal: Length) per "ISO 286-1:2010#4.2.2" [spec]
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
std.norms.iso.fluid_power.iso_4413_rod_slenderness(rod_dia: Length, rod_len: Length, cond: IsoRodEndCondition) -> Ratio
std.norms.iso.fluid_power.iso_4413_critical_slenderness(youngs: Stress, yield_s: Stress) -> Ratio
std.norms.iso.fluid_power.iso_4413_johnson_buckling_load(youngs: Stress, yield_s: Stress, rod_dia: Length, rod_len: Length, cond: IsoRodEndCondition) -> Force
std.norms.iso.fluid_power.iso_4413_johnson_buckling_safety(youngs: Stress, yield_s: Stress, rod_dia: Length, rod_len: Length, cond: IsoRodEndCondition, axial_load: Force) -> Ratio
std.norms.iso.fluid_power.iso_4413_johnson_buckling_ok(youngs: Stress, yield_s: Stress, rod_dia: Length, rod_len: Length, cond: IsoRodEndCondition, axial_load: Force) -> Bool
std.norms.iso.fluid_power.iso_4413_rankine_gordon_buckling_load(youngs: Stress, yield_s: Stress, rod_dia: Length, rod_len: Length, cond: IsoRodEndCondition) -> Force
std.norms.iso.fluid_power.iso_4413_rod_whipping_moment(density: Density, area: Area, omega: AngularVelocity, crank_r: Length, rod_len: Length) -> Torque
std.norms.iso.fluid_power.iso_4413_rod_whipping_stress_round(density: Density, rod_dia: Length, omega: AngularVelocity, crank_r: Length, rod_len: Length) -> Stress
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
std.norms.iso.fluid_power.iso_4413_velocities_ordered() -> Bool per "ISO 4413:2010#5.4"
std.norms.iso.fluid_power.iso_4413_pressures_ordered() -> Bool per "ISO 4413:2010#5.4"
std.norms.iso.fluid_power.iso_4413_buckling_sf_min(sf: Ratio) -> Bool per "ISO 4413:2010#5.4.5"
std.norms.iso.fluid_power.iso_4406_limits_descending(target: IsoCleanlinessTarget) -> Bool per "ISO 4406:2021#4"
std.norms.iso.fluid_power.iso_4413_bulk_modulus_positive(fluid: IsoFluidType) -> Bool per "ISO 4413:2010#5.4"
std.norms.iso.fluid_power.IsoFluidPowerSpec(flow: IsoFlowRate, inner_dia: Length, line: IsoLineKind, youngs: Stress, rod_dia: Length, stroke_len: Length, cond: IsoRodEndCondition, axial_load: Force, operating_p: Pressure, c4: Count, c6: Count, c14: Count, target: IsoCleanlinessTarget) per "ISO 4413:2010#5.4" [spec]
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
std.norms.iso.gdt.iso_1101_datum_required_for_position(datum_count: Count) -> Bool per "ISO 1101:2017#8.2.2"
std.norms.iso.gdt.iso_2692_bonus_non_negative(actual_size: Length, mmc_size: Length) -> Bool per "ISO 2692:2021#4.1"
std.norms.iso.gdt.iso_5459_full_frame_six_dof() -> Bool per "ISO 5459:2011#5.2"
std.norms.iso.gdt.iso_21920_ra_within_standard(ra: Length) -> Bool per "ISO 21920-1:2021#5.2"
std.norms.iso.gdt.IsoGdtSpec(tol: Length, ra: Length) per "ISO 1101:2017#8.2.2" [spec]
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
std.norms.iso.gears.iso_53_undercut_limit_spur(z: Count) -> Bool per "ISO 53-1:1998#4"
std.norms.iso.gears.iso_1328_grade_monotonic(m: Length, d: Length) -> Bool per "ISO 1328-1:2013#6"
std.norms.iso.gears.iso_6336_sh_min(sh: Ratio) -> Bool per "ISO 6336-2:2019#4.1"
std.norms.iso.gears.iso_6336_sf_min(sf: Ratio) -> Bool per "ISO 6336-3:2019#4.1"
std.norms.iso.gears.IsoGearsSpec(teeth: Count, helix: Angle, sh: Ratio, sf: Ratio) per "ISO 53-1:1998#4" [spec]
std.norms.iso.gears_6336.iso_6336_lewis_yf(z: Ratio) -> Ratio per "ISO 6336-3:2019#7.2"
std.norms.iso.gears_6336.iso_6336_lewis_ys(z: Ratio) -> Ratio per "ISO 6336-3:2019#7.3"
std.norms.iso.gears_6336.iso_6336_k_v(pitch_speed: Speed, grade: IsoGearGrade) -> Ratio per "ISO 6336-2:2019#6"
std.norms.iso.gears_6336.iso_6336_z_eps(eps_alpha: Ratio, eps_beta: Ratio) -> Ratio per "ISO 6336-2:2019#10"
std.norms.iso.gears_6336.iso_6336_k_fbeta(k_hbeta: Ratio, face_width: Length, module: Length) -> Ratio per "ISO 6336-3:2019#5"
std.norms.iso.gears_6336.iso_6336_eps_alpha(m_n: Length, z1: Count, z2: Count, beta: Angle, alpha_n: Angle) -> Ratio per "ISO 6336-2:2019#10"
std.norms.iso.gears_6336.GearContactResult(d1: Length = 100 mm, d2: Length = 200 mm, ft: Force = 1000 N, v: Speed = 1 m/s, eps_alpha: Ratio = 1.5, eps_beta: Ratio = 0.0, k_v: Ratio = 1.05, z_h: Ratio = 2.5, z_eps: Ratio = 0.9, z_beta: Ratio = 1.0, sigma_h0: Stress = 350 MPa, sigma_h: Stress = 450 MPa, sigma_hg1: Stress = 528 MPa, sigma_hg2: Stress = 508.8 MPa, s_h1: Ratio = 1.1, s_h2: Ratio = 1.05) [spec]
std.norms.iso.gears_6336.gear_pitting_stress(m_n: Length, z1: Count, z2: Count, b_eff: Length, beta: Angle, alpha_n: Angle, t1_mesh: Torque, n1: AngularVelocity, k_a: Ratio, k_gamma: Ratio, k_hbeta: Ratio, grade: IsoGearGrade, sigma_hlim_1: Stress, sigma_hlim_2: Stress, z_n: Ratio, z_lvr: Ratio) -> GearContactResult per "ISO 6336-2:2019#5"
std.norms.iso.gears_6336.GearBendingResult(k_fbeta: Ratio = 1.1, y_f1: Ratio = 2.4, y_s1: Ratio = 1.8, y_f2: Ratio = 2.1, y_s2: Ratio = 2.0, y_beta: Ratio = 1.0, sigma_f1: Stress = 150 MPa, sigma_f2: Stress = 145 MPa, sigma_fg1: Stress = 421.4 MPa, sigma_fg2: Stress = 401.8 MPa, s_f1: Ratio = 2.8, s_f2: Ratio = 2.7) [spec]
std.norms.iso.gears_6336.gear_bending_stress(m_n: Length, z1: Count, z2: Count, b_eff: Length, beta: Angle, t1_mesh: Torque, n1: AngularVelocity, k_a: Ratio, k_gamma: Ratio, k_hbeta: Ratio, grade: IsoGearGrade, sigma_flim_1: Stress, sigma_flim_2: Stress, y_st: Ratio, y_corr: Ratio) -> GearBendingResult per "ISO 6336-3:2019#5"
std.norms.iso.gears_6336.CylindricalStageRating(sigma_h: Stress = 495 MPa, s_h_min: Ratio = 1.03, sigma_f_max: Stress = 142 MPa, s_f_min: Ratio = 2.90, passes_pitting: Bool = true, passes_bending: Bool = true, passes: Bool = true) [spec]
std.norms.iso.gears_6336.rate_cylindrical_stage(m_n: Length, z1: Count, z2: Count, b_eff: Length, beta: Angle, alpha_n: Angle, t1_mesh: Torque, n1: AngularVelocity, k_a: Ratio, k_gamma: Ratio, k_hbeta: Ratio, grade: IsoGearGrade, sigma_hlim_1: Stress, sigma_hlim_2: Stress, sigma_flim_1: Stress, sigma_flim_2: Stress) -> CylindricalStageRating per "ISO 6336-2:2019#4.1"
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
std.norms.iso.iso.fit_in_iso_286_range(nominal: Length) -> Bool per "ISO 286-2:2010#Table-1"
std.norms.iso.iso.general_tol_positive(tol: Length) -> Bool per iso_2768_1_1989.clause("Table-1")
std.norms.iso.iso.drawing_line_group(width: Length) -> Bool per iso_128_30_2001.clause("4.2")
std.norms.iso.iso.iso_gdt_zone_tol(tol: Length) -> Bool per iso_1101_2017.clause("8.2.2")
std.norms.iso.iso.iso_8015_default_independency(principle: IsoPrinciple) -> Bool per iso_8015_2011.clause("5.1")
std.norms.iso.iso.iso_surface_roughness_ra(ra: Length) -> Bool per iso_21920_1_2021.clause("5.2")
std.norms.iso.iso.iso_surface_roughness_rz(rz: Length) -> Bool per iso_21920_1_2021.clause("5.3")
std.norms.iso.iso.IsoMechanicalSpec(nominal_dia: Length, general_tol: Length, line_width: Length) per "ISO 286-2:2010#4.1" [spec]
std.norms.iso.machine_safety.IsoPerfLevel {PLa, PLb, PLc, PLd, PLe}
std.norms.iso.machine_safety.IsoMttfdLevel {Low, Medium, High}
std.norms.iso.machine_safety.IsoDcLevel {None, Low, Medium, High}
std.norms.iso.machine_safety.IsoSrpsCategory {CatB, Cat1, Cat2, Cat3, Cat4}
std.norms.iso.machine_safety.IsoPfh = 1 / 1 h
std.norms.iso.machine_safety.iso_13849_1_2023: NormStandard
std.norms.iso.machine_safety.iso_13849_pfh_max(pl: IsoPerfLevel) -> IsoPfh
std.norms.iso.machine_safety.iso_13849_pfh_min(pl: IsoPerfLevel) -> IsoPfh
std.norms.iso.machine_safety.iso_13849_pl_satisfied(pfh: IsoPfh, required: IsoPerfLevel) -> Bool
std.norms.iso.machine_safety.iso_13849_mttfd_min_years(level: IsoMttfdLevel) -> Ratio
std.norms.iso.machine_safety.iso_13849_mttfd_max_years(level: IsoMttfdLevel) -> Ratio
std.norms.iso.machine_safety.iso_13849_mttfd_classify(years: Ratio) -> IsoMttfdLevel
std.norms.iso.machine_safety.iso_13849_mttfd_two_channel(m1_years: Ratio, m2_years: Ratio) -> Ratio
std.norms.iso.machine_safety.iso_13849_dc_ratio(level: IsoDcLevel) -> Ratio
std.norms.iso.machine_safety.iso_13849_dc_classify(dc_ratio: Ratio) -> IsoDcLevel
std.norms.iso.machine_safety.iso_13849_ccf_score_min() -> Count
std.norms.iso.machine_safety.iso_13849_ccf_ok(score: Count) -> Bool
std.norms.iso.machine_safety.iso_13849_cat_min_dc(cat: IsoSrpsCategory) -> IsoDcLevel
std.norms.iso.machine_safety.iso_13849_pl_rank(pl: IsoPerfLevel) -> Count
std.norms.iso.machine_safety.iso_13849_pfh_decreasing() -> Bool per "ISO 13849-1:2023#Table-2"
std.norms.iso.machine_safety.iso_13849_dc_ordered() -> Bool per "ISO 13849-1:2023#Table-6"
std.norms.iso.machine_safety.iso_13849_mttfd_ordered() -> Bool per "ISO 13849-1:2023#Table-4"
std.norms.iso.machine_safety.iso_13849_ccf_floor(score: Count) -> Bool per "ISO 13849-1:2023#Annex-F"
std.norms.iso.machine_safety.iso_13849_pl_band_ordered(pl: IsoPerfLevel) -> Bool per "ISO 13849-1:2023#Table-2"
std.norms.iso.machine_safety.IsoMachineSafetySpec(pfh: IsoPfh, required: IsoPerfLevel, ccf_score: Count) per "ISO 13849-1:2023#Table-2" [spec]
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
std.norms.iso.materials.iso_mat_uts_ge_yield(mat: IsoMaterial) -> Bool per "ISO 683-1:2018#Table-5"
std.norms.iso.materials.iso_mat_contact_gt_bending(mat: IsoMaterial) -> Bool per "ISO 683-1:2018#Table-5"
std.norms.iso.materials.IsoMaterialsSpec(mat: IsoMaterial, m: Ratio) per "ISO 683-1:2018#Table-5" [spec]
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
std.norms.iso.seals_o_rings.iso_3601_gland_fill_limit(cs_dia: Length, gland_depth: Length, gland_width: Length) -> Bool per "ISO 3601-2:2012#6.2"
std.norms.iso.seals_o_rings.iso_3601_stretch_limit(ring_id: Length, groove_dia: Length) -> Bool per "ISO 3601-2:2012#6.3"
std.norms.iso.seals_o_rings.iso_3601_cross_sections_ordered() -> Bool per "ISO 3601-1:2012#Table-1"
std.norms.iso.seals_o_rings.iso_6194_temp_band_ordered(mat: IsoSealElastomer) -> Bool per "ISO 6194-1:2007#5"
std.norms.iso.seals_o_rings.iso_6194_hardness_floor(hardness_hrc: Ratio) -> Bool per "ISO 6194-1:2007#6"
std.norms.iso.seals_o_rings.IsoSealsORingsSpec(cs_dia: Length, gland_depth: Length, duty: IsoORingDuty, gland_width: Length, ring_id: Length, groove_dia: Length, hardness_hrc: Ratio, ra: Length) per "ISO 3601-2:2012#6.1" [spec]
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
std.norms.iso.shafts_splines.iso_4156_diameters_ordered(module: Length, teeth: Count, pa: IsoSplinePressureAngle) -> Bool per "ISO 4156-2:2021#6"
std.norms.iso.shafts_splines.iso_14_diameters_ordered(size: IsoStraightSplineSize) -> Bool per "ISO 14:1982#Table-1"
std.norms.iso.shafts_splines.iso_21940_grades_ordered() -> Bool per "ISO 21940-11:2016#Table-1"
std.norms.iso.shafts_splines.iso_4156_module_bounds(module: Length) -> Bool per "ISO 4156-1:2021#4"
std.norms.iso.shafts_splines.IsoShaftsSplinesSpec(module: Length, actual_e: Length, grade: IsoBalanceGrade, omega: AngularVelocity, yield_stress: Stress, vm_stress: Stress) per "ISO 4156-1:2021#4" [spec]
std.norms.iso.thermal.iso_tr_14179_2_2001: NormStandard
std.norms.iso.thermal.dowson_higginson_1966: NormStandard
std.norms.iso.thermal.iso_14179_housing_area(length: Length, width: Length, height: Length, rib_factor: Ratio) -> Area per "ISO/TR 14179-2:2001#6"
std.norms.iso.thermal.iso_14179_temp_rise(p_loss: Power, a_eff: Area, k_t: HeatTransferCoeff) -> Temperature per "ISO/TR 14179-2:2001#6"
std.norms.iso.thermal.iso_14179_oil_temp(t_amb: Temperature, p_loss: Power, a_eff: Area, k_t: HeatTransferCoeff) -> Temperature per "ISO/TR 14179-2:2001#6"
std.norms.iso.thermal.ThermalBalanceResult(p_loss: Power = 676 W, a_eff: Area = 0.773 m^2, k_t: HeatTransferCoeff = 16 W/m^2/K, t_amb: Temperature = 25 degC, delta_t: Temperature = 54.6 dK, t_oil: Temperature = 79.6 degC, nu_oil_cst: Ratio = 36.1, under_limit: Bool = true) [spec]
std.norms.iso.thermal.iso_14179_thermal_balance(p_loss: Power, a_eff: Area, k_t: HeatTransferCoeff, t_amb: Temperature, t_limit: Temperature, nu_40_cst: Ratio, nu_100_cst: Ratio) -> ThermalBalanceResult per "ISO/TR 14179-2:2001#6"
std.norms.iso.thermal.EhlFilmResult(eta_0: Viscosity = 0.032 Pa*s, r_eq: Length = 8 mm, u_roll: Speed = 1.45 m/s, w_n_n_per_mm: Ratio = 53.2, h_min: Length = 0.30 um, rq_comb: Length = 1.41 um, lambda_ratio: Ratio = 0.21) [spec]
std.norms.iso.thermal.dowson_higginson_ehl(d1: Length, d2: Length, n1: AngularVelocity, b_eff: Length, ft: Force, beta: Angle, alpha_n: Angle, t_oil: Temperature, nu_40_cst: Ratio, nu_100_cst: Ratio, rho: Density, alpha_pv_inv_pa: Ratio, e_prime: Stress, ra_flank: Length) -> EhlFilmResult per "Dowson-Higginson EHL:1966#eq1"
std.norms.iso.vdi2230.vdi_2230_1_2015: NormStandard
std.norms.iso.vdi2230.BoltGroupResult(f_m: Force = 50 kN, f_group: Force = 400 kN, m_a: Torque = 135 Nm) [spec]
std.norms.iso.vdi2230.vdi_2230_bolt_group(count: Count, d_nom: Length, pitch: Length, area_s: Area, r_p02: Stress, util_ratio: Ratio, mu_g: Ratio, mu_k: Ratio) -> BoltGroupResult per "VDI 2230-1:2015#5.4"
std.norms.iso.vdi2230.FlangeJointResult(f_m_1: Force = 51.5 kN, m_a_1: Torque = 137.5 Nm, f_m_2: Force = 37.8 kN, m_a_2: Torque = 86.5 Nm, total_clamp: Force = 563.2 kN, mean_pressure: Stress = 16.8 MPa, bearing_sf: Ratio = 10.7, passes: Bool = true) [spec]
std.norms.iso.vdi2230.flange_joint_vdi2230(count_1: Count, d_1: Length, p_1: Length, a_s1: Area, count_2: Count, d_2: Length, p_2: Length, a_s2: Area, r_p02: Stress, util_ratio: Ratio, mu_g: Ratio, mu_k: Ratio, flange_area: Area, allow_bearing: Stress) -> FlangeJointResult per "VDI 2230-1:2015#5.4"
std.norms.iso.welds_joints.IsoWeldQuality {LevelB, LevelC, LevelD}
std.norms.iso.welds_joints.IsoJointSurface {AsRolled, Machined, DrySteel, OiledSteel, Galvanized}
std.norms.iso.welds_joints.IsoWasherSize {WM4, WM5, WM6, WM8, WM10, WM12, WM16, WM20, WM24, WM30}
std.norms.iso.welds_joints.iso_5817_2023: NormStandard
std.norms.iso.welds_joints.iso_2553_2019: NormStandard
std.norms.iso.welds_joints.iso_16047_2005: NormStandard
std.norms.iso.welds_joints.iso_7089_2000: NormStandard
std.norms.iso.welds_joints.en_1993_1_8_2005: NormStandard
std.norms.iso.welds_joints.iiw_2259_15: NormStandard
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
std.norms.iso.welds_joints.iso_5817_undercut_ordered(t: Length) -> Bool per "ISO 5817:2023#Table-1"
std.norms.iso.welds_joints.iso_5817_misalignment_ordered(t: Length) -> Bool per "ISO 5817:2023#Table-1"
std.norms.iso.welds_joints.iso_5817_porosity_ordered() -> Bool per "ISO 5817:2023#Table-1"
std.norms.iso.welds_joints.iso_16047_clamp_margin_floor(clamp_force: Force, ext_force: Force) -> Bool per "ISO 16047:2005#7"
std.norms.iso.welds_joints.iso_7089_geometry_ordered(size: IsoWasherSize) -> Bool per "ISO 7089:2000#Table-1"
std.norms.iso.welds_joints.IsoWeldsJointsSpec(level: IsoWeldQuality, thickness: Length, undercut: Length, sigma_perp: Stress, tau_perp: Stress, tau_par: Stress, allow_stress: Stress, clamp_force: Force, ext_force: Force, preload: Force, size: IsoWasherSize, allow_bearing: Pressure) per "ISO 5817:2023#Table-1" [spec]
std.norms.iso.welds_joints.iiw_carbon_equivalent(c_pct: Ratio, mn_pct: Ratio, cr_pct: Ratio, mo_pct: Ratio, v_pct: Ratio, ni_pct: Ratio, cu_pct: Ratio) -> Ratio per "IIW:1967#CEV"
std.norms.iso.welds_joints.weld_preheat_required(cev: Ratio) -> Bool per "IIW:1967#CEV"
std.norms.iso.welds_joints.eurocode3_fillet_weld_util(sigma_perp: Stress, tau_perp: Stress, tau_par: Stress, f_u: Stress, beta_w: Ratio, gamma_m2: Ratio) -> Ratio per "EN 1993-1-8:2005#4.5.3.2"
std.norms.iso.welds_joints.iiw_fat_life_cycles(fat_mpa: Ratio, delta_sigma_mpa: Ratio) -> Ratio per "IIW-2259-15#3.2"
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
std.norms.tcvn.bridges.tcvn_2244_lossless_iso_286(lossless_flag: Bool) -> Bool per "TCVN 2244:1999#1"
std.norms.tcvn.bridges.tcvn_13700_lossless_iso_10218(lossless_flag: Bool) -> Bool per "TCVN 13700:2023#1"
std.norms.tcvn.bridges.tcvn_7583_delta_required(delta_flag: Bool) -> Bool per "TCVN 7583-1:2006#1"
std.norms.tcvn.bridges.tcvn_7284_lossless_iso_3098(lossless_flag: Bool) -> Bool per "TCVN 7284-0:2003#1"
std.norms.tcvn.bridges.tcvn_2261_lossless_iso_2491(lossless_flag: Bool) -> Bool per "TCVN 2261:1977#1"
std.norms.tcvn.bridges.qcvn_09_lossless_iec_61000(lossless_flag: Bool) -> Bool per "QCVN 09:2019-BKHCN#1"
std.norms.tcvn.bridges.TcvnInternationalBridgeSpec(iso286_lossless: Bool, iso10218_lossless: Bool, iso128_lossless: Bool, iso3098_lossless: Bool, iso2491_lossless: Bool, iec61000_lossless: Bool) per "TCVN 2244:1999#1" [spec]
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
std.norms.tcvn.cranes_conveyors.tcvn_4244_drum_ratio_ok(drum_d: Length, rope_d: Length, group: TcvnCraneDutyGroup) -> Bool per tcvn_4244_2005.clause("5.2.3")
std.norms.tcvn.cranes_conveyors.tcvn_4244_sheave_ratio_ok(sheave_d: Length, rope_d: Length, group: TcvnCraneDutyGroup) -> Bool per tcvn_4244_2005.clause("5.2.4")
std.norms.tcvn.cranes_conveyors.tcvn_4244_dynamic_factor_ok(phi: Ratio, group: TcvnCraneDutyGroup) -> Bool per tcvn_4244_2005.clause("4.1.2")
std.norms.tcvn.cranes_conveyors.tcvn_4244_brake_sf_ok(sf: Ratio, group: TcvnCraneDutyGroup, hazard: TcvnLoadHazardClass) -> Bool per tcvn_4244_2005.clause("5.4.1")
std.norms.tcvn.cranes_conveyors.qcvn_07_wheel_hertz_ok(wheel_load: Force, modulus_e: Stress, eff_width: Length, wheel_radius: Length, group: TcvnCraneDutyGroup) -> Bool per "QCVN 07:2012-BLDTBXH#2.1"
std.norms.tcvn.cranes_conveyors.qcvn_07_static_proof_ok(test_load: Force, rated_load: Force) -> Bool per "QCVN 07:2012-BLDTBXH#3.2"
std.norms.tcvn.cranes_conveyors.qcvn_07_dynamic_proof_ok(test_load: Force, rated_load: Force) -> Bool per "QCVN 07:2012-BLDTBXH#3.3"
std.norms.tcvn.cranes_conveyors.qcvn_07_belt_tension_ok(tight_t: Force, breaking_t: Force, belt: TcvnBeltConstruction) -> Bool per "QCVN 07:2012-BLDTBXH#4.1"
std.norms.tcvn.cranes_conveyors.qcvn_07_belt_wrap_ok(tight_t: Force, slack_t: Force, friction_mu: Ratio, wrap_angle: Angle) -> Bool per "QCVN 07:2012-BLDTBXH#4.2"
std.norms.tcvn.cranes_conveyors.TcvnCranesAndConveyorsSpec(drum_ratio: Ratio, sheave_ratio: Ratio, brake_sf: Ratio, hertz_stress: Pressure, static_proof: Ratio, belt_sf: Ratio) per "QCVN 07:2012-BLDTBXH#2.1" [spec]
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
std.norms.tcvn.drafting_3821.tcvn_title_block_frame_exact(width: Length, height: Length) -> Bool per "TCVN 3821:2008#4.1"
std.norms.tcvn.drafting_3821.tcvn_binding_margins_valid(left: Length, top: Length, right: Length, bottom: Length) -> Bool per "TCVN 3821:2008#3.2"
std.norms.tcvn.drafting_3821.tcvn_callout_shelf_dot_only(style: TcvnCalloutStyle, shelf_height: Length, lattice_pitch: Length) -> Bool per "TCVN 3821:2008#5.3"
std.norms.tcvn.drafting_3821.tcvn_dim_spacing_valid(first_offset: Length, row_step: Length) -> Bool per "TCVN 7583-1:2006#7.2"
std.norms.tcvn.drafting_3821.tcvn_line_weight_hierarchy(frame_w: Length, outline_w: Length, thin_w: Length) -> Bool per "TCVN 7583-1:2006#4.2"
std.norms.tcvn.drafting_3821.tcvn_projection_first_angle(proj: TcvnProjectionMethod) -> Bool per "TCVN 7583-1:2006#5.1"
std.norms.tcvn.drafting_3821.tcvn_decimal_comma_enforced(sep: TcvnDecimalSep) -> Bool per "TCVN 3821:2008#6.1"
std.norms.tcvn.drafting_3821.tcvn_letter_height_min(height: Length) -> Bool per "TCVN 7284-0:2003#4.1"
std.norms.tcvn.drafting_3821.tcvn_2261_keyway_clearance_sum(key_h: Length, t1: Length, t2: Length) -> Bool per "TCVN 2261:1977#Table-1"
std.norms.tcvn.drafting_3821.Tcvn3821DraftingSpec(title_w: Length, title_h: Length, left_margin: Length, shelf_h: Length, dim_step: Length, outline_w: Length) per "TCVN 3821:2008#4.1" [spec]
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
std.norms.tcvn.electrical_qcvn.tcvn_7447_earth_loop_ok(r_earth: Resistance, scheme: TcvnEarthingScheme) -> Bool per tcvn_7447_4_41_2010.clause("411.4")
std.norms.tcvn.electrical_qcvn.tcvn_9385_lightning_earth_ok(r_lightning: Resistance, explosive_zone: Bool) -> Bool per tcvn_9385_2012.clause("5.4.2")
std.norms.tcvn.electrical_qcvn.tcvn_7447_cable_ampacity_ok(load_i: Current, base_ampacity: Current, ambient: Temp, ins: TcvnCableInsulation, metal: TcvnConductorMetal, grouping_k: Ratio) -> Bool per tcvn_7447_5_52_2010.clause("523.1")
std.norms.tcvn.electrical_qcvn.tcvn_7447_voltage_drop_ok(drop_ratio: Ratio, is_power_circuit: Bool) -> Bool per tcvn_7447_5_52_2010.clause("525")
std.norms.tcvn.electrical_qcvn.qcvn_12_ip_rating_ok(solid_digit: Count, liquid_digit: Count, env: TcvnWorkshopEnv) -> Bool per "QCVN 12:2011-BXD#2.3"
std.norms.tcvn.electrical_qcvn.qcvn_12_humid_touch_voltage_ok(u_touch: Voltage) -> Bool per "QCVN 12:2011-BXD#2.4"
std.norms.tcvn.electrical_qcvn.qcvn_12_overload_setting_ok(i_set: Current, motor_flc: Current) -> Bool per "QCVN 12:2011-BXD#2.6"
std.norms.tcvn.electrical_qcvn.qcvn_12_magnetic_trip_ok(i_mag: Current, motor_flc: Current) -> Bool per "QCVN 12:2011-BXD#2.6"
std.norms.tcvn.electrical_qcvn.qcvn_12_breaking_capacity_ok(i_cu: Current, fault_current: Current, coord: TcvnStarterCoordType) -> Bool per "QCVN 12:2011-BXD#2.6"
std.norms.tcvn.electrical_qcvn.TcvnElectricalTropicalSpec(earth_tns_ohm: Resistance, earth_tt_ohm: Resistance, lightning_ohm: Resistance, derating_40c_pvc: Ratio, workshop_ip_solid: Ratio, workshop_ip_liquid: Ratio, touch_voltage: Voltage) per "QCVN 12:2011-BXD#2.3" [spec]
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
std.norms.tcvn.qcvn_safety.qcvn_01_hydro_factor_cap(factor: Ratio) -> Bool per "QCVN 01:2008-BLDTBXH#4.3"
std.norms.tcvn.qcvn_safety.qcvn_01_wire_rope_sf_cap(sf: Ratio) -> Bool per "QCVN 01:2008-BLDTBXH#6.2"
std.norms.tcvn.qcvn_safety.qcvn_04_insulation_ok(r_ins: Resistance, cls: QcvnElecProtectionClass) -> Bool per "QCVN 04:2009-BKHCN#2.1"
std.norms.tcvn.qcvn_safety.qcvn_04_leakage_ok(i_leak: Current, cls: QcvnElecProtectionClass) -> Bool per "QCVN 04:2009-BKHCN#2.2"
std.norms.tcvn.qcvn_safety.qcvn_04_earth_bond_ok(r_earth: Resistance) -> Bool per "QCVN 04:2009-BKHCN#2.3"
std.norms.tcvn.qcvn_safety.qcvn_09_emc_margin_ok(measured_db: Ratio, limit_db: Ratio, env: QcvnEmcEnvironment) -> Bool per "QCVN 09:2019-BKHCN#2.2"
std.norms.tcvn.qcvn_safety.qcvn_noise_cap_ok(level_dba: Ratio, shift_hours: Time) -> Bool per "QCVN 24:2016-BYT#2.1"
std.norms.tcvn.qcvn_safety.qcvn_vibration_hand_arm_ok(a_rms: Accel) -> Bool per "QCVN 27:2016-BYT#2.1"
std.norms.tcvn.qcvn_safety.qcvn_vibration_whole_body_ok(a_rms: Accel) -> Bool per "QCVN 27:2016-BYT#2.2"
std.norms.tcvn.qcvn_safety.qcvn_guard_clearance_ok(distance: Length, band: QcvnGuardApertureBand) -> Bool per "TCVN 6720:2000#4.2"
std.norms.tcvn.qcvn_safety.QcvnMandatorySafetySpec(hydro_factor: Ratio, wire_rope_sf: Ratio, earth_bond_ohm: Resistance, emc_margin_db: Ratio, noise_dba: Ratio, guard_dist: Length) per "QCVN 01:2008-BLDTBXH#4.3" [spec]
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
std.norms.tcvn.steel_5575.tcvn_5575_drift_cap(drift: Ratio) -> Bool per "TCVN 5575:2012#Table-31"
std.norms.tcvn.steel_5575.tcvn_5575_fillet_leg_bounds(leg_h: Length) -> Bool per "TCVN 5575:2012#14.1.7"
std.norms.tcvn.steel_5575.tcvn_5575_weld_length_min(length_w: Length, leg_h: Length) -> Bool per "TCVN 5575:2012#14.1.8"
std.norms.tcvn.steel_5575.tcvn_5575_member_slenderness_ok(lambda_val: Ratio, cls: Tcvn5575MemberClass) -> Bool per "TCVN 5575:2012#Table-25"
std.norms.tcvn.steel_5575.tcvn_cast_iron_compressive_ok(sigma_c: Stress, grade: TcvnCastIronGrade) -> Bool per "TCVN 1659:1975#Table-1"
std.norms.tcvn.steel_5575.tcvn_gear_hb_band_ok(hb: Ratio) -> Bool per "TCVN 1766:1975#4.2"
std.norms.tcvn.steel_5575.tcvn_gear_hrc_band_ok(hrc: Ratio) -> Bool per "TCVN 1766:1975#4.3"
std.norms.tcvn.steel_5575.Tcvn5575WeldAndGearSpec(drift_ratio: Ratio, fillet_leg: Length, hb_hardness: Ratio, hrc_hardness: Ratio) per "TCVN 5575:2012#14.1.16" [spec]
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
std.norms.tcvn.tcvn.tcvn_column_slenderness(lambda_val: Ratio) -> Bool per tcvn_5575_2012.clause("7.4.1")
std.norms.tcvn.tcvn.tcvn_brace_slenderness(lambda_val: Ratio) -> Bool per tcvn_5575_2012.clause("7.4.2")
std.norms.tcvn.tcvn.tcvn_inter_story_drift(drift_ratio: Ratio) -> Bool per "TCVN 5575:2012#Table-31"
std.norms.tcvn.tcvn.tcvn_tolerance_range(nominal: Length) -> Bool per tcvn_2244_1999.clause("5.1")
std.norms.tcvn.tcvn.tcvn_drawing_sheet_line(width: Length) -> Bool per tcvn_7583_1_2006.clause("3.1")
std.norms.tcvn.tcvn.en_1993_gamma_m0_min(gamma_m0: Ratio) -> Bool per en_1993_1_1_2005.clause("6.1")
std.norms.tcvn.tcvn.TcvnSteelFrameSpec(slenderness: Ratio, drift_ratio: Ratio, line_width: Length) per "TCVN 5575:2012#7.4.1" [spec]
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
std.norms.tcvn.welds_castings.tcvn_1691_fillet_leg_range(leg_h: Length, t_min: Length, t_max: Length) -> Bool per tcvn_1691_1975.clause("3.2")
std.norms.tcvn.welds_castings.tcvn_1691_overlap_ok(overlap: Length, t_min: Length) -> Bool per tcvn_1691_1975.clause("4.1")
std.norms.tcvn.welds_castings.tcvn_1691_butt_gap_ok(gap: Length, t_plate: Length) -> Bool per tcvn_1691_1975.clause("2.4")
std.norms.tcvn.welds_castings.tcvn_5053_undercut_ok(depth: Length, t_plate: Length, cls: TcvnWeldAcceptClass) -> Bool per tcvn_5053_1990.clause("3.1")
std.norms.tcvn.welds_castings.tcvn_5053_porosity_ok(porosity_ratio: Ratio, cls: TcvnWeldAcceptClass) -> Bool per tcvn_5053_1990.clause("3.3")
std.norms.tcvn.welds_castings.tcvn_5053_cap_height_ok(cap_h: Length, cls: TcvnWeldAcceptClass) -> Bool per tcvn_5053_1990.clause("3.4")
std.norms.tcvn.welds_castings.tcvn_6700_ndt_ratio_ok(coverage: Ratio, cls: TcvnWeldAcceptClass) -> Bool per tcvn_6700_1_2000.clause("5.1")
std.norms.tcvn.welds_castings.tcvn_1656_pattern_allowance_ok(pattern_dim: Length, nominal: Length, alloy: TcvnCastAlloy) -> Bool per tcvn_1656_1975.clause("2.1")
std.norms.tcvn.welds_castings.tcvn_3859_wall_thickness_ok(wall_t: Length, span: Length, alloy: TcvnCastAlloy) -> Bool per tcvn_3859_1984.clause("4.2")
std.norms.tcvn.welds_castings.tcvn_1656_draft_angle_ok(draft: Angle, wall_height: Length, surface: TcvnDraftSurface) -> Bool per tcvn_1656_1975.clause("3.1")
std.norms.tcvn.welds_castings.TcvnWeldsAndCastingsSpec(fillet_leg: Length, overlap_len: Length, undercut_depth: Length, porosity_ratio: Ratio, cast_wall: Length, draft_angle: Angle) per tcvn_1691_1975.clause("3.2") [spec]
std.paper.drafting.Line(name: Text, colour: Count, width: Length, dash: List<Length> = []) [spec]
std.paper.drafting.Standard(code: Text, projection: Text, decimal: Text, general: Text, margins: List<Length>, hatch: List<Length>, text: Length, arrow: Length, pitch: Length, font: Text, lean: Angle, outline: Line, hidden: Line, centre: Line, thin: Line, hatching: Line, size: Line, letters: Line, frame: Line) [spec]
std.paper.drafting.Drafting
std.paper.drafting.drafting() -> Standard
std.paper.drafting.Iso: Drafting
std.paper.drafting.Tcvn: Drafting
std.paper.drafting.Asme: Drafting
std.paper.sheet.Cad(sheet: Text = "", scale: Ratio = 1, standard: Text = "", language: Text = "en", projection: Text = "", units: Text = "", views: List<Text> = [], turn: List<Text> = [], aux: List<Aux> = [], details: List<Detail> = [], sheets: List<SheetOf> = [], style: Style = Style {}, margins: Margins = Margins {}, zones: Bool = false, picture: Bool = false, numbers: Text = "", parts: Parts = Parts {}, title: Title = Title {}, corner: List<Text> = [], heading: Text = "", tables: List<Table> = [], tolerance_table: Text = "", iso2768: Text = "", notes: List<Text> = [], requirements: Bool = true, general: Text = "", roughness: Text = "", finish: Text = "", edges: List<Length> = [], accuracy: Text = "", heat: Bool = false, kind: Text = "", whole: Bool = false, hatch: Bool = true, hidden: Bool = false, phantom: Bool = true, thru: Bool = false, teeth: Bool = true, thread: Thread = Thread {}, slant: Angle = 0 deg, knurl: Text = "", throat: Length = 0 mm, hex: Length = 0 mm, hex_both: Bool = false, cast: Text = "", mend: Bool = true, circles: List<Length> = [], lines: List<Etch> = [], dims: List<Dim> = [], limits: Bool = false, marks: List<Mark> = [], shafts: Bool = true, tolerances: Tolerances = Tolerances {}, section_path: List<List<Length>> = [], sections: List<Cut> = [], half: Text = "", short: List<List<Length>> = [], short_in: List<Text> = [], open: List<Open> = [], medium: List<Medium> = [], ring: Text = "", rolling: Text = "", slope: Angle = 0 deg, carries: Text = "", split: Bool = false) [spec]
std.paper.sheet.Margins(left: Length = 10 mm, top: Length = 10 mm, right: Length = 10 mm, bottom: Length = 10 mm) [spec]
std.paper.sheet.Aux(of: Text = "", whole: Bool = false, moved: Bool = false) [spec]
std.paper.sheet.Thread(size: Text = "", pitch: Length = 0 mm) [spec]
std.paper.sheet.Tolerances<Limits>(d: Limits = [], length: Limits = [], width: Limits = [], height: Limits = []) [spec]
std.paper.sheet.Style(comma: Bool = false, hatch: List<Length> = [], pitch: Length = 0 mm) [spec]
std.paper.sheet.Parts(title: Text = "", order: Text = "", columns: List<Column> = [], row: Length = 0 mm, text: Length = 0 mm, continue: Bool = true) [spec]
std.paper.sheet.Column(head: Text = "", show: Text = "", width: Length = 0 mm, align: Text = "") [spec]
std.paper.sheet.Title(project: Text = "", name: Text = "", number: Text = "", drawn: Text = "", guided: Text = "", checked: Text = "", approved: Text = "", organisation: Text = "", quantity: Count = 1, page: Count = 1, pages: Count = 1) [spec]
std.paper.sheet.Etch(outline: List<List<Length>> = [], open: Bool = false, thin: Bool = false) [spec]
std.paper.sheet.Table(place: Text, title: Text = "", widths: List<Length> = [], row: Length = 7 mm, rows: List<Row> = []) [spec]
std.paper.sheet.Row<Cell>(name: Text, sign: Text = "", value: Cell = "") [spec]
std.paper.sheet.Dim<Limits>(diameter: Text = "", kind: Text = "", label: Text = "", tolerance: Limits = [], form: Text = "", side: Text = "", view: Text = "") [spec]
std.paper.sheet.Mark(datum: Text = "", tolerance: Text = "", value: Length = 0 mm, to: Text = "", ra: Ratio = 0, rz: Ratio = 0, machined: Bool = false, face: Text = "", faces: List<Text> = [], side: Text = "", view: Text = "") [spec]
std.paper.sheet.Cut(of: Text, around: Text = "", scale: Ratio = 0) [spec]
std.paper.sheet.Detail(of: Text, view: Text, r: Length, scale: Ratio = 1, boundary: Text = "") [spec]
std.paper.sheet.Open(of: Text = "", mode: Text = "", view: Text = "", half: Text = "", span: Ratio = 0.5, pad: Length = 2 mm, at: Length = 0 mm, r: Length = 0 mm, margin: Length = 0 mm, slice: List<Text> = [], outline: List<List<Length>> = [], exclude: List<Text> = []) [spec]
std.paper.sheet.Medium(kind: Text = "", mode: Text = "", low: Length = 0 mm, high: Length = 0 mm, views: List<Text> = []) [spec]
std.paper.sheet.SheetOf(of: Text, accuracy: Text = "") [spec]
std.paper.sheet.Split(split: List<Text> = []) [spec]
std.paper.Paper(size: Text = "", standard: Text = "", language: Text = "en", scale: Ratio = 1, title: List<List<Text>> = [], views: List<View> = [], marks: List<Mark> = [], tables: List<Table> = [], notes: List<Text> = []) [spec]
std.paper.View(of: Text = "", from: Text = "", cut: List<Text> = [], scale: Ratio = 0, paper: Text = "", at: Length = 0 mm, r: Length = 0 mm, outline: List<List<Length>> = [], whole: List<Text> = []) [spec]
std.paper.Mark(of: Text = "", face: Text = "", faces: List<Text> = [], datum: Text = "", tolerance: Text = "", value: Length = 0 mm, to: Text = "", ra: Ratio = 0, rz: Ratio = 0, machined: Bool = false, sizes: List<Text> = [], diameter: Text = "", form: Text = "", medium: Text = "", low: Length = 0 mm, high: Length = 0 mm, view: Text = "", side: Text = "") [spec]
std.paper.Table(place: Text, title: Text = "", widths: List<Length> = [], row: Length = 7 mm, rows: List<List<Text>> = []) [spec]
std.sim.Sim(supports: List<Text> = [], bearings: List<Text> = [], loads: List<Load> = []) [spec]
std.sim.Load(on: Text = "", force: List<Force> = [], pressure: Pressure = 0 MPa, torque: Torque = 0 Nm) [spec]
