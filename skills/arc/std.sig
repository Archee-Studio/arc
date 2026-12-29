# arc-dev gen-sig std (842 symbols) @generated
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
std.math.elec.ohms_power(voltage: Voltage, resistance: Resistance) -> Power
std.math.elec.buck_duty_cycle(v_out: Voltage, v_in: Voltage) -> Ratio
std.math.elec.inductor_ripple_current(v_in: Voltage, duty: Ratio, inductance: Inductance, freq: Frequency) -> Current
std.math.elec.power_non_negative(v: Voltage in 0 V..48 V, r: Resistance in 1 Ohm..100 kOhm)
std.math.fluid.reynolds_number(density: Density, velocity: Velocity, char_len: Length, dyn_viscosity: Viscosity) -> Ratio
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
std.mcad.shape.block(length: Length, width: Length, height: Length, round: Length = 0 mm, corners: List<Text> = [], start_round: Length = 0 mm, end_round: Length = 0 mm, start_chamfer: Length = 0 mm, end_chamfer: Length = 0 mm, cad: Cad = Cad {}) requires length > 0 mm && width > 0 mm && height > 0 mm, "a block needs a size"
std.mcad.shape.extrude(outline: Outline, length: Length, start_round: Length = 0 mm, end_round: Length = 0 mm, start_chamfer: Length = 0 mm, end_chamfer: Length = 0 mm, view: Text = "", cad: Cad = Cad {}) requires length > 0 mm, "an extrusion needs a length"
std.mcad.shape.revolve(outline: Outline, view: Text = "", cad: Cad = Cad {})
std.mcad.shape.fillet(r: Length, edges: List<Text>) requires r > 0 mm, "a fillet needs a radius"
std.mcad.shape.Teeth(section: Outline = [], count: Count = 0, twist: Angle = 0 deg)
std.mcad.shape.Arc(at: List<Length> = [], r: Length = 0 mm, from: List<Length> = [], to: List<Length> = [], hollow: Bool = false, round: Length = 0 mm)
std.mcad.shape.involute(module: Length, teeth: Count, shift: Ratio = 0, helix: Angle = 0 deg) requires module > 0 mm && teeth >= 6, "an involute tooth needs a module and at least six teeth"
std.mcad.tolerance.ToleranceBand(nominal: Length, plus: Length = 0.1 mm, minus: Length = 0.1 mm)
std.mcad.tolerance.worst_case_margin(nominal_gap: Length, total_half_tol: Length) -> Length
std.mcad.tolerance.rss_half_band_2(t1: Length, t2: Length) -> Length
std.mcad.tolerance.rss_half_band_3(t1: Length, t2: Length, t3: Length) -> Length
std.mcad.tolerance.min_clearance(hole_min: Length, shaft_max: Length) -> Length
std.mcad.tolerance.max_clearance(hole_max: Length, shaft_min: Length) -> Length
std.paper.sheet.Cad(sheet: Text = "", scale: Ratio = 1, standard: Text = "", language: Text = "en", views: List<Text> = [], details: List<Detail> = [], sheets: List<SheetOf> = [], style: Style = Style {}, title: Title = Title {}, tables: List<Table> = [], notes: List<Text> = [], requirements: Bool = true, general: Text = "", roughness: Text = "", accuracy: Text = "", heat: Bool = false, kind: Text = "", whole: Bool = false, hatch: Bool = true, hidden: Bool = false, teeth: Bool = true, thread: Thread = Thread {}, slant: Angle = 0 deg, knurl: Text = "", throat: Length = 0 mm, hex: Length = 0 mm, hex_both: Bool = false, cast: Bool = false, mend: Bool = true, circles: List<Length> = [], dims: List<Dim> = [], limits: Bool = false, marks: List<Mark> = [], shafts: Bool = true, tolerances: Tolerances = Tolerances {}, open: List<Open> = [], medium: List<Medium> = [], ring: Text = "", rolling: Text = "", slope: Angle = 0 deg, carries: Text = "", split: Bool = false)
std.paper.sheet.Thread(size: Text = "", pitch: Length = 0 mm)
std.paper.sheet.Tolerances(d: List<Length> = [], length: List<Length> = [], width: List<Length> = [], height: List<Length> = [])
std.paper.sheet.Style(comma: Bool = false, hatch: List<Length> = [], pitch: Length = 0 mm)
std.paper.sheet.Title(project: Text = "", name: Text = "", number: Text = "", drawn: Text = "", guided: Text = "", organisation: Text = "", quantity: Count = 1, page: Count = 1, pages: Count = 1)
std.paper.sheet.Table(place: Text, title: Text = "", widths: List<Length> = [], row: Length = 7 mm, rows: List<Row> = [])
std.paper.sheet.Row(name: Text, sign: Text = "", value: Text = "")
std.paper.sheet.Dim(diameter: Text = "", kind: Text = "", form: Text = "", side: Text = "", view: Text = "")
std.paper.sheet.Mark(datum: Text = "", tolerance: Text = "", value: Length = 0 mm, to: Text = "", ra: Ratio = 0, machined: Bool = false, face: Text = "", faces: List<Text> = [], side: Text = "", view: Text = "")
std.paper.sheet.Detail(of: Text, view: Text, r: Length, scale: Ratio = 1, boundary: Text = "")
std.paper.sheet.Open(of: Text = "", mode: Text = "", view: Text = "", at: List<Length> = [], slice: List<Text> = [], outline: List<List<Length>> = [], exclude: List<Text> = [])
std.paper.sheet.Medium(of: Text = "", kind: Text = "", mode: Text = "", low: Length = 0 mm, high: Length = 0 mm, views: List<Text> = [])
std.paper.sheet.SheetOf(of: Text, accuracy: Text = "")
std.paper.sheet.Split(split: List<Text> = [])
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
