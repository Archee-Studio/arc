# arc-dev gen-sig pkg (1553 symbols) @generated
# query: rg -i 'WORD' skills/arc/pkg.sig
pkg.iso.bearings.IsoBearingType {Ball, Roller}
pkg.iso.bearings.IsoLubrication {Grease, OilBath, OilMist}
pkg.iso.bearings.iso_281_2007: NormStandard
pkg.iso.bearings.iso_76_2006: NormStandard
pkg.iso.bearings.iso_15_2017: NormStandard
pkg.iso.bearings.iso_281_life_exponent(kind: IsoBearingType) -> Ratio
pkg.iso.bearings.iso_281_equiv_dynamic_load(fr: Force, fa: Force, x_fac: Ratio, y_fac: Ratio) -> Force
pkg.iso.bearings.iso_281_l10_mrev(dyn_c: Force, equiv_p: Force, kind: IsoBearingType) -> Ratio
pkg.iso.bearings.iso_281_l10h_hours(dyn_c: Force, equiv_p: Force, speed: AngularVelocity, kind: IsoBearingType) -> Time
pkg.iso.bearings.iso_281_reliability_a1(reliability_pct: Ratio) -> Ratio
pkg.iso.bearings.iso_281_adjusted_l10(l10_mrev: Ratio, a1: Ratio, a_iso: Ratio) -> Ratio
pkg.iso.bearings.iso_76_equiv_static_load(fr: Force, fa: Force, x0: Ratio, y0: Ratio) -> Force
pkg.iso.bearings.iso_76_static_safety(c0: Force, p0: Force) -> Ratio
pkg.iso.bearings.iso_76_static_ok(s0: Ratio, shock_or_smooth: Bool) -> Bool
pkg.iso.bearings.iso_15_mean_dia(bore_d: Length, outer_d: Length) -> Length
pkg.iso.bearings.iso_15_dn_factor(bore_d: Length, outer_d: Length, speed: AngularVelocity) -> Ratio
pkg.iso.bearings.iso_15_dn_limit(lub: IsoLubrication, kind: IsoBearingType) -> Ratio
pkg.iso.bearings.iso_15_boundary_valid(bore_d: Length, outer_d: Length, width_b: Length) -> Bool
pkg.iso.bearings.iso_281_roller_exponent_exact() per "ISO 281:2007#5.2"
pkg.iso.bearings.iso_281_ball_exponent_exact() per "ISO 281:2007#5.2"
pkg.iso.bearings.iso_76_min_static_safety(c0: Force, p0: Force) per "ISO 76:2006#5"
pkg.iso.bearings.iso_15_dn_within_limit(bore_d: Length, outer_d: Length, speed: AngularVelocity, lub: IsoLubrication, kind: IsoBearingType) per "ISO 15:2017#4"
pkg.iso.bearings.roller_outlives_ball_when_c_exceeds_p(dyn_c: Force in 50 kN..200 kN, equiv_p: Force in 5 kN..30 kN) per "ISO 281:2007#5.2"
pkg.iso.bearings.l10h_positive_over_range(c: Force in 20 kN..150 kN, p: Force in 2 kN..20 kN, w: AngularVelocity in 100 rpm..3600 rpm) per "ISO 281:2007#5.2"
pkg.iso.bearings.static_equiv_at_least_radial(fr: Force in 1 kN..100 kN, fa: Force in 0 kN..50 kN) per "ISO 76:2006#4.2"
pkg.iso.bearings.IsoBearingsSpec per "ISO 281:2007#5.2"
pkg.iso.drafting.IsoSheetSize {A0, A1, A2, A3, A4}
pkg.iso.drafting.IsoScale {Enlarge50_1, Enlarge20_1, Enlarge10_1, Enlarge5_1, Enlarge2_1, Full1_1, Reduce1_2, Reduce1_5, Reduce1_10, Reduce1_20, Reduce1_50, Reduce1_100}
pkg.iso.drafting.IsoLineGroup {Group0_25, Group0_35, Group0_50, Group0_70, Group1_00, Group1_40, Group2_00}
pkg.iso.drafting.IsoLetterHeight {Height2_5, Height3_5, Height5_0, Height7_0, Height10_0}
pkg.iso.drafting.iso_216_2007: NormStandard
pkg.iso.drafting.iso_5455_1979: NormStandard
pkg.iso.drafting.iso_128_20_2022: NormStandard
pkg.iso.drafting.iso_128_50_2001: NormStandard
pkg.iso.drafting.iso_3098_2_2000: NormStandard
pkg.iso.drafting.iso_129_1_2018: NormStandard
pkg.iso.drafting.iso_216_width(size: IsoSheetSize) -> Length
pkg.iso.drafting.iso_216_height(size: IsoSheetSize) -> Length
pkg.iso.drafting.iso_216_area(size: IsoSheetSize) -> Area
pkg.iso.drafting.iso_216_filing_margin(size: IsoSheetSize) -> Length
pkg.iso.drafting.iso_216_border_margin(size: IsoSheetSize) -> Length
pkg.iso.drafting.iso_5455_scale_factor(scale: IsoScale) -> Ratio
pkg.iso.drafting.iso_5455_is_enlargement(scale: IsoScale) -> Bool
pkg.iso.drafting.iso_5455_is_reduction(scale: IsoScale) -> Bool
pkg.iso.drafting.iso_128_thick_width(grp: IsoLineGroup) -> Length
pkg.iso.drafting.iso_128_thin_width(grp: IsoLineGroup) -> Length
pkg.iso.drafting.iso_128_line_ratio_ok(thick: Length, thin: Length) -> Bool
pkg.iso.drafting.iso_128_hatch_angle_ok(angle: Angle) -> Bool
pkg.iso.drafting.iso_3098_letter_height(h: IsoLetterHeight) -> Length
pkg.iso.drafting.iso_3098_stroke_width(h: IsoLetterHeight) -> Length
pkg.iso.drafting.iso_3098_baseline_spacing(h: IsoLetterHeight) -> Length
pkg.iso.drafting.iso_129_first_dim_gap(char_h: Length) -> Length
pkg.iso.drafting.iso_129_parallel_dim_gap(char_h: Length) -> Length
pkg.iso.drafting.iso_129_extension_overhang(thick_line: Length) -> Length
pkg.iso.drafting.iso_128_hierarchy_exact(grp: IsoLineGroup) per "ISO 128-20:2022#5.2"
pkg.iso.drafting.iso_216_a0_is_one_sqm() per "ISO 216:2007#3"
pkg.iso.drafting.iso_3098_type_b_ratio(h: IsoLetterHeight) per "ISO 3098-2:2000#4"
pkg.iso.drafting.first_dim_gap_exceeds_parallel(char_h: Length in 2.5 mm..10 mm) per "ISO 129-1:2018#6.2"
pkg.iso.drafting.sheet_area_halves_per_step() per "ISO 216:2007#3"
pkg.iso.drafting.IsoDraftingSpec per "ISO 128-20:2022#5.2"
pkg.iso.drives_springs.IsoChainSize {Chain06B, Chain08B, Chain10B, Chain12B, Chain16B, Chain20B, Chain24B}
pkg.iso.drives_springs.IsoSyncBeltPitch {MXL, XL, L, H, XH, XXH}
pkg.iso.drives_springs.IsoSpringEnd {Plain, PlainGround, Closed, ClosedGround}
pkg.iso.drives_springs.IsoSpringRate = 1 N / 1 mm
pkg.iso.drives_springs.iso_606_2015: NormStandard
pkg.iso.drives_springs.iso_4184_1992: NormStandard
pkg.iso.drives_springs.iso_5296_1_2012: NormStandard
pkg.iso.drives_springs.iso_2162_1_1993: NormStandard
pkg.iso.drives_springs.iso_26909_2009: NormStandard
pkg.iso.drives_springs.iso_606_pitch(size: IsoChainSize) -> Length
pkg.iso.drives_springs.iso_606_roller_dia(size: IsoChainSize) -> Length
pkg.iso.drives_springs.iso_606_inner_width(size: IsoChainSize) -> Length
pkg.iso.drives_springs.iso_606_breaking_load(size: IsoChainSize) -> Force
pkg.iso.drives_springs.iso_606_min_sprocket_teeth() -> Count
pkg.iso.drives_springs.iso_606_sprocket_pitch_dia(size: IsoChainSize, teeth: Count) -> Length
pkg.iso.drives_springs.iso_606_chain_speed(size: IsoChainSize, teeth: Count, omega: AngularVelocity) -> Velocity
pkg.iso.drives_springs.iso_606_working_load(power: Power, speed: Velocity) -> Force
pkg.iso.drives_springs.iso_606_static_safety(size: IsoChainSize, working_load: Force) -> Ratio
pkg.iso.drives_springs.iso_606_sprocket_teeth_ok(teeth: Count) -> Bool
pkg.iso.drives_springs.iso_4184_max_belt_velocity() -> Velocity
pkg.iso.drives_springs.iso_4184_min_wrap_angle() -> Angle
pkg.iso.drives_springs.iso_4184_belt_velocity(pulley_dia: Length, omega: AngularVelocity) -> Velocity
pkg.iso.drives_springs.iso_4184_belt_speed_ok(pulley_dia: Length, omega: AngularVelocity) -> Bool
pkg.iso.drives_springs.iso_4184_wrap_angle_small(large_dia: Length, small_dia: Length, center_dist: Length) -> Angle
pkg.iso.drives_springs.iso_4184_wrap_angle_ok(wrap: Angle) -> Bool
pkg.iso.drives_springs.iso_4184_capstan_ratio(mu: Ratio, wrap_angle: Angle) -> Ratio
pkg.iso.drives_springs.iso_4184_tight_tension(ft: Force, mu: Ratio, wrap_angle: Angle) -> Force
pkg.iso.drives_springs.iso_5296_pitch_mm(code: IsoSyncBeltPitch) -> Length
pkg.iso.drives_springs.iso_5296_pulley_pitch_dia(code: IsoSyncBeltPitch, teeth: Count) -> Length
pkg.iso.drives_springs.iso_5296_belt_velocity_ok(code: IsoSyncBeltPitch, teeth: Count, omega: AngularVelocity) -> Bool
pkg.iso.drives_springs.iso_2162_spring_index(mean_dia: Length, wire_dia: Length) -> Ratio
pkg.iso.drives_springs.iso_2162_spring_rate(shear_mod: Stress, wire_dia: Length, mean_dia: Length, active_coils: Ratio) -> IsoSpringRate
pkg.iso.drives_springs.iso_2162_wahl_factor(spring_index: Ratio) -> Ratio
pkg.iso.drives_springs.iso_2162_shear_stress(load: Force, mean_dia: Length, wire_dia: Length) -> Stress
pkg.iso.drives_springs.iso_2162_deflection(load: Force, rate: IsoSpringRate) -> Length
pkg.iso.drives_springs.iso_2162_solid_height(wire_dia: Length, total_coils: Ratio, end_style: IsoSpringEnd) -> Length
pkg.iso.drives_springs.iso_2162_solid_clearance_ok(free_len: Length, work_defl: Length, solid_height: Length, min_clearance: Length) -> Bool
pkg.iso.drives_springs.iso_606_pitch_ordered() per "ISO 606:2015#Table-1"
pkg.iso.drives_springs.iso_606_breaking_load_ordered() per "ISO 606:2015#Table-1"
pkg.iso.drives_springs.iso_606_roller_lt_pitch(size: IsoChainSize) per "ISO 606:2015#Table-1"
pkg.iso.drives_springs.iso_606_teeth_floor(teeth: Count) per "ISO 606:2015#6"
pkg.iso.drives_springs.iso_5296_pitch_ordered() per "ISO 5296-1:2012#Table-1"
pkg.iso.drives_springs.iso_4184_wrap_floor(wrap: Angle) per "ISO 4184:1992#5"
pkg.iso.drives_springs.wahl_always_above_unity(c: Ratio in 4.0..16.0) per "ISO 26909:2009#4"
pkg.iso.drives_springs.spring_rate_grows_with_wire_dia(d: Length in 1.5 mm..6 mm) per "ISO 2162-1:1993#5"
pkg.iso.drives_springs.capstan_ratio_exceeds_unity(mu: Ratio in 0.2..0.5, wrap: Angle in 120 deg..200 deg) per "ISO 4184:1992#5"
pkg.iso.drives_springs.belt_tight_exceeds_tangential(ft: Force in 100 N..5000 N) per "ISO 4184:1992#5"
pkg.iso.drives_springs.IsoDrivesSpringsSpec per "ISO 606:2015#6"
pkg.iso.fasteners.IsoThreadSize {M2, M2_5, M3, M4, M5, M6, M8, M10, M12, M16, M20, M24, M30, M36}
pkg.iso.fasteners.IsoBoltClass {Class4_6, Class5_8, Class8_8, Class10_9, Class12_9}
pkg.iso.fasteners.iso_261_1998: NormStandard
pkg.iso.fasteners.iso_262_1998: NormStandard
pkg.iso.fasteners.iso_898_1_2013: NormStandard
pkg.iso.fasteners.iso_2491_1974: NormStandard
pkg.iso.fasteners.iso_262_nominal_dia(size: IsoThreadSize) -> Length
pkg.iso.fasteners.iso_262_coarse_pitch(size: IsoThreadSize) -> Length
pkg.iso.fasteners.iso_261_pitch_dia(nominal_d: Length, pitch: Length) -> Length
pkg.iso.fasteners.iso_261_minor_dia(nominal_d: Length, pitch: Length) -> Length
pkg.iso.fasteners.iso_898_tensile_stress_area(nominal_d: Length, pitch: Length) -> Area
pkg.iso.fasteners.iso_898_uts(cls: IsoBoltClass) -> Stress
pkg.iso.fasteners.iso_898_yield_stress(cls: IsoBoltClass) -> Stress
pkg.iso.fasteners.iso_898_proof_stress(cls: IsoBoltClass) -> Stress
pkg.iso.fasteners.iso_898_preload_force(size: IsoThreadSize, cls: IsoBoltClass, util_ratio: Ratio) -> Force
pkg.iso.fasteners.iso_898_tightening_torque(nut_factor_k: Ratio, preload: Force, nominal_d: Length) -> Torque
pkg.iso.fasteners.iso_898_utilization(preload: Force, area_s: Area, proof_stress: Stress) -> Ratio
pkg.iso.fasteners.iso_key_width(shaft_d: Length) -> Length
pkg.iso.fasteners.iso_key_height(shaft_d: Length) -> Length
pkg.iso.fasteners.iso_key_hub_depth(shaft_d: Length) -> Length
pkg.iso.fasteners.iso_key_tangential_force(torque: Torque, shaft_d: Length) -> Force
pkg.iso.fasteners.iso_key_shear_stress(ft: Force, width: Length, key_len: Length) -> Stress
pkg.iso.fasteners.iso_key_bearing_stress(ft: Force, hub_depth: Length, key_len: Length) -> Stress
pkg.iso.fasteners.iso_898_proof_below_yield(cls: IsoBoltClass) per "ISO 898-1:2013#Table-3"
pkg.iso.fasteners.iso_key_width_ge_height(shaft_d: Length) per "ISO 2491:1974#4"
pkg.iso.fasteners.preload_scales_with_utilization(size: IsoThreadSize, cls: IsoBoltClass) per "ISO 898-1:2013#9.1"
pkg.iso.fasteners.tightening_torque_positive(k: Ratio in 0.12..0.28, fp: Force in 1 kN..150 kN, d: Length in 4 mm..36 mm) per "ISO 898-1:2013#9.1"
pkg.iso.fasteners.key_bearing_exceeds_shear_when_narrow(ft: Force in 1 kN..60 kN, shaft_d: Length in 20 mm..90 mm, len: Length in 20 mm..140 mm) per "ISO 2491:1974#4"
pkg.iso.fasteners.IsoFastenersSpec per "ISO 898-1:2013#Table-3"
pkg.iso.fits.IsoItGrade {IT5, IT6, IT7, IT8, IT9, IT10, IT11, IT12, IT13, IT14, IT15, IT16}
pkg.iso.fits.IsoHoleFit {HoleH7, HoleH8, HoleH14}
pkg.iso.fits.IsoShaftFit {ShaftF7, ShaftG6, ShaftH6, ShaftH14, ShaftJs6, ShaftK6, ShaftM6, ShaftP6}
pkg.iso.fits.IsoGeomTolClass {ClassH, ClassK, ClassL}
pkg.iso.fits.IsoTolKind {Linear, ExternalRadius, Angular}
pkg.iso.fits.IsoGeneralLinearClass {FineF, MediumM, CoarseC, VeryCoarseV}
pkg.iso.fits.iso_286_1_2010: NormStandard
pkg.iso.fits.iso_2768_2_1989: NormStandard
pkg.iso.fits.iso_286_geom_mean_dia(nominal: Length) -> Length
pkg.iso.fits.iso_286_tol_unit_um(nominal: Length) -> Length
pkg.iso.fits.iso_286_it_multiplier(grade: IsoItGrade) -> Ratio
pkg.iso.fits.iso_286_it_value(nominal: Length, grade: IsoItGrade) -> Length
pkg.iso.fits.iso_hole_upper_dev(nominal: Length, hole: IsoHoleFit) -> Length
pkg.iso.fits.iso_hole_lower_dev(nominal: Length, hole: IsoHoleFit) -> Length
pkg.iso.fits.iso_shaft_upper_dev(nominal: Length, shaft: IsoShaftFit) -> Length
pkg.iso.fits.iso_shaft_lower_dev(nominal: Length, shaft: IsoShaftFit) -> Length
pkg.iso.fits.iso_fit_min_clearance(nominal: Length, hole: IsoHoleFit, shaft: IsoShaftFit) -> Length
pkg.iso.fits.iso_fit_max_clearance(nominal: Length, hole: IsoHoleFit, shaft: IsoShaftFit) -> Length
pkg.iso.fits.iso_fit_is_clearance(nominal: Length, hole: IsoHoleFit, shaft: IsoShaftFit) -> Bool
pkg.iso.fits.iso_fit_is_interference(nominal: Length, hole: IsoHoleFit, shaft: IsoShaftFit) -> Bool
pkg.iso.fits.iso_fit_is_transition(nominal: Length, hole: IsoHoleFit, shaft: IsoShaftFit) -> Bool
pkg.iso.fits.iso_fit_classify(nominal: Length, hole: IsoHoleFit, shaft: IsoShaftFit) -> FitCategory
pkg.iso.fits.iso_2768_linear_tol(nominal: Length, cls: IsoGeneralLinearClass) -> Length
pkg.iso.fits.iso_2768_2_flatness_tol(nominal: Length, cls: IsoGeomTolClass) -> Length
pkg.iso.fits.iso_2768_2_perp_tol(shorter_side: Length, cls: IsoGeomTolClass) -> Length
pkg.iso.fits.iso_286_tol_unit_positive(nominal: Length) per "ISO 286-1:2010#4.2.2"
pkg.iso.fits.iso_2768_2_class_ordered(nominal: Length) per "ISO 2768-2:1989#Table-1"
pkg.iso.fits.h7_g6_always_clearance(d: Length in 1 mm..120 mm) per "ISO 286-2:2010#Table-1"
pkg.iso.fits.h7_f7_always_clearance(d: Length in 1 mm..120 mm) per "ISO 286-2:2010#Table-1"
pkg.iso.fits.h7_h6_always_clearance(d: Length in 1 mm..120 mm) per "ISO 286-2:2010#Table-1"
pkg.iso.fits.it_multiplier_monotonic(d: Length in 1 mm..500 mm) per "ISO 286-1:2010#Table-2"
pkg.iso.fits.iso_2768_linear_ordered(d: Length in 1 mm..2000 mm) per "ISO 2768-1:1989#Table-1"
pkg.iso.fits.IsoFitsSpec per "ISO 286-1:2010#4.2.2"
pkg.iso.fluid_power.IsoHydPressureSeries {Pn6_3, Pn10, Pn16, Pn25, Pn31_5, Pn40}
pkg.iso.fluid_power.IsoLineKind {Suction, Return, Pressure}
pkg.iso.fluid_power.IsoRodEndCondition {FixedFixed, FixedPinned, PinnedPinned, FixedFree}
pkg.iso.fluid_power.IsoFluidType {MineralOil, WaterGlycol, SyntheticEster, HighWaterBase}
pkg.iso.fluid_power.IsoCleanlinessTarget {ServoValve, ProportionalValve, PistonPump, GearPump, GeneralSystem}
pkg.iso.fluid_power.IsoFlowRate = 1 m^3 / 1 s
pkg.iso.fluid_power.iso_4413_2010: NormStandard
pkg.iso.fluid_power.iso_4414_2010: NormStandard
pkg.iso.fluid_power.iso_4406_2021: NormStandard
pkg.iso.fluid_power.iso_4413_nominal_pressure(series: IsoHydPressureSeries) -> Pressure
pkg.iso.fluid_power.iso_4413_max_line_velocity(line: IsoLineKind) -> Velocity
pkg.iso.fluid_power.iso_4413_line_velocity(flow: IsoFlowRate, inner_dia: Length) -> Velocity
pkg.iso.fluid_power.iso_4413_line_velocity_ok(flow: IsoFlowRate, inner_dia: Length, line: IsoLineKind) -> Bool
pkg.iso.fluid_power.iso_4413_min_line_dia(flow: IsoFlowRate, line: IsoLineKind) -> Length
pkg.iso.fluid_power.iso_4413_bore_area(bore_dia: Length) -> Area
pkg.iso.fluid_power.iso_4413_annulus_area(bore_dia: Length, rod_dia: Length) -> Area
pkg.iso.fluid_power.iso_4413_cylinder_push_force(pressure: Pressure, bore_dia: Length, mech_eff: Ratio) -> Force
pkg.iso.fluid_power.iso_4413_cylinder_pull_force(pressure: Pressure, bore_dia: Length, rod_dia: Length, mech_eff: Ratio) -> Force
pkg.iso.fluid_power.iso_4413_rod_second_moment(rod_dia: Length) -> SecondMomentArea
pkg.iso.fluid_power.iso_4413_buckling_k_factor(cond: IsoRodEndCondition) -> Ratio
pkg.iso.fluid_power.iso_4413_euler_buckling_load(youngs: Stress, rod_dia: Length, stroke_len: Length, cond: IsoRodEndCondition) -> Force
pkg.iso.fluid_power.iso_4413_buckling_safety(youngs: Stress, rod_dia: Length, stroke_len: Length, cond: IsoRodEndCondition, axial_load: Force) -> Ratio
pkg.iso.fluid_power.iso_4413_min_buckling_sf() -> Ratio
pkg.iso.fluid_power.iso_4413_buckling_ok(youngs: Stress, rod_dia: Length, stroke_len: Length, cond: IsoRodEndCondition, axial_load: Force) -> Bool
pkg.iso.fluid_power.iso_4413_bulk_modulus(fluid: IsoFluidType) -> Stress
pkg.iso.fluid_power.iso_4413_fluid_compression(volume: Volume, delta_p: Pressure, bulk_modulus: Stress) -> Volume
pkg.iso.fluid_power.iso_4413_hydraulic_power(pressure: Pressure, flow: IsoFlowRate) -> Power
pkg.iso.fluid_power.iso_4413_relief_pressure_cap(nominal_p: Pressure) -> Pressure
pkg.iso.fluid_power.iso_4414_max_operating_pressure() -> Pressure
pkg.iso.fluid_power.iso_4414_burst_pressure_min(design_p: Pressure) -> Pressure
pkg.iso.fluid_power.iso_4414_pneumatic_force(pressure: Pressure, bore_dia: Length, eff: Ratio) -> Force
pkg.iso.fluid_power.iso_4414_pressure_ok(operating_p: Pressure) -> Bool
pkg.iso.fluid_power.iso_4406_limit_4um(target: IsoCleanlinessTarget) -> Count
pkg.iso.fluid_power.iso_4406_limit_6um(target: IsoCleanlinessTarget) -> Count
pkg.iso.fluid_power.iso_4406_limit_14um(target: IsoCleanlinessTarget) -> Count
pkg.iso.fluid_power.iso_4406_cleanliness_ok(c4: Count, c6: Count, c14: Count, target: IsoCleanlinessTarget) -> Bool
pkg.iso.fluid_power.iso_4413_velocities_ordered() per "ISO 4413:2010#5.4"
pkg.iso.fluid_power.iso_4413_pressures_ordered() per "ISO 4413:2010#5.4"
pkg.iso.fluid_power.iso_4413_buckling_sf_min(sf: Ratio) per "ISO 4413:2010#5.4.5"
pkg.iso.fluid_power.iso_4406_limits_descending(target: IsoCleanlinessTarget) per "ISO 4406:2021#4"
pkg.iso.fluid_power.iso_4413_bulk_modulus_positive(fluid: IsoFluidType) per "ISO 4413:2010#5.4"
pkg.iso.fluid_power.push_exceeds_pull(p: Pressure in 5 MPa..30 MPa) per "ISO 4413:2010#5.4.5"
pkg.iso.fluid_power.longer_stroke_lowers_buckling(stroke: Length in 200 mm..1500 mm) per "ISO 4413:2010#5.4.5"
pkg.iso.fluid_power.pneumatic_burst_above_design(p: Pressure in 0.2 MPa..1.0 MPa) per "ISO 4414:2010#5.4"
pkg.iso.fluid_power.relief_cap_above_nominal(p: Pressure in 6.3 MPa..40 MPa) per "ISO 4413:2010#5.4.3"
pkg.iso.fluid_power.IsoFluidPowerSpec per "ISO 4413:2010#5.4"
pkg.iso.gdt.GdtCategory {Form, Orientation, Location, Runout}
pkg.iso.gdt.IsoSurfaceGrade {N1, N2, N3, N4, N5, N6, N7, N8, N9, N10, N11, N12}
pkg.iso.gdt.IsoMachiningProcess {Lapping, Honing, Grinding, Reaming, FineTurning, Milling, Sawing, SandCasting}
pkg.iso.gdt.iso_2692_2021: NormStandard
pkg.iso.gdt.iso_5459_2011: NormStandard
pkg.iso.gdt.iso_1101_category(kind: GdtCharacteristic) -> GdtCategory
pkg.iso.gdt.iso_1101_requires_datum(kind: GdtCharacteristic) -> Bool
pkg.iso.gdt.iso_1101_zone_valid(tol: Length) -> Bool
pkg.iso.gdt.iso_2692_mmc_bonus_hole(actual_size: Length, mmc_size: Length) -> Length
pkg.iso.gdt.iso_2692_mmc_bonus_shaft(actual_size: Length, mmc_size: Length) -> Length
pkg.iso.gdt.iso_2692_lmc_bonus_hole(actual_size: Length, lmc_size: Length) -> Length
pkg.iso.gdt.iso_2692_lmc_bonus_shaft(actual_size: Length, lmc_size: Length) -> Length
pkg.iso.gdt.iso_2692_effective_tol(base_tol: Length, bonus: Length) -> Length
pkg.iso.gdt.iso_2692_virtual_condition_hole(mmc_size: Length, geom_tol: Length, mod_kind: MaterialMod) -> Length
pkg.iso.gdt.iso_2692_virtual_condition_shaft(mmc_size: Length, geom_tol: Length, mod_kind: MaterialMod) -> Length
pkg.iso.gdt.iso_5459_datum_count_ok(kind: GdtCharacteristic, datum_count: Count) -> Bool
pkg.iso.gdt.iso_5459_datum_order_ok(primary_id: Count, secondary_id: Count, tertiary_id: Count) -> Bool
pkg.iso.gdt.iso_5459_dof_locked(axis: DatumAxis) -> Count
pkg.iso.gdt.iso_21920_ra_grade_max(grade: IsoSurfaceGrade) -> Length
pkg.iso.gdt.iso_21920_rz_from_ra_min(ra: Length) -> Length
pkg.iso.gdt.iso_21920_rz_from_ra_typ(ra: Length) -> Length
pkg.iso.gdt.iso_21920_rz_from_ra_max(ra: Length) -> Length
pkg.iso.gdt.iso_21920_process_ra_min(proc: IsoMachiningProcess) -> Length
pkg.iso.gdt.iso_21920_process_ra_max(proc: IsoMachiningProcess) -> Length
pkg.iso.gdt.iso_21920_process_capable(proc: IsoMachiningProcess, target_ra: Length) -> Bool
pkg.iso.gdt.iso_1101_datum_required_for_position(datum_count: Count) per "ISO 1101:2017#8.2.2"
pkg.iso.gdt.iso_2692_bonus_non_negative(actual_size: Length, mmc_size: Length) per "ISO 2692:2021#4.1"
pkg.iso.gdt.iso_5459_full_frame_six_dof() per "ISO 5459:2011#5.2"
pkg.iso.gdt.iso_21920_ra_within_standard(ra: Length) per "ISO 21920-1:2021#5.2"
pkg.iso.gdt.mmc_effective_tol_grows(base_tol: Length in 0.01 mm..1.0 mm, actual: Length in 20 mm..21 mm) per "ISO 2692:2021#4.2"
pkg.iso.gdt.virtual_condition_hole_smaller_at_mmc(mmc: Length in 10 mm..100 mm, tol: Length in 0.01 mm..0.5 mm) per "ISO 2692:2021#4.3"
pkg.iso.gdt.rz_band_ordered(ra: Length in 0.05 um..25 um) per "ISO 21920-1:2021#5.3"
pkg.iso.gdt.IsoGdtSpec per "ISO 1101:2017#8.2.2"
pkg.iso.gears.IsoGearGrade {Grade4, Grade5, Grade6, Grade7, Grade8, Grade9, Grade10}
pkg.iso.gears.iso_53_1_1998: NormStandard
pkg.iso.gears.iso_1328_1_2013: NormStandard
pkg.iso.gears.iso_6336_2_2019: NormStandard
pkg.iso.gears.iso_6336_3_2019: NormStandard
pkg.iso.gears.iso_14521_2010: NormStandard
pkg.iso.gears.iso_53_pressure_angle() -> Angle
pkg.iso.gears.iso_53_addendum(module: Length) -> Length
pkg.iso.gears.iso_53_dedendum(module: Length) -> Length
pkg.iso.gears.iso_53_bottom_clearance(module: Length) -> Length
pkg.iso.gears.iso_53_min_teeth_undercut(helix: Angle) -> Ratio
pkg.iso.gears.iso_53_pitch_dia(module: Length, teeth: Count, helix: Angle) -> Length
pkg.iso.gears.iso_53_center_distance(module: Length, z1: Count, z2: Count, helix: Angle) -> Length
pkg.iso.gears.iso_1328_grade_factor(grade: IsoGearGrade) -> Ratio
pkg.iso.gears.iso_1328_single_pitch_tol(module: Length, pitch_dia: Length, grade: IsoGearGrade) -> Length
pkg.iso.gears.iso_1328_profile_total_tol(module: Length, pitch_dia: Length, grade: IsoGearGrade) -> Length
pkg.iso.gears.iso_1328_helix_total_tol(face_width: Length, pitch_dia: Length, grade: IsoGearGrade) -> Length
pkg.iso.gears.iso_6336_tangential_force(torque: Torque, pitch_dia: Length) -> Force
pkg.iso.gears.iso_6336_elastic_factor_sq(e1: Stress, nu1: Ratio, e2: Stress, nu2: Ratio) -> Stress
pkg.iso.gears.iso_6336_contact_stress(ft: Force, face_width: Length, pinion_dia: Length, gear_ratio_u: Ratio, z_h: Ratio, z_e_sq: Stress, z_eps: Ratio, k_load: Ratio) -> Stress
pkg.iso.gears.iso_6336_contact_safety(sigma_h_lim: Stress, z_n: Ratio, sigma_h: Stress) -> Ratio
pkg.iso.gears.iso_6336_bending_stress(ft: Force, face_width: Length, module: Length, y_f: Ratio, y_s: Ratio, y_beta: Ratio, k_load: Ratio) -> Stress
pkg.iso.gears.iso_6336_bending_safety(sigma_f_lim: Stress, y_nt: Ratio, sigma_f: Stress) -> Ratio
pkg.iso.gears.iso_14521_worm_lead_angle(module: Length, starts: Count, ref_dia: Length) -> Angle
pkg.iso.gears.iso_14521_worm_efficiency(lead_angle: Angle, friction_angle: Angle) -> Ratio
pkg.iso.gears.iso_14521_self_locking(lead_angle: Angle, friction_angle: Angle) -> Bool
pkg.iso.gears.iso_53_undercut_limit_spur(z: Count) per "ISO 53-1:1998#4"
pkg.iso.gears.iso_1328_grade_monotonic(m: Length, d: Length) per "ISO 1328-1:2013#6"
pkg.iso.gears.iso_6336_sh_min(sh: Ratio) per "ISO 6336-2:2019#4.1"
pkg.iso.gears.iso_6336_sf_min(sf: Ratio) per "ISO 6336-3:2019#4.1"
pkg.iso.gears.helical_reduces_min_teeth(helix: Angle in 5 deg..35 deg) per "ISO 53-1:1998#4"
pkg.iso.gears.contact_stress_grows_with_load(ft: Force in 500 N..20000 N) per "ISO 6336-2:2019#5"
pkg.iso.gears.worm_efficiency_bounded(gamma: Angle in 5 deg..30 deg, rho: Angle in 1 deg..8 deg) per "ISO 14521:2010#7.2"
pkg.iso.gears.IsoGearsSpec per "ISO 53-1:1998#4"
pkg.iso.IsoTolClass {Fine, Medium, Coarse, VeryCoarse}
pkg.iso.IsoProjection {FirstAngle, ThirdAngle}
pkg.iso.IsoFitClass {H7g6, H7h6, H7k6, H7p6}
pkg.iso.IsoPrinciple {Independency, EnvelopeE}
pkg.iso.IsoZone {Diametral, CombinedCZ, UnequalUZ}
pkg.iso.iso_286_2_2010: NormStandard
pkg.iso.iso_2768_1_1989: NormStandard
pkg.iso.iso_128_30_2001: NormStandard
pkg.iso.iso_1101_2017: NormStandard
pkg.iso.iso_8015_2011: NormStandard
pkg.iso.iso_21920_1_2021: NormStandard
pkg.iso.IsoDrawing: DrawingCode
pkg.iso.Iso2768mK: DrawingCode
pkg.iso.Iso2768fH: DrawingCode
pkg.iso.iso_ref(code: Text, edition: Text, clause: Text) -> NormRef
pkg.iso.iso_default_principle() -> IsoPrinciple
pkg.iso.iso_fit_h7_k6(nominal: Length) -> Length
pkg.iso.iso_h7_upper_um(nominal: Length) -> Length
pkg.iso.iso_h7_lower_um(nominal: Length) -> Length
pkg.iso.iso_k6_upper_um(nominal: Length) -> Length
pkg.iso.iso_k6_lower_um(nominal: Length) -> Length
pkg.iso.iso_g6_upper_um(nominal: Length) -> Length
pkg.iso.iso_g6_lower_um(nominal: Length) -> Length
pkg.iso.fit_min_clearance(hole_lower: Length, shaft_upper: Length) -> Length
pkg.iso.fit_max_clearance(hole_upper: Length, shaft_lower: Length) -> Length
pkg.iso.iso_fit_category(nominal: Length, fit: IsoFitClass) -> FitCategory
pkg.iso.iso_general_tol_mm(nominal: Length, tol_class: IsoTolClass) -> Length
pkg.iso.iso_ra_in_band(ra: Length, min_ra: Length, max_ra: Length) -> Bool
pkg.iso.iso_rz_in_band(rz: Length, min_rz: Length, max_rz: Length) -> Bool
pkg.iso.fit_in_iso_286_range(nominal: Length) per "ISO 286-2:2010#Table-1"
pkg.iso.general_tol_positive(tol: Length) per iso_2768_1_1989.clause("Table-1")
pkg.iso.drawing_line_group(width: Length) per iso_128_30_2001.clause("4.2")
pkg.iso.iso_gdt_zone_tol(tol: Length) per iso_1101_2017.clause("8.2.2")
pkg.iso.iso_8015_default_independency(principle: IsoPrinciple) per iso_8015_2011.clause("5.1")
pkg.iso.iso_surface_roughness_ra(ra: Length) per iso_21920_1_2021.clause("5.2")
pkg.iso.iso_surface_roughness_rz(rz: Length) per iso_21920_1_2021.clause("5.3")
pkg.iso.IsoMechanicalSpec per "ISO 286-2:2010#4.1"
pkg.iso.materials.IsoMaterial {C45, Alloy40Cr, Alloy42CrMo4, EN_GJL_150, EN_GJL_200, CuSn10P, Al6061_T6, Al7075_T6, Ti6Al4V, SS316L}
pkg.iso.materials.iso_683_1_2018: NormStandard
pkg.iso.materials.iso_185_2020: NormStandard
pkg.iso.materials.iso_1338_1977: NormStandard
pkg.iso.materials.iso_6361_2_2014: NormStandard
pkg.iso.materials.iso_5832_3_2021: NormStandard
pkg.iso.materials.iso_15510_2014: NormStandard
pkg.iso.materials.iso_mat_density(mat: IsoMaterial) -> Density
pkg.iso.materials.iso_mat_youngs_modulus(mat: IsoMaterial) -> Stress
pkg.iso.materials.iso_mat_poissons_ratio(mat: IsoMaterial) -> Ratio
pkg.iso.materials.iso_mat_shear_modulus(mat: IsoMaterial) -> Stress
pkg.iso.materials.iso_mat_yield_stress(mat: IsoMaterial) -> Stress
pkg.iso.materials.iso_mat_uts(mat: IsoMaterial) -> Stress
pkg.iso.materials.iso_mat_allow_bending(mat: IsoMaterial) -> Stress
pkg.iso.materials.iso_mat_allow_contact(mat: IsoMaterial) -> Stress
pkg.iso.materials.iso_mat_is_ductile(mat: IsoMaterial) -> Bool
pkg.iso.materials.iso_mat_allow_stress(mat: IsoMaterial, safety_factor: Ratio) -> Stress
pkg.iso.materials.iso_mat_allow_shear_stress(mat: IsoMaterial, safety_factor: Ratio) -> Stress
pkg.iso.materials.iso_mat_uts_ge_yield(mat: IsoMaterial) per "ISO 683-1:2018#Table-5"
pkg.iso.materials.iso_mat_contact_gt_bending(mat: IsoMaterial) per "ISO 683-1:2018#Table-5"
pkg.iso.materials.alloy_steel_stronger_than_c45() per "ISO 683-1:2018#Table-5"
pkg.iso.materials.shear_modulus_below_youngs(mat: IsoMaterial) per "ISO 683-1:2018#Table-5"
pkg.iso.materials.titanium_lighter_than_steel() per "ISO 5832-3:2021#4"
pkg.iso.materials.IsoMaterialsSpec per "ISO 683-1:2018#Table-5"
pkg.iso.robotics.IsoRobotOpMode {Automatic, ManualReducedSpeed, ManualHighSpeed}
pkg.iso.robotics.IsoBodyRegion {SkullForehead, Chest, UpperArm, LowerArm, HandPalm, FingerIndex}
pkg.iso.robotics.IsoWristFlange {Flange31_5, Flange40, Flange50, Flange63, Flange80, Flange100, Flange125, Flange160}
pkg.iso.robotics.IsoStiffness = 1 N / 1 m
pkg.iso.robotics.iso_10218_1_2011: NormStandard
pkg.iso.robotics.iso_10218_2_2011: NormStandard
pkg.iso.robotics.iso_ts_15066_2016: NormStandard
pkg.iso.robotics.iso_9409_1_2004: NormStandard
pkg.iso.robotics.iso_9283_1998: NormStandard
pkg.iso.robotics.iso_10218_reduced_speed_cap() -> Velocity
pkg.iso.robotics.iso_10218_stopping_distance(speed: Velocity, reaction_time: Time, decel: Accel) -> Length
pkg.iso.robotics.iso_10218_protective_sep_distance(robot_speed: Velocity, human_speed: Velocity, stop_time: Time, reach_margin: Length) -> Length
pkg.iso.robotics.iso_10218_mode_speed_ok(mode: IsoRobotOpMode, tcp_speed: Velocity) -> Bool
pkg.iso.robotics.iso_15066_quasistatic_force_cap(region: IsoBodyRegion) -> Force
pkg.iso.robotics.iso_15066_transient_force_cap(region: IsoBodyRegion) -> Force
pkg.iso.robotics.iso_15066_quasistatic_pressure_cap(region: IsoBodyRegion) -> Pressure
pkg.iso.robotics.iso_15066_transient_pressure_cap(region: IsoBodyRegion) -> Pressure
pkg.iso.robotics.iso_15066_body_stiffness(region: IsoBodyRegion) -> IsoStiffness
pkg.iso.robotics.iso_15066_effective_mass(robot_eff_mass: Mass, body_eff_mass: Mass) -> Mass
pkg.iso.robotics.iso_15066_pfl_speed_cap(region: IsoBodyRegion, robot_eff_mass: Mass, body_eff_mass: Mass, is_transient: Bool) -> Velocity
pkg.iso.robotics.iso_15066_force_ok(region: IsoBodyRegion, applied: Force, is_transient: Bool) -> Bool
pkg.iso.robotics.iso_15066_pressure_ok(region: IsoBodyRegion, applied: Pressure, is_transient: Bool) -> Bool
pkg.iso.robotics.iso_9409_bcd(flange: IsoWristFlange) -> Length
pkg.iso.robotics.iso_9409_bolt_count(flange: IsoWristFlange) -> Count
pkg.iso.robotics.iso_9409_bolt_dia(flange: IsoWristFlange) -> Length
pkg.iso.robotics.iso_9409_pilot_dia(flange: IsoWristFlange) -> Length
pkg.iso.robotics.iso_9409_outer_dia(flange: IsoWristFlange) -> Length
pkg.iso.robotics.iso_9283_pose_error_3d(dx: Length, dy: Length, dz: Length) -> Length
pkg.iso.robotics.iso_9283_repeatability(mean_dist: Length, std_dev: Length) -> Length
pkg.iso.robotics.iso_9283_path_accuracy_ok(max_dev: Length, limit: Length) -> Bool
pkg.iso.robotics.iso_10218_manual_reduced_cap(tcp_speed: Velocity) per "ISO 10218-1:2011#5.7.3"
pkg.iso.robotics.iso_15066_transient_ge_quasistatic(region: IsoBodyRegion) per "ISO/TS 15066:2016#Table-A.2"
pkg.iso.robotics.iso_9409_flange_geometry_ordered(flange: IsoWristFlange) per "ISO 9409-1:2004#Table-1"
pkg.iso.robotics.iso_9283_rp_non_negative(mean_dist: Length, std_dev: Length) per "ISO 9283:1998#7.2.2"
pkg.iso.robotics.stopping_distance_increases_with_speed(v: Velocity in 0.1 m/s..2.5 m/s) per "ISO 10218-2:2011#5.5.2"
pkg.iso.robotics.skull_forbids_transient_multiplier() per "ISO/TS 15066:2016#Table-A.2"
pkg.iso.robotics.reduced_mass_smaller_than_both(m_r: Mass in 2 kg..50 kg, m_h: Mass in 0.6 kg..40 kg) per "ISO/TS 15066:2016#5.5.4"
pkg.iso.robotics.IsoRoboticsSpec per "ISO/TS 15066:2016#5.5.4"
pkg.iso.robotics_ext.IsoPerfLevel {PLa, PLb, PLc, PLd, PLe}
pkg.iso.robotics_ext.IsoMttfdLevel {Low, Medium, High}
pkg.iso.robotics_ext.IsoDcLevel {None, Low, Medium, High}
pkg.iso.robotics_ext.IsoSrpsCategory {CatB, Cat1, Cat2, Cat3, Cat4}
pkg.iso.robotics_ext.IsoPersonalRobotType {MobileServant, PhysicalAssistant, PersonCarrier}
pkg.iso.robotics_ext.IsoPfh = 1 / 1 h
pkg.iso.robotics_ext.iso_13849_1_2023: NormStandard
pkg.iso.robotics_ext.iso_13482_2014: NormStandard
pkg.iso.robotics_ext.iso_18646_1_2016: NormStandard
pkg.iso.robotics_ext.iso_18646_2_2019: NormStandard
pkg.iso.robotics_ext.iso_13849_pfh_max(pl: IsoPerfLevel) -> IsoPfh
pkg.iso.robotics_ext.iso_13849_pfh_min(pl: IsoPerfLevel) -> IsoPfh
pkg.iso.robotics_ext.iso_13849_pl_satisfied(pfh: IsoPfh, required: IsoPerfLevel) -> Bool
pkg.iso.robotics_ext.iso_13849_mttfd_min_years(level: IsoMttfdLevel) -> Ratio
pkg.iso.robotics_ext.iso_13849_mttfd_max_years(level: IsoMttfdLevel) -> Ratio
pkg.iso.robotics_ext.iso_13849_mttfd_classify(years: Ratio) -> IsoMttfdLevel
pkg.iso.robotics_ext.iso_13849_mttfd_two_channel(m1_years: Ratio, m2_years: Ratio) -> Ratio
pkg.iso.robotics_ext.iso_13849_dc_ratio(level: IsoDcLevel) -> Ratio
pkg.iso.robotics_ext.iso_13849_dc_classify(dc_ratio: Ratio) -> IsoDcLevel
pkg.iso.robotics_ext.iso_13849_ccf_score_min() -> Count
pkg.iso.robotics_ext.iso_13849_ccf_ok(score: Count) -> Bool
pkg.iso.robotics_ext.iso_13849_cat_min_dc(cat: IsoSrpsCategory) -> IsoDcLevel
pkg.iso.robotics_ext.iso_13849_pl_rank(pl: IsoPerfLevel) -> Count
pkg.iso.robotics_ext.iso_13482_max_speed(kind: IsoPersonalRobotType) -> Velocity
pkg.iso.robotics_ext.iso_13482_static_tip_angle(cg_height: Length, half_track: Length) -> Angle
pkg.iso.robotics_ext.iso_13482_stability_margin(cg_height: Length, half_track: Length, slope: Angle) -> Length
pkg.iso.robotics_ext.iso_13482_stability_ratio(cg_height: Length, half_track: Length, slope: Angle) -> Ratio
pkg.iso.robotics_ext.iso_13482_stability_ok(cg_height: Length, half_track: Length, slope: Angle, min_margin: Length) -> Bool
pkg.iso.robotics_ext.iso_13482_speed_ok(kind: IsoPersonalRobotType, speed: Velocity) -> Bool
pkg.iso.robotics_ext.iso_18646_stopping_distance_slope(speed: Velocity, reaction_time: Time, decel: Accel, slope: Angle) -> Length
pkg.iso.robotics_ext.iso_18646_max_gradeability(friction_mu: Ratio, drive_ratio: Ratio) -> Angle
pkg.iso.robotics_ext.iso_18646_grade_pct(slope: Angle) -> Ratio
pkg.iso.robotics_ext.iso_18646_slope_stop_ok(speed: Velocity, reaction_time: Time, decel: Accel, slope: Angle, limit: Length) -> Bool
pkg.iso.robotics_ext.iso_10218_ssm_human_term(human_speed: Velocity, t_reaction: Time, t_stop: Time) -> Length
pkg.iso.robotics_ext.iso_10218_ssm_robot_term(robot_speed: Velocity, t_reaction: Time) -> Length
pkg.iso.robotics_ext.iso_10218_ssm_stop_term(robot_speed: Velocity, decel: Accel) -> Length
pkg.iso.robotics_ext.iso_10218_ssm_distance(s_h: Length, s_r: Length, s_s: Length, intrusion_c: Length, z_d: Length, z_r: Length) -> Length
pkg.iso.robotics_ext.iso_10218_ssm_safe(current_sep: Length, s_h: Length, s_r: Length, s_s: Length, intrusion_c: Length, z_d: Length, z_r: Length) -> Bool
pkg.iso.robotics_ext.iso_13849_pfh_decreasing() per "ISO 13849-1:2023#Table-2"
pkg.iso.robotics_ext.iso_13849_dc_ordered() per "ISO 13849-1:2023#Table-6"
pkg.iso.robotics_ext.iso_13849_mttfd_ordered() per "ISO 13849-1:2023#Table-4"
pkg.iso.robotics_ext.iso_13849_ccf_floor(score: Count) per "ISO 13849-1:2023#Annex-F"
pkg.iso.robotics_ext.iso_13849_pl_band_ordered(pl: IsoPerfLevel) per "ISO 13849-1:2023#Table-2"
pkg.iso.robotics_ext.two_channel_mttfd_bounded(m1: Ratio in 5..120, m2: Ratio in 5..120) per "ISO 13849-1:2023#Annex-D"
pkg.iso.robotics_ext.stability_margin_positive_flat(cg: Length in 0.2 m..1.2 m, track: Length in 0.2 m..0.8 m) per "ISO 13482:2014#5.3"
pkg.iso.robotics_ext.downhill_stop_exceeds_flat(v: Velocity in 0.5 m/s..2.5 m/s) per "ISO 18646-1:2016#6.2"
pkg.iso.robotics_ext.ssm_exceeds_stopping_term(s_h: Length in 0.2 m..2.0 m, s_r: Length in 0.1 m..1.0 m, s_s: Length in 0.1 m..1.5 m) per "ISO 10218-2:2011#5.5.2"
pkg.iso.robotics_ext.IsoRoboticsExtSpec per "ISO 13849-1:2023#Table-2"
pkg.iso.seals_o_rings.IsoORingSection {CS1_78, CS2_62, CS3_53, CS5_33, CS6_99}
pkg.iso.seals_o_rings.IsoORingDuty {StaticAxial, StaticRadial, DynamicReciprocating, DynamicRotary}
pkg.iso.seals_o_rings.IsoShoreHardness {Shore70A, Shore80A, Shore90A}
pkg.iso.seals_o_rings.IsoSealElastomer {NBR, FKM, EPDM, HNBR, PTFE}
pkg.iso.seals_o_rings.iso_3601_1_2012: NormStandard
pkg.iso.seals_o_rings.iso_3601_2_2012: NormStandard
pkg.iso.seals_o_rings.iso_6194_1_2007: NormStandard
pkg.iso.seals_o_rings.iso_3601_cross_section_dia(cs: IsoORingSection) -> Length
pkg.iso.seals_o_rings.iso_3601_min_squeeze(duty: IsoORingDuty) -> Ratio
pkg.iso.seals_o_rings.iso_3601_max_squeeze(duty: IsoORingDuty) -> Ratio
pkg.iso.seals_o_rings.iso_3601_squeeze_ratio(cs_dia: Length, gland_depth: Length) -> Ratio
pkg.iso.seals_o_rings.iso_3601_squeeze_ok(cs_dia: Length, gland_depth: Length, duty: IsoORingDuty) -> Bool
pkg.iso.seals_o_rings.iso_3601_min_groove_width(cs_dia: Length, duty: IsoORingDuty) -> Length
pkg.iso.seals_o_rings.iso_3601_ring_area(cs_dia: Length) -> Area
pkg.iso.seals_o_rings.iso_3601_gland_area(gland_depth: Length, gland_width: Length) -> Area
pkg.iso.seals_o_rings.iso_3601_gland_fill_ratio(cs_dia: Length, gland_depth: Length, gland_width: Length) -> Ratio
pkg.iso.seals_o_rings.iso_3601_max_gland_fill() -> Ratio
pkg.iso.seals_o_rings.iso_3601_gland_fill_ok(cs_dia: Length, gland_depth: Length, gland_width: Length) -> Bool
pkg.iso.seals_o_rings.iso_3601_stretch_ratio(ring_id: Length, groove_dia: Length) -> Ratio
pkg.iso.seals_o_rings.iso_3601_max_stretch() -> Ratio
pkg.iso.seals_o_rings.iso_3601_stretch_ok(ring_id: Length, groove_dia: Length) -> Bool
pkg.iso.seals_o_rings.iso_3601_hardness_value(hardness: IsoShoreHardness) -> Ratio
pkg.iso.seals_o_rings.iso_3601_max_extrusion_gap(hardness: IsoShoreHardness, pressure: Pressure) -> Length
pkg.iso.seals_o_rings.iso_3601_extrusion_gap_ok(gap: Length, hardness: IsoShoreHardness, pressure: Pressure) -> Bool
pkg.iso.seals_o_rings.iso_3601_backup_ring_required(gap: Length, hardness: IsoShoreHardness, pressure: Pressure) -> Bool
pkg.iso.seals_o_rings.iso_3601_min_ring_id_ok(ring_id: Length, cs_dia: Length) -> Bool
pkg.iso.seals_o_rings.iso_6194_min_shaft_hardness() -> Ratio
pkg.iso.seals_o_rings.iso_6194_shaft_ra_min() -> Length
pkg.iso.seals_o_rings.iso_6194_shaft_ra_max() -> Length
pkg.iso.seals_o_rings.iso_6194_shaft_hardness_ok(hardness_hrc: Ratio) -> Bool
pkg.iso.seals_o_rings.iso_6194_shaft_roughness_ok(ra: Length) -> Bool
pkg.iso.seals_o_rings.iso_6194_shaft_surface_ok(hardness_hrc: Ratio, ra: Length) -> Bool
pkg.iso.seals_o_rings.iso_6194_max_rubbing_speed(mat: IsoSealElastomer) -> Velocity
pkg.iso.seals_o_rings.iso_6194_min_temp(mat: IsoSealElastomer) -> Temperature
pkg.iso.seals_o_rings.iso_6194_max_temp(mat: IsoSealElastomer) -> Temperature
pkg.iso.seals_o_rings.iso_6194_rubbing_speed(shaft_dia: Length, omega: AngularVelocity) -> Velocity
pkg.iso.seals_o_rings.iso_6194_speed_ok(mat: IsoSealElastomer, shaft_dia: Length, omega: AngularVelocity) -> Bool
pkg.iso.seals_o_rings.iso_6194_temp_ok(mat: IsoSealElastomer, temp: Temperature) -> Bool
pkg.iso.seals_o_rings.iso_6194_max_pressure(pressure_supported: Bool) -> Pressure
pkg.iso.seals_o_rings.iso_3601_gland_fill_limit(cs_dia: Length, gland_depth: Length, gland_width: Length) per "ISO 3601-2:2012#6.2"
pkg.iso.seals_o_rings.iso_3601_stretch_limit(ring_id: Length, groove_dia: Length) per "ISO 3601-2:2012#6.3"
pkg.iso.seals_o_rings.iso_3601_cross_sections_ordered() per "ISO 3601-1:2012#Table-1"
pkg.iso.seals_o_rings.iso_6194_temp_band_ordered(mat: IsoSealElastomer) per "ISO 6194-1:2007#5"
pkg.iso.seals_o_rings.iso_6194_hardness_floor(hardness_hrc: Ratio) per "ISO 6194-1:2007#6"
pkg.iso.seals_o_rings.harder_elastomer_larger_gap(p: Pressure in 1 MPa..35 MPa) per "ISO 3601-2:2012#Table-5"
pkg.iso.seals_o_rings.gap_shrinks_at_high_pressure(h: IsoShoreHardness) per "ISO 3601-2:2012#Table-5"
pkg.iso.seals_o_rings.fkm_exceeds_nbr_limits() per "ISO 6194-1:2007#5"
pkg.iso.seals_o_rings.static_squeeze_exceeds_dynamic() per "ISO 3601-2:2012#6.1"
pkg.iso.seals_o_rings.IsoSealsORingsSpec per "ISO 3601-2:2012#6.1"
pkg.iso.shafts_splines.IsoSplinePressureAngle {Pa30, Pa37_5, Pa45}
pkg.iso.shafts_splines.IsoSplineFitClass {Spline4H, Spline5H, Spline6H, Spline7H}
pkg.iso.shafts_splines.IsoStraightSplineSize {S6x11x14, S6x13x16, S6x16x20, S6x18x22, S6x21x25, S6x23x28, S6x26x32, S6x28x34, S8x32x38, S8x36x42, S8x42x48, S8x46x54}
pkg.iso.shafts_splines.IsoBalanceGrade {G0_4, G1, G2_5, G6_3, G16, G40}
pkg.iso.shafts_splines.iso_4156_1_2021: NormStandard
pkg.iso.shafts_splines.iso_4156_2_2021: NormStandard
pkg.iso.shafts_splines.iso_14_1982: NormStandard
pkg.iso.shafts_splines.iso_21940_11_2016: NormStandard
pkg.iso.shafts_splines.iso_4156_pressure_angle_val(pa: IsoSplinePressureAngle) -> Angle
pkg.iso.shafts_splines.iso_4156_module_valid(module: Length) -> Bool
pkg.iso.shafts_splines.iso_4156_pitch_dia(module: Length, teeth: Count) -> Length
pkg.iso.shafts_splines.iso_4156_base_dia(module: Length, teeth: Count, pa: IsoSplinePressureAngle) -> Length
pkg.iso.shafts_splines.iso_4156_major_dia_ext(module: Length, teeth: Count, pa: IsoSplinePressureAngle) -> Length
pkg.iso.shafts_splines.iso_4156_minor_dia_ext(module: Length, teeth: Count, pa: IsoSplinePressureAngle) -> Length
pkg.iso.shafts_splines.iso_4156_major_dia_int(module: Length, teeth: Count, pa: IsoSplinePressureAngle) -> Length
pkg.iso.shafts_splines.iso_4156_minor_dia_int(module: Length, teeth: Count, pa: IsoSplinePressureAngle) -> Length
pkg.iso.shafts_splines.iso_4156_working_height(module: Length, pa: IsoSplinePressureAngle) -> Length
pkg.iso.shafts_splines.iso_4156_fit_grade_factor(fit: IsoSplineFitClass) -> Ratio
pkg.iso.shafts_splines.iso_4156_tooth_shear_stress(torque: Torque, pitch_dia: Length, teeth: Count, tooth_thick: Length, engage_len: Length, k_load: Ratio) -> Stress
pkg.iso.shafts_splines.iso_4156_flank_bearing_stress(torque: Torque, pitch_dia: Length, teeth: Count, working_height: Length, engage_len: Length, k_load: Ratio) -> Stress
pkg.iso.shafts_splines.iso_4156_spline_safety(allow_stress: Stress, applied_stress: Stress) -> Ratio
pkg.iso.shafts_splines.iso_14_spline_count(size: IsoStraightSplineSize) -> Count
pkg.iso.shafts_splines.iso_14_minor_dia(size: IsoStraightSplineSize) -> Length
pkg.iso.shafts_splines.iso_14_major_dia(size: IsoStraightSplineSize) -> Length
pkg.iso.shafts_splines.iso_14_key_width(size: IsoStraightSplineSize) -> Length
pkg.iso.shafts_splines.iso_14_mean_dia(size: IsoStraightSplineSize) -> Length
pkg.iso.shafts_splines.iso_14_radial_height(size: IsoStraightSplineSize) -> Length
pkg.iso.shafts_splines.iso_14_bearing_stress(torque: Torque, size: IsoStraightSplineSize, engage_len: Length, k_load: Ratio) -> Stress
pkg.iso.shafts_splines.iso_21940_grade_velocity(grade: IsoBalanceGrade) -> Velocity
pkg.iso.shafts_splines.iso_21940_permissible_e(grade: IsoBalanceGrade, omega: AngularVelocity) -> Length
pkg.iso.shafts_splines.iso_21940_residual_force(rotor_mass: Mass, specific_unbalance: Length, omega: AngularVelocity) -> Force
pkg.iso.shafts_splines.iso_21940_permissible_force(grade: IsoBalanceGrade, rotor_mass: Mass, omega: AngularVelocity) -> Force
pkg.iso.shafts_splines.iso_21940_correction_mass(specific_unbalance: Length, rotor_mass: Mass, correction_radius: Length) -> Mass
pkg.iso.shafts_splines.iso_21940_unbalance_ok(actual_e: Length, grade: IsoBalanceGrade, omega: AngularVelocity) -> Bool
pkg.iso.shafts_splines.iso_shaft_torsional_shear(torque: Torque, outer_dia: Length) -> Stress
pkg.iso.shafts_splines.iso_shaft_bending_stress(moment: Torque, outer_dia: Length) -> Stress
pkg.iso.shafts_splines.iso_shaft_hollow_polar_inertia(outer_dia: Length, inner_dia: Length) -> SecondMomentArea
pkg.iso.shafts_splines.iso_shaft_von_mises(sigma_b: Stress, tau_t: Stress) -> Stress
pkg.iso.shafts_splines.iso_shaft_von_mises_combined(moment: Torque, torque: Torque, outer_dia: Length, kt_bend: Ratio, kt_tors: Ratio) -> Stress
pkg.iso.shafts_splines.iso_shaft_angle_of_twist(torque: Torque, length: Length, shear_mod: Stress, outer_dia: Length) -> Angle
pkg.iso.shafts_splines.iso_shaft_yield_safety(yield_stress: Stress, vm_stress: Stress) -> Ratio
pkg.iso.shafts_splines.iso_4156_diameters_ordered(module: Length, teeth: Count, pa: IsoSplinePressureAngle) per "ISO 4156-2:2021#6"
pkg.iso.shafts_splines.iso_14_diameters_ordered(size: IsoStraightSplineSize) per "ISO 14:1982#Table-1"
pkg.iso.shafts_splines.iso_21940_grades_ordered() per "ISO 21940-11:2016#Table-1"
pkg.iso.shafts_splines.iso_4156_module_bounds(module: Length) per "ISO 4156-1:2021#4"
pkg.iso.shafts_splines.e_per_decreases_with_speed(omega: AngularVelocity in 300 rpm..6000 rpm) per "ISO 21940-11:2016#6"
pkg.iso.shafts_splines.spline_shear_grows_with_k_load(t: Torque in 50 Nm..2000 Nm) per "ISO 4156-1:2021#7"
pkg.iso.shafts_splines.von_mises_at_least_bending(sig_b: Stress in 10 MPa..300 MPa, tau_t: Stress in 0 MPa..200 MPa) per "ISO 4156-1:2021#7"
pkg.iso.shafts_splines.twist_scales_with_length(len: Length in 50 mm..1000 mm) per "ISO 4156-1:2021#7"
pkg.iso.shafts_splines.IsoShaftsSplinesSpec per "ISO 4156-1:2021#4"
pkg.iso.welds_joints.IsoWeldQuality {LevelB, LevelC, LevelD}
pkg.iso.welds_joints.IsoJointSurface {AsRolled, Machined, DrySteel, OiledSteel, Galvanized}
pkg.iso.welds_joints.IsoWasherSize {WM4, WM5, WM6, WM8, WM10, WM12, WM16, WM20, WM24, WM30}
pkg.iso.welds_joints.iso_5817_2023: NormStandard
pkg.iso.welds_joints.iso_2553_2019: NormStandard
pkg.iso.welds_joints.iso_16047_2005: NormStandard
pkg.iso.welds_joints.iso_7089_2000: NormStandard
pkg.iso.welds_joints.iso_5817_max_undercut(level: IsoWeldQuality, thickness: Length) -> Length
pkg.iso.welds_joints.iso_5817_max_excess_weld_metal(level: IsoWeldQuality, weld_width: Length) -> Length
pkg.iso.welds_joints.iso_5817_max_excess_convexity(level: IsoWeldQuality, throat: Length) -> Length
pkg.iso.welds_joints.iso_5817_max_misalignment(level: IsoWeldQuality, thickness: Length) -> Length
pkg.iso.welds_joints.iso_5817_max_porosity_ratio(level: IsoWeldQuality) -> Ratio
pkg.iso.welds_joints.iso_5817_undercut_ok(level: IsoWeldQuality, thickness: Length, undercut: Length) -> Bool
pkg.iso.welds_joints.iso_5817_misalignment_ok(level: IsoWeldQuality, thickness: Length, offset: Length) -> Bool
pkg.iso.welds_joints.iso_5817_excess_metal_ok(level: IsoWeldQuality, weld_width: Length, height: Length) -> Bool
pkg.iso.welds_joints.iso_2553_fillet_throat(leg_z: Length) -> Length
pkg.iso.welds_joints.iso_2553_fillet_leg_from_throat(throat_a: Length) -> Length
pkg.iso.welds_joints.iso_2553_weld_area(throat_a: Length, eff_len: Length) -> Area
pkg.iso.welds_joints.iso_2553_weld_shear_stress(shear_force: Force, throat_a: Length, eff_len: Length) -> Stress
pkg.iso.welds_joints.iso_2553_directional_equiv_stress(sigma_perp: Stress, tau_perp: Stress, tau_par: Stress) -> Stress
pkg.iso.welds_joints.iso_2553_directional_ok(sigma_perp: Stress, tau_perp: Stress, tau_par: Stress, allow_stress: Stress) -> Bool
pkg.iso.welds_joints.iso_2553_effective_length_ok(eff_len: Length, leg_z: Length) -> Bool
pkg.iso.welds_joints.iso_16047_friction_coeff(surface: IsoJointSurface) -> Ratio
pkg.iso.welds_joints.iso_16047_friction_min() -> Ratio
pkg.iso.welds_joints.iso_16047_friction_max() -> Ratio
pkg.iso.welds_joints.iso_16047_torque_factor_k(mu_thread: Ratio, mu_head: Ratio, pitch: Length, pitch_dia: Length, bearing_dia: Length, nominal_d: Length) -> Ratio
pkg.iso.welds_joints.iso_16047_tightening_torque(preload: Force, nominal_d: Length, k_factor: Ratio) -> Torque
pkg.iso.welds_joints.iso_16047_clamp_margin(clamp_force: Force, ext_force: Force) -> Ratio
pkg.iso.welds_joints.iso_16047_min_clamp_margin() -> Ratio
pkg.iso.welds_joints.iso_16047_separation_safe(clamp_force: Force, ext_force: Force) -> Bool
pkg.iso.welds_joints.iso_16047_slip_resistance(clamp_force: Force, mu_slip: Ratio, planes: Count) -> Force
pkg.iso.welds_joints.iso_7089_inner_dia(size: IsoWasherSize) -> Length
pkg.iso.welds_joints.iso_7089_outer_dia(size: IsoWasherSize) -> Length
pkg.iso.welds_joints.iso_7089_thickness(size: IsoWasherSize) -> Length
pkg.iso.welds_joints.iso_7089_bearing_area(size: IsoWasherSize) -> Area
pkg.iso.welds_joints.iso_7089_bearing_pressure(preload: Force, size: IsoWasherSize) -> Pressure
pkg.iso.welds_joints.iso_7089_bearing_ok(preload: Force, size: IsoWasherSize, allow_bearing: Pressure) -> Bool
pkg.iso.welds_joints.iso_5817_undercut_ordered(t: Length) per "ISO 5817:2023#Table-1"
pkg.iso.welds_joints.iso_5817_misalignment_ordered(t: Length) per "ISO 5817:2023#Table-1"
pkg.iso.welds_joints.iso_5817_porosity_ordered() per "ISO 5817:2023#Table-1"
pkg.iso.welds_joints.iso_16047_clamp_margin_floor(clamp_force: Force, ext_force: Force) per "ISO 16047:2005#7"
pkg.iso.welds_joints.iso_7089_geometry_ordered(size: IsoWasherSize) per "ISO 7089:2000#Table-1"
pkg.iso.welds_joints.throat_smaller_than_leg(leg_z: Length in 2 mm..30 mm) per "ISO 2553:2019#4"
pkg.iso.welds_joints.directional_stress_exceeds_normal(sig: Stress in 10 MPa..200 MPa, tau: Stress in 10 MPa..150 MPa) per "ISO 2553:2019#5"
pkg.iso.welds_joints.slip_resistance_grows_with_clamp(f: Force in 5 kN..100 kN) per "ISO 16047:2005#7"
pkg.iso.welds_joints.washer_bearing_area_positive(size: IsoWasherSize) per "ISO 7089:2000#Table-1"
pkg.iso.welds_joints.IsoWeldsJointsSpec per "ISO 5817:2023#Table-1"
pkg.asme.GdtSymbol {Position, Concentricity, Flatness, Perpendicularity, Cylindricity, TotalRunout}
pkg.asme.AsmePrinciple {EnvelopeRule1, IndependencyI}
pkg.asme.AsmeModifier {Rfs, Mmc, Lmc, Projected}
pkg.asme.asme_y14_5_2018: NormStandard
pkg.asme.asme_bpvc_viii_1: NormStandard
pkg.asme.AsmeDrawing: DrawingCode
pkg.asme.Iso1101ToAsmeY145: StandardBridge
pkg.asme.asme_default_principle() -> AsmePrinciple
pkg.asme.asme_true_position_virtual_condition(mmc_hole: Length, pos_tol: Length) -> Length
pkg.asme.bridge_iso1101_to_asme_y145(has_envelope_e: Bool) -> AsmePrinciple
pkg.asme.bridge_iso_modifier_tag(has_envelope_e: Bool) -> Text
pkg.asme.ug27_shell_thickness(pressure: Pressure, inner_radius: Length, allowable_stress: Stress, joint_eff: Ratio) -> Length
pkg.asme.max_allowable_working_pressure(wall: Length, inner_radius: Length, allowable_stress: Stress, joint_eff: Ratio) -> Pressure
pkg.asme.bpvc_shell_wall_adequate(actual_wall: Length, pressure: Pressure, inner_radius: Length, allowable_stress: Stress, joint_eff: Ratio) per asme_bpvc_viii_1.clause("UG-27")
pkg.asme.gdt_position_tolerance(pos_tol: Length) per "ASME Y14.5-2018#5.3"
pkg.asme.datum_flatness(flat: Length) per asme_y14_5_2018.clause("8.4.2")
pkg.asme.asme_rule1_bridge_explicit(principle: AsmePrinciple) per asme_y14_5_2018.clause("5.8.1")
pkg.asme.PressureVesselSpec per "ASME BPVC-VIII-1:2023#UG-27"
pkg.asme.bpvc_viii.WeldJointRadiography {FullRt, SpotRt, NoRt}
pkg.asme.bpvc_viii.HeadGeometry {Hemispherical, Ellipsoidal2To1, Torispherical}
pkg.asme.bpvc_viii.asme_bpvc_viii_1_2023: NormStandard
pkg.asme.bpvc_viii.uw12_joint_efficiency(rt: WeldJointRadiography) -> Ratio
pkg.asme.bpvc_viii.ug27_cyl_shell_thickness_ca(pressure: Pressure, inner_radius: Length, allowable_stress: Stress, joint_eff: Ratio, corrosion_allowance: Length) -> Length
pkg.asme.bpvc_viii.ug27_cyl_longitudinal_thickness_ca(pressure: Pressure, inner_radius: Length, allowable_stress: Stress, joint_eff: Ratio, corrosion_allowance: Length) -> Length
pkg.asme.bpvc_viii.ug27_cyl_shell_mawp_ca(actual_wall: Length, inner_radius: Length, allowable_stress: Stress, joint_eff: Ratio, corrosion_allowance: Length) -> Pressure
pkg.asme.bpvc_viii.ug27_spherical_shell_thickness(pressure: Pressure, inner_radius: Length, allowable_stress: Stress, joint_eff: Ratio, corrosion_allowance: Length) -> Length
pkg.asme.bpvc_viii.ug27_spherical_mawp(actual_wall: Length, inner_radius: Length, allowable_stress: Stress, joint_eff: Ratio, corrosion_allowance: Length) -> Pressure
pkg.asme.bpvc_viii.ug32_ellipsoidal_2to1_thickness(pressure: Pressure, inner_dia: Length, allowable_stress: Stress, joint_eff: Ratio, corrosion_allowance: Length) -> Length
pkg.asme.bpvc_viii.ug32_ellipsoidal_2to1_mawp(actual_wall: Length, inner_dia: Length, allowable_stress: Stress, joint_eff: Ratio, corrosion_allowance: Length) -> Pressure
pkg.asme.bpvc_viii.ug32_head_thickness(kind: HeadGeometry, pressure: Pressure, inner_dia: Length, allowable_stress: Stress, joint_eff: Ratio, corrosion_allowance: Length) -> Length
pkg.asme.bpvc_viii.ug99_hydrostatic_min_pressure(mawp: Pressure) -> Pressure
pkg.asme.bpvc_viii.ug99_hydrostatic_test_pressure(mawp: Pressure, stress_ratio_test_to_design: Ratio) -> Pressure
pkg.asme.bpvc_viii.ug100_pneumatic_test_pressure(mawp: Pressure, stress_ratio_test_to_design: Ratio) -> Pressure
pkg.asme.bpvc_viii.ug27_cyl_wall_adequate_ca(actual_wall: Length, pressure: Pressure, inner_radius: Length, allowable_stress: Stress, joint_eff: Ratio, corrosion_allowance: Length) per "ASME BPVC-VIII-1:2023#UG-27"
pkg.asme.bpvc_viii.ug27_thin_wall_validity(pressure: Pressure, allowable_stress: Stress, joint_eff: Ratio) per asme_bpvc_viii_1_2023.clause("UG-27")
pkg.asme.bpvc_viii.ug32_hemi_head_adequate(actual_wall: Length, pressure: Pressure, inner_dia: Length, allowable_stress: Stress, joint_eff: Ratio, corrosion_allowance: Length) per "ASME BPVC-VIII-1:2023#UG-32"
pkg.asme.bpvc_viii.ug32_ellipsoidal_head_adequate(actual_wall: Length, pressure: Pressure, inner_dia: Length, allowable_stress: Stress, joint_eff: Ratio, corrosion_allowance: Length) per asme_bpvc_viii_1_2023.clause("UG-32")
pkg.asme.bpvc_viii.uw12_efficiency_discrete(rt: WeldJointRadiography) per "ASME BPVC-VIII-1:2023#UW-12"
pkg.asme.bpvc_viii.ug99_hydro_test_minimum(test_pressure: Pressure, mawp: Pressure) per "ASME BPVC-VIII-1:2023#UG-99"
pkg.asme.bpvc_viii.ug99_exceeds_mawp(mawp: Pressure in 100 kPa..40 MPa) per "ASME BPVC-VIII-1:2023#UG-99"
pkg.asme.bpvc_viii.ug27_sphere_thinner_than_cylinder(p: Pressure in 0.5 MPa..5 MPa, r: Length in 100 mm..2000 mm, s: Stress in 100 MPa..200 MPa) per "ASME BPVC-VIII-1:2023#UG-27"
pkg.asme.bpvc_viii.BpvcViiiVesselSpec per "ASME BPVC-VIII-1:2023#UG-27"
pkg.asme.bridges.BridgeDirection {AsmeToIso, IsoToAsme}
pkg.asme.bridges.RobotSafetyPart {Part1Robot, Part2System}
pkg.asme.bridges.GearRatingMethod {Bending, ContactPitting}
pkg.asme.bridges.GearDeltaFlag {GeometryFactorDelta, DynamicFactorDelta, LoadDistributionDelta, MaterialSNDelta}
pkg.asme.bridges.ansi_ria_r15_06_2012: NormStandard
pkg.asme.bridges.agma_2001_d04_2004: NormStandard
pkg.asme.bridges.AsmeY145ToIso1101: StandardBridge
pkg.asme.bridges.AnsiRiaR1506ToIso10218: StandardBridge
pkg.asme.bridges.AsmeB41ToIso286: StandardBridge
pkg.asme.bridges.Agma2001ToIso6336: StandardBridge
pkg.asme.bridges.y145_to_iso8015_modifier_tag(has_rule1_envelope: Bool, has_independency_i: Bool) -> Text
pkg.asme.bridges.y145_to_iso1101_is_lossless(has_explicit_i: Bool) -> Bool
pkg.asme.bridges.r1506_equivalent_iso_clause(safety_part: RobotSafetyPart) -> Text
pkg.asme.bridges.r1506_stopping_distance_margin(max_stopping_distance: Length, minimum_safe_distance: Length) -> Length
pkg.asme.bridges.b41_inch_to_iso_nominal_mm(nominal_in: Ratio) -> Length
pkg.asme.bridges.b41_to_iso286_approx_fit_label(fit_code: Text) -> Text
pkg.asme.bridges.agma_dynamic_factor_kv(pitch_line_velocity: Velocity, quality_qv: Ratio) -> Ratio
pkg.asme.bridges.agma_to_iso6336_kv_delta(agma_kv: Ratio, iso_kv: Ratio) -> Ratio
pkg.asme.bridges.agma_geometry_factor_note(method: GearRatingMethod) -> Text
pkg.asme.bridges.bridge_y145_iso_envelope_explicit(has_rule1: Bool, has_i: Bool) per "ASME Y14.5-2018#5.8.1"
pkg.asme.bridges.bridge_r1506_iso10218_harmonized(max_stopping_distance: Length, minimum_safe_distance: Length) per "ANSI/RIA R15.06:2012#5.1"
pkg.asme.bridges.bridge_b41_iso286_mm_positive(nominal_in: Ratio) per "ASME B4.1:1967-R2020#Table-1"
pkg.asme.bridges.bridge_agma_kv_ge_unity(pitch_line_velocity: Velocity, quality_qv: Ratio) per agma_2001_d04_2004.clause("10")
pkg.asme.bridges.bridge_r1506_margin_non_negative(stop_d: Length in 0.1 m..1.0 m, extra: Length in 0 m..2.0 m) per "ANSI/RIA R15.06:2012#5.1"
pkg.asme.bridges.AsmeIsoBridgeSpec per "ANSI/RIA R15.06:2012#5.1"
pkg.asme.fits_b4.B41FitFamily {RunningClearance, LocationalClearance, LocationalTransition, LocationalInterference, ForceShrink}
pkg.asme.fits_b4.B41FitClass {Rc1, Rc2, Rc3, Rc4, Rc5, Rc6, Rc7, Rc8, Rc9, Lc1, Lc2, Lc3, Lc4, Lc5, Lc6, Lc7, Lc8, Lc9, Lc10, Lc11, Lt1, Lt2, Lt3, Lt4, Lt5, Lt6, Ln1, Ln2, Ln3, Fn1, Fn2, Fn3, Fn4, Fn5}
pkg.asme.fits_b4.asme_b4_1_1967: NormStandard
pkg.asme.fits_b4.b41_mil_to_mm(mils: Ratio) -> Length
pkg.asme.fits_b4.b41_size_scale(nominal: Length) -> Ratio
pkg.asme.fits_b4.b41_fit_family(fit: B41FitClass) -> B41FitFamily
pkg.asme.fits_b4.b41_fit_category(fit: B41FitClass) -> FitCategory
pkg.asme.fits_b4.b41_min_clearance(nominal: Length, fit: B41FitClass) -> Length
pkg.asme.fits_b4.b41_max_clearance(nominal: Length, fit: B41FitClass) -> Length
pkg.asme.fits_b4.b41_max_interference(nominal: Length, fit: B41FitClass) -> Length
pkg.asme.fits_b4.b41_actual_min_clearance(hole_min: Length, shaft_max: Length) -> Length
pkg.asme.fits_b4.b41_actual_max_clearance(hole_max: Length, shaft_min: Length) -> Length
pkg.asme.fits_b4.b41_is_within_fit(nominal: Length, fit: B41FitClass, hole_min: Length, hole_max: Length, shaft_min: Length, shaft_max: Length) -> Bool
pkg.asme.fits_b4.b41_clearance_ordered(nominal: Length, fit: B41FitClass) per "ASME B4.1:1967-R2020#Table-1"
pkg.asme.fits_b4.b41_rc4_positive_clearance(nominal: Length) per asme_b4_1_1967.clause("Table-1")
pkg.asme.fits_b4.b41_lc1_non_negative_clearance(nominal: Length) per "ASME B4.1:1967-R2020#Table-2"
pkg.asme.fits_b4.b41_lt3_is_transition(nominal: Length) per "ASME B4.1:1967-R2020#Table-3"
pkg.asme.fits_b4.b41_ln2_is_interference(nominal: Length) per "ASME B4.1:1967-R2020#Table-4"
pkg.asme.fits_b4.b41_fn5_is_interference(nominal: Length) per "ASME B4.1:1967-R2020#Table-5"
pkg.asme.fits_b4.b41_max_ge_min_rc4(nominal: Length in 1 mm..120 mm) per "ASME B4.1:1967-R2020#Table-1"
pkg.asme.fits_b4.b41_fn5_interference_negative(nominal: Length in 1 mm..120 mm) per "ASME B4.1:1967-R2020#Table-5"
pkg.asme.fits_b4.AsmeB41FitSpec per "ASME B4.1:1967-R2020#Table-1"
pkg.asme.piping_b31.B31MaterialGroup {FerriticSteel, AusteniticSteel, OtherDuctile, CastIron}
pkg.asme.piping_b31.B31WeldType {Seamless, EfwDouble100Rt, EfwSpotRt, EfwNoRt, Erw}
pkg.asme.piping_b31.FlangeClassB165 {Class150, Class300, Class600, Class900, Class1500}
pkg.asme.piping_b31.FlangeMaterialB165 {CarbonSteelA105, Stainless316}
pkg.asme.piping_b31.asme_b31_3_2022: NormStandard
pkg.asme.piping_b31.asme_b16_5_2020: NormStandard
pkg.asme.piping_b31.b31_y_coefficient(mat: B31MaterialGroup, temp_c: Ratio) -> Ratio
pkg.asme.piping_b31.b31_weld_quality_e(weld: B31WeldType) -> Ratio
pkg.asme.piping_b31.b31_pressure_design_thickness(p: Pressure, od: Length, s: Stress, e: Ratio, w: Ratio, y: Ratio) -> Length
pkg.asme.piping_b31.b31_min_required_thickness(t_press: Length, corrosion_allow: Length, mech_allow: Length) -> Length
pkg.asme.piping_b31.b31_nominal_wall_seamless(t_min: Length) -> Length
pkg.asme.piping_b31.b31_nominal_wall_with_tol(t_min: Length, mill_tol: Ratio) -> Length
pkg.asme.piping_b31.b31_mawp_from_nominal(t_nom: Length, ca: Length, mill_tol: Ratio, od: Length, s: Stress, e: Ratio, w: Ratio, y: Ratio) -> Pressure
pkg.asme.piping_b31.b31_cycle_factor_f(cycles: Ratio) -> Ratio
pkg.asme.piping_b31.b31_allowable_expansion_stress(f: Ratio, sc: Stress, sh: Stress) -> Stress
pkg.asme.piping_b31.b31_allowable_expansion_liberal(f: Ratio, sc: Stress, sh: Stress, sl: Stress) -> Stress
pkg.asme.piping_b31.b31_hydro_test_pressure(p_design: Pressure, st: Stress, s_design: Stress) -> Pressure
pkg.asme.piping_b31.b165_class_number(cls: FlangeClassB165) -> Ratio
pkg.asme.piping_b31.b165_ambient_rating(cls: FlangeClassB165, mat: FlangeMaterialB165) -> Pressure
pkg.asme.piping_b31.b165_rating_200c(cls: FlangeClassB165, mat: FlangeMaterialB165) -> Pressure
pkg.asme.piping_b31.b165_rating_300c(cls: FlangeClassB165, mat: FlangeMaterialB165) -> Pressure
pkg.asme.piping_b31.b165_rating_400c(cls: FlangeClassB165, mat: FlangeMaterialB165) -> Pressure
pkg.asme.piping_b31.b165_temp_rating(cls: FlangeClassB165, mat: FlangeMaterialB165, temp_c: Ratio) -> Pressure
pkg.asme.piping_b31.b165_shell_test_pressure(cls: FlangeClassB165, mat: FlangeMaterialB165) -> Pressure
pkg.asme.piping_b31.b165_min_bolt_circle(bore_d: Length, gasket_od: Length, bolt_d: Length) -> Length
pkg.asme.piping_b31.b165_gasket_seating_load(gasket_mean_d: Length, eff_width_b: Length, seating_y: Stress) -> Force
pkg.asme.piping_b31.b165_operating_bolt_load(p: Pressure, gasket_mean_d: Length, eff_width_b: Length, gasket_m: Ratio) -> Force
pkg.asme.piping_b31.b31_nominal_wall_adequate(t_nom: Length, p: Pressure, od: Length, s: Stress, e: Ratio, w: Ratio, y: Ratio, ca: Length) per asme_b31_3_2022.clause("304.1.2")
pkg.asme.piping_b31.b31_mill_tol_enforced(t_nom: Length, t_min: Length) per "ASME B31.3:2022#304.1.2"
pkg.asme.piping_b31.b31_expansion_range_ok(se_calc: Stress, cycles: Ratio, sc: Stress, sh: Stress) per asme_b31_3_2022.clause("302.3.5")
pkg.asme.piping_b31.b31_hydro_test_meets_min(p_test: Pressure, p_design: Pressure, st: Stress, s_design: Stress) per "ASME B31.3:2022#345.4.2"
pkg.asme.piping_b31.b165_rating_adequate(op_p: Pressure, cls: FlangeClassB165, mat: FlangeMaterialB165, temp_c: Ratio) per asme_b16_5_2020.clause("Table-2-1.1")
pkg.asme.piping_b31.b165_bolt_circle_clears_gasket(pcd: Length, bore_d: Length, gasket_od: Length, bolt_d: Length) per "ASME B16.5:2020#6.4"
pkg.asme.piping_b31.b165_gasket_seated(bolt_force: Force, gasket_mean_d: Length, eff_width_b: Length, seating_y: Stress) per "ASME B16.5:2020#6.4"
pkg.asme.piping_b31.b31_seamless_exceeds_min(t_min: Length in 1 mm..40 mm) per "ASME B31.3:2022#304.1.2"
pkg.asme.piping_b31.b31_y_bounded(temp_c: Ratio in 0..650) per "ASME B31.3:2022#Table-304.1.1"
pkg.asme.piping_b31.b165_temp_derates_a105(t_hot: Ratio in 201..400) per "ASME B16.5:2020#Table-2-1.1"
pkg.asme.piping_b31.AsmeB313PipingSpec per "ASME B31.3:2022#304.1.2"
pkg.asme.piping_b31.AsmeB165FlangeSpec per "ASME B16.5:2020#Table-2-1.1"
pkg.asme.shafts_keys_b17.KeySizeB17 {K1_8, K3_16, K1_4, K5_16, K3_8, K1_2, K5_8, K3_4, K7_8, K1, K1_1_4, K1_1_2}
pkg.asme.shafts_keys_b17.KeyProfile {Square, Rectangular}
pkg.asme.shafts_keys_b17.SurfaceFinishB106 {Ground, MachinedColdDrawn, HotRolled, AsForged}
pkg.asme.shafts_keys_b17.LoadTypeB106 {Bending, Axial, Torsion}
pkg.asme.shafts_keys_b17.ReliabilityLevel {Pct50, Pct90, Pct95, Pct99, Pct99_9}
pkg.asme.shafts_keys_b17.asme_b17_1_r2018: NormStandard
pkg.asme.shafts_keys_b17.asme_b106_1m_1985: NormStandard
pkg.asme.shafts_keys_b17.b17_in_to_mm(inches: Ratio) -> Length
pkg.asme.shafts_keys_b17.b17_key_width_in(sz: KeySizeB17) -> Ratio
pkg.asme.shafts_keys_b17.b17_rect_height_in(sz: KeySizeB17) -> Ratio
pkg.asme.shafts_keys_b17.b17_max_shaft_dia_in(sz: KeySizeB17) -> Ratio
pkg.asme.shafts_keys_b17.b17_key_width_mm(sz: KeySizeB17) -> Length
pkg.asme.shafts_keys_b17.b17_key_height_mm(sz: KeySizeB17, prof: KeyProfile) -> Length
pkg.asme.shafts_keys_b17.b17_max_shaft_dia_mm(sz: KeySizeB17) -> Length
pkg.asme.shafts_keys_b17.b17_keyseat_depth_shaft(key_h: Length) -> Length
pkg.asme.shafts_keys_b17.b17_keyseat_depth_hub(key_h: Length, clearance: Length) -> Length
pkg.asme.shafts_keys_b17.b17_tangential_force(torque: Torque, shaft_d: Length) -> Force
pkg.asme.shafts_keys_b17.b17_key_shear_stress(torque: Torque, shaft_d: Length, key_w: Length, key_l: Length) -> Stress
pkg.asme.shafts_keys_b17.b17_key_crushing_stress(torque: Torque, shaft_d: Length, key_h: Length, key_l: Length) -> Stress
pkg.asme.shafts_keys_b17.b17_min_key_len_shear(torque: Torque, shaft_d: Length, key_w: Length, allow_shear: Stress) -> Length
pkg.asme.shafts_keys_b17.b17_min_key_len_crush(torque: Torque, shaft_d: Length, key_h: Length, allow_bear: Stress) -> Length
pkg.asme.shafts_keys_b17.b106_ka_surface(finish: SurfaceFinishB106, sut: Stress) -> Ratio
pkg.asme.shafts_keys_b17.b106_kb_size(dia: Length) -> Ratio
pkg.asme.shafts_keys_b17.b106_kc_load(load: LoadTypeB106) -> Ratio
pkg.asme.shafts_keys_b17.b106_kd_temperature(temp_c: Ratio) -> Ratio
pkg.asme.shafts_keys_b17.b106_ke_reliability(reliability: ReliabilityLevel) -> Ratio
pkg.asme.shafts_keys_b17.b106_base_endurance(sut: Stress) -> Stress
pkg.asme.shafts_keys_b17.b106_corrected_endurance(se_prime: Stress, ka: Ratio, kb: Ratio, kc: Ratio, kd: Ratio, ke: Ratio) -> Stress
pkg.asme.shafts_keys_b17.b106_goodman_sf(sigma_a: Stress, sigma_m: Stress, se: Stress, sut: Stress) -> Ratio
pkg.asme.shafts_keys_b17.b106_soderberg_sf(sigma_a: Stress, sigma_m: Stress, se: Stress, sy: Stress) -> Ratio
pkg.asme.shafts_keys_b17.b106_goodman_min_dia(m_alt: Torque, t_mean: Torque, kf: Ratio, kfs: Ratio, se: Stress, sut: Stress, sf: Ratio) -> Length
pkg.asme.shafts_keys_b17.b106_critical_speed_ratio(op_speed: AngularVelocity, crit_speed: AngularVelocity) -> Ratio
pkg.asme.shafts_keys_b17.b106_whirl_speed_ok(op_speed: AngularVelocity, crit_speed: AngularVelocity) -> Bool
pkg.asme.shafts_keys_b17.b17_width_gt_rect_height(sz: KeySizeB17) per asme_b17_1_r2018.clause("Table-1")
pkg.asme.shafts_keys_b17.b17_key_shear_adequate(torque: Torque, shaft_d: Length, key_w: Length, key_l: Length, allow_shear: Stress) per "ASME B17.1:1967-R2018#Table-1"
pkg.asme.shafts_keys_b17.b17_key_crush_adequate(torque: Torque, shaft_d: Length, key_h: Length, key_l: Length, allow_bear: Stress) per "ASME B17.1:1967-R2018#Table-1"
pkg.asme.shafts_keys_b17.b17_key_len_meets_min(key_l: Length, torque: Torque, shaft_d: Length, key_w: Length, key_h: Length, allow_shear: Stress, allow_bear: Stress) per asme_b17_1_r2018.clause("Table-1")
pkg.asme.shafts_keys_b17.b106_goodman_adequate(sigma_a: Stress, sigma_m: Stress, se: Stress, sut: Stress, sf_min: Ratio) per asme_b106_1m_1985.clause("3.2")
pkg.asme.shafts_keys_b17.b106_soderberg_adequate(sigma_a: Stress, sigma_m: Stress, se: Stress, sy: Stress, sf_min: Ratio) per "ASME B106.1M:1985#3.2"
pkg.asme.shafts_keys_b17.b106_whirl_margin_safe(op_speed: AngularVelocity, crit_speed: AngularVelocity) per "ASME B106.1M:1985#4.1"
pkg.asme.shafts_keys_b17.b17_square_ge_rect_key_height(sz_w: Ratio in 0.125..1.5) per "ASME B17.1:1967-R2018#Table-1"
pkg.asme.shafts_keys_b17.b106_soderberg_conservative(sa: Stress in 10 MPa..150 MPa, sm: Stress in 10 MPa..150 MPa, se: Stress in 150 MPa..350 MPa, sy: Stress in 300 MPa..600 MPa) per "ASME B106.1M:1985#3.2"
pkg.asme.shafts_keys_b17.b106_marin_reduces_endurance(sut: Stress in 400 MPa..1200 MPa, d: Length in 12 mm..120 mm) per "ASME B106.1M:1985#3.1"
pkg.asme.shafts_keys_b17.AsmeB17KeySpec per "ASME B17.1:1967-R2018#Table-1"
pkg.asme.shafts_keys_b17.AsmeB106ShaftFatigueSpec per "ASME B106.1M:1985#3.2"
pkg.asme.springs_welds.ShcsSizeB183 {No4, No6, No8, No10, In1_4, In5_16, In3_8, In7_16, In1_2, In5_8, In3_4, In7_8, In1}
pkg.asme.springs_welds.HoleFitClass {CloseFit, NormalFit}
pkg.asme.springs_welds.WeldElectrode {E60XX, E70XX, E80XX, E90XX, E100XX}
pkg.asme.springs_welds.WeldJointType {Fillet, CjpGroove}
pkg.asme.springs_welds.SpringEndType {Plain, PlainGround, Squared, SquaredGround}
pkg.asme.springs_welds.asme_b18_3_2012: NormStandard
pkg.asme.springs_welds.aws_d1_1_2020: NormStandard
pkg.asme.springs_welds.asme_bpvc_ix_2023: NormStandard
pkg.asme.springs_welds.sae_hs795_2017: NormStandard
pkg.asme.springs_welds.b183_in_to_mm(inches: Ratio) -> Length
pkg.asme.springs_welds.b183_nominal_dia_in(sz: ShcsSizeB183) -> Ratio
pkg.asme.springs_welds.b183_head_dia_max_in(sz: ShcsSizeB183) -> Ratio
pkg.asme.springs_welds.b183_counterbore_dia_in(sz: ShcsSizeB183) -> Ratio
pkg.asme.springs_welds.b183_clearance_hole_in(sz: ShcsSizeB183, fit: HoleFitClass) -> Ratio
pkg.asme.springs_welds.b183_nominal_dia_mm(sz: ShcsSizeB183) -> Length
pkg.asme.springs_welds.b183_head_dia_mm(sz: ShcsSizeB183) -> Length
pkg.asme.springs_welds.b183_head_height_mm(sz: ShcsSizeB183) -> Length
pkg.asme.springs_welds.b183_counterbore_dia_mm(sz: ShcsSizeB183) -> Length
pkg.asme.springs_welds.b183_clearance_hole_mm(sz: ShcsSizeB183, fit: HoleFitClass) -> Length
pkg.asme.springs_welds.aws_electrode_fexx(el: WeldElectrode) -> Stress
pkg.asme.springs_welds.aws_fillet_allowable_shear(el: WeldElectrode) -> Stress
pkg.asme.springs_welds.aws_fillet_throat(leg: Length) -> Length
pkg.asme.springs_welds.aws_fillet_shear_stress(load: Force, leg: Length, weld_len: Length) -> Stress
pkg.asme.springs_welds.aws_min_fillet_leg(thickest_plate: Length) -> Length
pkg.asme.springs_welds.aws_cjp_allowable_shear(base_yield: Stress) -> Stress
pkg.asme.springs_welds.bpvc_ix_max_qualified_t(test_coupon_t: Length) -> Length
pkg.asme.springs_welds.spring_index(mean_d: Length, wire_d: Length) -> Ratio
pkg.asme.springs_welds.spring_wahl_factor(c: Ratio) -> Ratio
pkg.asme.springs_welds.spring_bergstrasser_factor(c: Ratio) -> Ratio
pkg.asme.springs_welds.spring_shear_stress(load: Force, mean_d: Length, wire_d: Length) -> Stress
pkg.asme.springs_welds.spring_total_coils(active_coils: Ratio, ends: SpringEndType) -> Ratio
pkg.asme.springs_welds.spring_solid_height(active_coils: Ratio, wire_d: Length, ends: SpringEndType) -> Length
pkg.asme.springs_welds.spring_deflection(load: Force, mean_d: Length, wire_d: Length, active_coils: Ratio, shear_mod: Stress) -> Length
pkg.asme.springs_welds.spring_slenderness(free_len: Length, mean_d: Length) -> Ratio
pkg.asme.springs_welds.spring_shut_clearance(free_len: Length, deflection: Length, solid_h: Length) -> Length
pkg.asme.springs_welds.b183_counterbore_clears_head(sz: ShcsSizeB183) per asme_b18_3_2012.clause("Table-1A")
pkg.asme.springs_welds.b183_normal_ge_close_hole(sz: ShcsSizeB183) per "ASME B18.3:2012#Table-1A"
pkg.asme.springs_welds.aws_fillet_leg_ok(leg: Length, thickest_plate: Length) per aws_d1_1_2020.clause("Table-5.8")
pkg.asme.springs_welds.aws_fillet_shear_ok(load: Force, leg: Length, weld_len: Length, el: WeldElectrode) per "AWS D1.1:2020#Table-2.3"
pkg.asme.springs_welds.bpvc_ix_thickness_qualified(prod_t: Length, test_coupon_t: Length) per asme_bpvc_ix_2023.clause("QW-451")
pkg.asme.springs_welds.spring_index_in_range(mean_d: Length, wire_d: Length) per sae_hs795_2017.clause("4.2")
pkg.asme.springs_welds.spring_no_solid_clash(free_len: Length, deflection: Length, active_coils: Ratio, wire_d: Length, ends: SpringEndType) per "SAE HS-795:2017#4.4"
pkg.asme.springs_welds.spring_buckling_ok(free_len: Length, mean_d: Length) per "SAE HS-795:2017#4.6"
pkg.asme.springs_welds.b183_head_exceeds_nominal(sz: ShcsSizeB183) per "ASME B18.3:2012#Table-1A"
pkg.asme.springs_welds.aws_e70_beats_e60(leg: Length in 3.2 mm..12 mm, weld_len: Length in 25 mm..200 mm) per "AWS D1.1:2020#Table-2.3"
pkg.asme.springs_welds.spring_wahl_always_gt_one(c: Ratio in 4.0..12.0) per "SAE HS-795:2017#4.2"
pkg.asme.springs_welds.AsmeB183FastenerSpec per "ASME B18.3:2012#Table-1A"
pkg.asme.springs_welds.AwsD11WeldSpec per "AWS D1.1:2020#Table-2.3"
pkg.asme.springs_welds.HelicalSpringSpec per "SAE HS-795:2017#4.2"
pkg.asme.threads_b1.UnifiedSeries {Unc, Unf}
pkg.asme.threads_b1.UnifiedSize {No4, No6, No8, No10, In1_4, In5_16, In3_8, In7_16, In1_2, In5_8, In3_4, In7_8, In1, In1_1_8, In1_1_4, In1_3_8, In1_1_2}
pkg.asme.threads_b1.ThreadClass {Class1A, Class2A, Class3A, Class1B, Class2B, Class3B}
pkg.asme.threads_b1.EngagementSubstrate {Steel, CastIron, Aluminum}
pkg.asme.threads_b1.asme_b1_1_2019: NormStandard
pkg.asme.threads_b1.asme_b18_2_1_2012: NormStandard
pkg.asme.threads_b1.inch_to_mm(inches: Ratio) -> Length
pkg.asme.threads_b1.b11_major_dia_in(size: UnifiedSize) -> Ratio
pkg.asme.threads_b1.b11_major_dia_mm(size: UnifiedSize) -> Length
pkg.asme.threads_b1.b11_tpi(size: UnifiedSize, series: UnifiedSeries) -> Ratio
pkg.asme.threads_b1.b11_tpi_to_pitch(tpi: Ratio) -> Length
pkg.asme.threads_b1.b11_basic_height_h(pitch: Length) -> Length
pkg.asme.threads_b1.b11_basic_pitch_dia(major_dia: Length, pitch: Length) -> Length
pkg.asme.threads_b1.b11_basic_minor_dia(major_dia: Length, pitch: Length) -> Length
pkg.asme.threads_b1.b11_tensile_stress_area(major_dia: Length, pitch: Length) -> Area
pkg.asme.threads_b1.b11_tap_drill_dia_75pct(major_dia: Length, pitch: Length) -> Length
pkg.asme.threads_b1.b11_is_external_class(cls: ThreadClass) -> Bool
pkg.asme.threads_b1.b11_is_internal_class(cls: ThreadClass) -> Bool
pkg.asme.threads_b1.b11_class_tolerance_factor(cls: ThreadClass) -> Ratio
pkg.asme.threads_b1.b11_class_has_allowance(cls: ThreadClass) -> Bool
pkg.asme.threads_b1.b1821_hex_width_across_flats(size: UnifiedSize) -> Length
pkg.asme.threads_b1.b1821_hex_head_height(size: UnifiedSize) -> Length
pkg.asme.threads_b1.b11_min_engagement_factor(substrate: EngagementSubstrate) -> Ratio
pkg.asme.threads_b1.b11_min_thread_engagement(major_dia: Length, substrate: EngagementSubstrate) -> Length
pkg.asme.threads_b1.b11_thread_order_valid(major_dia: Length, pitch: Length) per "ASME B1.1-2019#8.2"
pkg.asme.threads_b1.b11_engagement_steel_ok(engaged_len: Length, major_dia: Length) per asme_b1_1_2019.clause("8.2")
pkg.asme.threads_b1.b11_engagement_aluminum_ok(engaged_len: Length, major_dia: Length) per "ASME B1.1-2019#8.2"
pkg.asme.threads_b1.b11_class_pair_compatible(ext_cls: ThreadClass, int_cls: ThreadClass) per asme_b1_1_2019.clause("6.2")
pkg.asme.threads_b1.b1821_hex_flats_exceeds_shank(size: UnifiedSize) per asme_b18_2_1_2012.clause("Table-1")
pkg.asme.threads_b1.b11_unf_finer_than_unc(tpi_unc: Ratio in 6..40, delta: Ratio in 2..12) per "ASME B1.1-2019#Table-2"
pkg.asme.threads_b1.b11_pitch_positive(tpi: Ratio in 6..48) per "ASME B1.1-2019#8.2"
pkg.asme.threads_b1.AsmeB11ThreadSpec per "ASME B1.1-2019#8.2"
pkg.asme.y14_5_gdt.Y145Projection {ThirdAngle, FirstAngleOverride}
pkg.asme.y14_5_gdt.Y145MaterialRule {RfsDefault, MmcExplicit, LmcExplicit}
pkg.asme.y14_5_gdt.Y145CompositeTier {Pltzf, Frtzf}
pkg.asme.y14_5_gdt.Y145FeatureKind {InternalHole, ExternalShaft}
pkg.asme.y14_5_gdt.asme_y14_5_gdt_std: NormStandard
pkg.asme.y14_5_gdt.asme_y14_3_2012: NormStandard
pkg.asme.y14_5_gdt.AsmeY143Drawing: DrawingCode
pkg.asme.y14_5_gdt.y145_default_projection() -> Y145Projection
pkg.asme.y14_5_gdt.y145_default_material_rule() -> Y145MaterialRule
pkg.asme.y14_5_gdt.y145_rule1_perfect_form_limit(mmc_size: Length) -> Length
pkg.asme.y14_5_gdt.y145_rule1_form_allowance(kind: Y145FeatureKind, actual_size: Length, mmc_size: Length) -> Length
pkg.asme.y14_5_gdt.y145_rfs_bonus_allowance(rule: Y145MaterialRule, kind: Y145FeatureKind, actual_size: Length, mmc_size: Length, lmc_size: Length) -> Length
pkg.asme.y14_5_gdt.y145_bonus_position_tol(base_tol: Length, rule: Y145MaterialRule, kind: Y145FeatureKind, actual_size: Length, mmc_size: Length, lmc_size: Length) -> Length
pkg.asme.y14_5_gdt.y145_virtual_condition_mmc(kind: Y145FeatureKind, mmc_size: Length, geom_tol: Length) -> Length
pkg.asme.y14_5_gdt.y145_virtual_condition_lmc(kind: Y145FeatureKind, lmc_size: Length, geom_tol: Length) -> Length
pkg.asme.y14_5_gdt.y145_resultant_condition(kind: Y145FeatureKind, rule: Y145MaterialRule, lmc_size: Length, mmc_size: Length, geom_tol: Length) -> Length
pkg.asme.y14_5_gdt.y145_composite_pos_valid(pltzf_tol: Length, frtzf_tol: Length) -> Bool
pkg.asme.y14_5_gdt.y145_composite_tier_tol(tier: Y145CompositeTier, pltzf_tol: Length, frtzf_tol: Length) -> Length
pkg.asme.y14_5_gdt.y145_projected_zone_min_height(mating_max_thickness: Length, washer_allowance: Length) -> Length
pkg.asme.y14_5_gdt.y145_floating_fastener_pos_tol(hole_mmc: Length, fastener_max: Length) -> Length
pkg.asme.y14_5_gdt.y145_fixed_fastener_pos_tol(hole_mmc: Length, fastener_max: Length) -> Length
pkg.asme.y14_5_gdt.y145_rule1_envelope_bounded(form_error: Length, kind: Y145FeatureKind, actual_size: Length, mmc_size: Length) per "ASME Y14.5-2018#5.8.1"
pkg.asme.y14_5_gdt.y145_rule2_rfs_zero_bonus(kind: Y145FeatureKind, actual_size: Length, mmc_size: Length, lmc_size: Length) per asme_y14_5_gdt_std.clause("5.8.2")
pkg.asme.y14_5_gdt.y145_composite_frtzf_within_pltzf(pltzf_tol: Length, frtzf_tol: Length) per "ASME Y14.5-2018#10.5.1"
pkg.asme.y14_5_gdt.y145_projected_zone_covers_mate(zone_height: Length, mating_max_thickness: Length) per "ASME Y14.5-2018#5.9.5"
pkg.asme.y14_5_gdt.y145_third_angle_projection(proj: Y145Projection) per "ASME Y14.3-2012#3.1"
pkg.asme.y14_5_gdt.y145_vc_hole_positive(mmc_hole: Length, geom_tol: Length) per asme_y14_5_gdt_std.clause("5.10.2")
pkg.asme.y14_5_gdt.y145_vc_mmc_hole_le_mmc(mmc_hole: Length in 5 mm..200 mm, geom_tol: Length in 0 mm..2 mm) per "ASME Y14.5-2018#5.10.2"
pkg.asme.y14_5_gdt.y145_vc_mmc_shaft_ge_mmc(mmc_shaft: Length in 5 mm..200 mm, geom_tol: Length in 0 mm..2 mm) per "ASME Y14.5-2018#5.10.2"
pkg.asme.y14_5_gdt.y145_rfs_gives_zero_bonus(actual_size: Length in 10 mm..50 mm, mmc_size: Length in 10 mm..50 mm, lmc_size: Length in 10 mm..50 mm) per "ASME Y14.5-2018#5.8.2"
pkg.asme.y14_5_gdt.AsmeY145DeltaSpec per "ASME Y14.5-2018#5.8"
pkg.tcvn.bridges.TcvnBridgeId {Tcvn2244Iso286, Tcvn13700Iso10218, Tcvn7583Iso128, Tcvn7284Iso3098, Tcvn2261Iso2491, Qcvn09Iec61000}
pkg.tcvn.bridges.TcvnAdoptionMode {IdenticalAdoption, ModifiedWithDelta}
pkg.tcvn.bridges.Tcvn2244ToIso286: StandardBridge
pkg.tcvn.bridges.Tcvn13700ToIso10218: StandardBridge
pkg.tcvn.bridges.Tcvn7583ToIso128: StandardBridge
pkg.tcvn.bridges.Tcvn7284ToIso3098: StandardBridge
pkg.tcvn.bridges.Tcvn2261ToIso2491: StandardBridge
pkg.tcvn.bridges.Qcvn09ToIec61000: StandardBridge
pkg.tcvn.bridges.tcvn_bridge_lossless(id: TcvnBridgeId) -> Bool
pkg.tcvn.bridges.tcvn_bridge_adoption_mode(id: TcvnBridgeId) -> TcvnAdoptionMode
pkg.tcvn.bridges.tcvn_bridge_requires_delta(id: TcvnBridgeId) -> Bool
pkg.tcvn.bridges.tcvn_bridge_source_code(id: TcvnBridgeId) -> Text
pkg.tcvn.bridges.tcvn_bridge_target_code(id: TcvnBridgeId) -> Text
pkg.tcvn.bridges.tcvn_2244_lossless_iso_286(lossless_flag: Bool) per "TCVN 2244:1999#1"
pkg.tcvn.bridges.tcvn_13700_lossless_iso_10218(lossless_flag: Bool) per "TCVN 13700:2023#1"
pkg.tcvn.bridges.tcvn_7583_delta_required(delta_flag: Bool) per "TCVN 7583-1:2006#1"
pkg.tcvn.bridges.tcvn_7284_lossless_iso_3098(lossless_flag: Bool) per "TCVN 7284-0:2003#1"
pkg.tcvn.bridges.tcvn_2261_lossless_iso_2491(lossless_flag: Bool) per "TCVN 2261:1977#1"
pkg.tcvn.bridges.qcvn_09_lossless_iec_61000(lossless_flag: Bool) per "QCVN 09:2019-BKHCN#1"
pkg.tcvn.bridges.tcvn_bridge_delta_complement_7583() per "TCVN 7583-1:2006#1"
pkg.tcvn.bridges.tcvn_bridge_identical_no_delta() per "TCVN 2244:1999#1"
pkg.tcvn.bridges.TcvnInternationalBridgeSpec per "TCVN 2244:1999#1"
pkg.tcvn.cranes_conveyors.TcvnCraneDutyGroup {M1, M2, M3, M4, M5, M6, M7, M8}
pkg.tcvn.cranes_conveyors.TcvnLoadHazardClass {NormalLoad, MoltenOrHazardous}
pkg.tcvn.cranes_conveyors.TcvnBeltConstruction {TextileEP, SteelCordST}
pkg.tcvn.cranes_conveyors.tcvn_4244_2005: NormStandard
pkg.tcvn.cranes_conveyors.qcvn_07_2012_bldtbxh: NormStandard
pkg.tcvn.cranes_conveyors.tcvn_4244_drum_to_rope_ratio(group: TcvnCraneDutyGroup) -> Ratio
pkg.tcvn.cranes_conveyors.tcvn_4244_sheave_to_rope_ratio(group: TcvnCraneDutyGroup) -> Ratio
pkg.tcvn.cranes_conveyors.tcvn_4244_min_drum_diameter(rope_d: Length, group: TcvnCraneDutyGroup) -> Length
pkg.tcvn.cranes_conveyors.tcvn_4244_min_sheave_diameter(rope_d: Length, group: TcvnCraneDutyGroup) -> Length
pkg.tcvn.cranes_conveyors.tcvn_4244_dynamic_load_factor(group: TcvnCraneDutyGroup) -> Ratio
pkg.tcvn.cranes_conveyors.tcvn_4244_design_hoist_load(rated_load: Force, group: TcvnCraneDutyGroup) -> Force
pkg.tcvn.cranes_conveyors.tcvn_4244_brake_sf_min(group: TcvnCraneDutyGroup, hazard: TcvnLoadHazardClass) -> Ratio
pkg.tcvn.cranes_conveyors.tcvn_4244_min_brake_torque(load_torque: Torque, group: TcvnCraneDutyGroup, hazard: TcvnLoadHazardClass) -> Torque
pkg.tcvn.cranes_conveyors.qcvn_07_static_proof_ratio() -> Ratio
pkg.tcvn.cranes_conveyors.qcvn_07_dynamic_proof_ratio() -> Ratio
pkg.tcvn.cranes_conveyors.qcvn_07_rail_wheel_hertz_stress(wheel_load: Force, modulus_e: Stress, eff_width: Length, wheel_radius: Length) -> Stress
pkg.tcvn.cranes_conveyors.qcvn_07_wheel_contact_stress_allow(group: TcvnCraneDutyGroup) -> Stress
pkg.tcvn.cranes_conveyors.qcvn_07_conveyor_belt_sf_min(belt: TcvnBeltConstruction) -> Ratio
pkg.tcvn.cranes_conveyors.qcvn_07_conveyor_allow_tension(breaking_tension: Force, belt: TcvnBeltConstruction) -> Force
pkg.tcvn.cranes_conveyors.qcvn_07_conveyor_wrap_ratio_max(friction_mu: Ratio, wrap_angle: Angle) -> Ratio
pkg.tcvn.cranes_conveyors.qcvn_07_conveyor_max_tight_tension(slack_tension: Force, friction_mu: Ratio, wrap_angle: Angle) -> Force
pkg.tcvn.cranes_conveyors.tcvn_4244_drum_ratio_ok(drum_d: Length, rope_d: Length, group: TcvnCraneDutyGroup) per tcvn_4244_2005.clause("5.2.3")
pkg.tcvn.cranes_conveyors.tcvn_4244_sheave_ratio_ok(sheave_d: Length, rope_d: Length, group: TcvnCraneDutyGroup) per tcvn_4244_2005.clause("5.2.4")
pkg.tcvn.cranes_conveyors.tcvn_4244_dynamic_factor_ok(phi: Ratio, group: TcvnCraneDutyGroup) per tcvn_4244_2005.clause("4.1.2")
pkg.tcvn.cranes_conveyors.tcvn_4244_brake_sf_ok(sf: Ratio, group: TcvnCraneDutyGroup, hazard: TcvnLoadHazardClass) per tcvn_4244_2005.clause("5.4.1")
pkg.tcvn.cranes_conveyors.qcvn_07_wheel_hertz_ok(wheel_load: Force, modulus_e: Stress, eff_width: Length, wheel_radius: Length, group: TcvnCraneDutyGroup) per "QCVN 07:2012-BLDTBXH#2.1"
pkg.tcvn.cranes_conveyors.qcvn_07_static_proof_ok(test_load: Force, rated_load: Force) per "QCVN 07:2012-BLDTBXH#3.2"
pkg.tcvn.cranes_conveyors.qcvn_07_dynamic_proof_ok(test_load: Force, rated_load: Force) per "QCVN 07:2012-BLDTBXH#3.3"
pkg.tcvn.cranes_conveyors.qcvn_07_belt_tension_ok(tight_t: Force, breaking_t: Force, belt: TcvnBeltConstruction) per "QCVN 07:2012-BLDTBXH#4.1"
pkg.tcvn.cranes_conveyors.qcvn_07_belt_wrap_ok(tight_t: Force, slack_t: Force, friction_mu: Ratio, wrap_angle: Angle) per "QCVN 07:2012-BLDTBXH#4.2"
pkg.tcvn.cranes_conveyors.tcvn_4244_sheave_ge_drum(rope_d: Length in 6 mm..40 mm) per tcvn_4244_2005.clause("5.2.4")
pkg.tcvn.cranes_conveyors.qcvn_07_textile_sf_higher_than_steel(breaking_t: Force in 50 kN..500 kN) per "QCVN 07:2012-BLDTBXH#4.1"
pkg.tcvn.cranes_conveyors.TcvnCranesAndConveyorsSpec per "QCVN 07:2012-BLDTBXH#2.1"
pkg.tcvn.drafting_3821.TcvnSheetFormat {A0, A1, A2, A3, A4}
pkg.tcvn.drafting_3821.TcvnLineRole {FrameBorder, VisibleOutline, HiddenOrDimThin}
pkg.tcvn.drafting_3821.TcvnCalloutStyle {ShelfDot, LeaderArrow, CircleBalloon}
pkg.tcvn.drafting_3821.TcvnDecimalSep {Comma, Point}
pkg.tcvn.drafting_3821.TcvnKeywayFit {FreeN9h9, NormalJs9h9, TightP9h9}
pkg.tcvn.drafting_3821.TcvnProjectionMethod {FirstAngle, ThirdAngle}
pkg.tcvn.drafting_3821.tcvn_3821_2008: NormStandard
pkg.tcvn.drafting_3821.tcvn_7284_0_2003: NormStandard
pkg.tcvn.drafting_3821.tcvn_2261_1977: NormStandard
pkg.tcvn.drafting_3821.Tcvn3821Drawing: DrawingCode
pkg.tcvn.drafting_3821.tcvn_title_block_width() -> Length
pkg.tcvn.drafting_3821.tcvn_title_block_height() -> Length
pkg.tcvn.drafting_3821.tcvn_sheet_width(fmt: TcvnSheetFormat) -> Length
pkg.tcvn.drafting_3821.tcvn_sheet_height(fmt: TcvnSheetFormat) -> Length
pkg.tcvn.drafting_3821.tcvn_margin_left() -> Length
pkg.tcvn.drafting_3821.tcvn_margin_other() -> Length
pkg.tcvn.drafting_3821.tcvn_drawable_width(fmt: TcvnSheetFormat) -> Length
pkg.tcvn.drafting_3821.tcvn_drawable_height(fmt: TcvnSheetFormat) -> Length
pkg.tcvn.drafting_3821.tcvn_line_weight(role: TcvnLineRole) -> Length
pkg.tcvn.drafting_3821.tcvn_callout_shelf_height() -> Length
pkg.tcvn.drafting_3821.tcvn_callout_lattice_pitch() -> Length
pkg.tcvn.drafting_3821.tcvn_dim_first_offset() -> Length
pkg.tcvn.drafting_3821.tcvn_dim_row_step() -> Length
pkg.tcvn.drafting_3821.tcvn_dim_offset_at_row(row_index: Ratio) -> Length
pkg.tcvn.drafting_3821.tcvn_letter_height(fmt: TcvnSheetFormat) -> Length
pkg.tcvn.drafting_3821.tcvn_decimal_separator_symbol(sep: TcvnDecimalSep) -> Text
pkg.tcvn.drafting_3821.tcvn_callout_is_compliant(style: TcvnCalloutStyle) -> Bool
pkg.tcvn.drafting_3821.tcvn_2261_key_width(shaft_d: Length) -> Length
pkg.tcvn.drafting_3821.tcvn_2261_key_height(shaft_d: Length) -> Length
pkg.tcvn.drafting_3821.tcvn_2261_shaft_groove_depth(shaft_d: Length) -> Length
pkg.tcvn.drafting_3821.tcvn_2261_hub_groove_depth(shaft_d: Length) -> Length
pkg.tcvn.drafting_3821.tcvn_2261_keyway_fit_tag(fit: TcvnKeywayFit) -> Text
pkg.tcvn.drafting_3821.tcvn_2261_n9_width_tol(key_b: Length) -> Length
pkg.tcvn.drafting_3821.tcvn_2261_js9_half_tol(key_b: Length) -> Length
pkg.tcvn.drafting_3821.tcvn_title_block_frame_exact(width: Length, height: Length) per "TCVN 3821:2008#4.1"
pkg.tcvn.drafting_3821.tcvn_binding_margins_valid(left: Length, top: Length, right: Length, bottom: Length) per "TCVN 3821:2008#3.2"
pkg.tcvn.drafting_3821.tcvn_callout_shelf_dot_only(style: TcvnCalloutStyle, shelf_height: Length, lattice_pitch: Length) per "TCVN 3821:2008#5.3"
pkg.tcvn.drafting_3821.tcvn_dim_spacing_valid(first_offset: Length, row_step: Length) per "TCVN 7583-1:2006#7.2"
pkg.tcvn.drafting_3821.tcvn_line_weight_hierarchy(frame_w: Length, outline_w: Length, thin_w: Length) per "TCVN 7583-1:2006#4.2"
pkg.tcvn.drafting_3821.tcvn_projection_first_angle(proj: TcvnProjectionMethod) per "TCVN 7583-1:2006#5.1"
pkg.tcvn.drafting_3821.tcvn_decimal_comma_enforced(sep: TcvnDecimalSep) per "TCVN 3821:2008#6.1"
pkg.tcvn.drafting_3821.tcvn_letter_height_min(height: Length) per "TCVN 7284-0:2003#4.1"
pkg.tcvn.drafting_3821.tcvn_2261_keyway_clearance_sum(key_h: Length, t1: Length, t2: Length) per "TCVN 2261:1977#Table-1"
pkg.tcvn.drafting_3821.tcvn_key_groove_total_exceeds_height(shaft_d: Length in 6 mm..130 mm) per "TCVN 2261:1977#Table-1"
pkg.tcvn.drafting_3821.tcvn_dim_offset_monotonic(row_index: Ratio in 1..10) per "TCVN 7583-1:2006#7.2"
pkg.tcvn.drafting_3821.Tcvn3821DraftingSpec per "TCVN 3821:2008#4.1"
pkg.tcvn.electrical_qcvn.TcvnEarthingScheme {TN_S, TN_C_S, TT, IT}
pkg.tcvn.electrical_qcvn.TcvnConductorMetal {Copper, Aluminum}
pkg.tcvn.electrical_qcvn.TcvnCableInsulation {PVC70, XLPE90}
pkg.tcvn.electrical_qcvn.TcvnWorkshopEnv {DrySwitchroom, HumidDustyWorkshop, WashdownOutdoor, CoastalHeavyRain}
pkg.tcvn.electrical_qcvn.TcvnStarterCoordType {Type1, Type2}
pkg.tcvn.electrical_qcvn.tcvn_7447_4_41_2010: NormStandard
pkg.tcvn.electrical_qcvn.tcvn_7447_5_52_2010: NormStandard
pkg.tcvn.electrical_qcvn.tcvn_9385_2012: NormStandard
pkg.tcvn.electrical_qcvn.qcvn_12_2011_bxd: NormStandard
pkg.tcvn.electrical_qcvn.tcvn_7447_earth_loop_max(scheme: TcvnEarthingScheme) -> Resistance
pkg.tcvn.electrical_qcvn.tcvn_9385_lightning_ground_max(explosive_zone: Bool) -> Resistance
pkg.tcvn.electrical_qcvn.tcvn_7447_tropical_ambient_ref() -> Temp
pkg.tcvn.electrical_qcvn.tcvn_7447_temp_derating(ambient: Temp, ins: TcvnCableInsulation) -> Ratio
pkg.tcvn.electrical_qcvn.tcvn_7447_tropical_derating_40c(ins: TcvnCableInsulation) -> Ratio
pkg.tcvn.electrical_qcvn.tcvn_7447_metal_ampacity_factor(metal: TcvnConductorMetal) -> Ratio
pkg.tcvn.electrical_qcvn.tcvn_7447_derated_ampacity(base_ampacity: Current, ambient: Temp, ins: TcvnCableInsulation, metal: TcvnConductorMetal, grouping_k: Ratio) -> Current
pkg.tcvn.electrical_qcvn.tcvn_7447_voltage_drop_limit(is_power_circuit: Bool) -> Ratio
pkg.tcvn.electrical_qcvn.qcvn_12_min_ip_solid_digit(env: TcvnWorkshopEnv) -> Count
pkg.tcvn.electrical_qcvn.qcvn_12_min_ip_liquid_digit(env: TcvnWorkshopEnv) -> Count
pkg.tcvn.electrical_qcvn.qcvn_12_min_ip_code(env: TcvnWorkshopEnv) -> Text
pkg.tcvn.electrical_qcvn.qcvn_12_touch_voltage_limit_humid() -> Voltage
pkg.tcvn.electrical_qcvn.qcvn_12_overload_setpoint_min(motor_flc: Current) -> Current
pkg.tcvn.electrical_qcvn.qcvn_12_overload_setpoint_max(motor_flc: Current) -> Current
pkg.tcvn.electrical_qcvn.qcvn_12_magnetic_trip_min(motor_flc: Current) -> Current
pkg.tcvn.electrical_qcvn.qcvn_12_magnetic_trip_max(motor_flc: Current) -> Current
pkg.tcvn.electrical_qcvn.qcvn_12_min_breaking_capacity(fault_current: Current, coord: TcvnStarterCoordType) -> Current
pkg.tcvn.electrical_qcvn.tcvn_7447_earth_loop_ok(r_earth: Resistance, scheme: TcvnEarthingScheme) per tcvn_7447_4_41_2010.clause("411.4")
pkg.tcvn.electrical_qcvn.tcvn_9385_lightning_earth_ok(r_lightning: Resistance, explosive_zone: Bool) per tcvn_9385_2012.clause("5.4.2")
pkg.tcvn.electrical_qcvn.tcvn_7447_cable_ampacity_ok(load_i: Current, base_ampacity: Current, ambient: Temp, ins: TcvnCableInsulation, metal: TcvnConductorMetal, grouping_k: Ratio) per tcvn_7447_5_52_2010.clause("523.1")
pkg.tcvn.electrical_qcvn.tcvn_7447_voltage_drop_ok(drop_ratio: Ratio, is_power_circuit: Bool) per tcvn_7447_5_52_2010.clause("525")
pkg.tcvn.electrical_qcvn.qcvn_12_ip_rating_ok(solid_digit: Count, liquid_digit: Count, env: TcvnWorkshopEnv) per "QCVN 12:2011-BXD#2.3"
pkg.tcvn.electrical_qcvn.qcvn_12_humid_touch_voltage_ok(u_touch: Voltage) per "QCVN 12:2011-BXD#2.4"
pkg.tcvn.electrical_qcvn.qcvn_12_overload_setting_ok(i_set: Current, motor_flc: Current) per "QCVN 12:2011-BXD#2.6"
pkg.tcvn.electrical_qcvn.qcvn_12_magnetic_trip_ok(i_mag: Current, motor_flc: Current) per "QCVN 12:2011-BXD#2.6"
pkg.tcvn.electrical_qcvn.qcvn_12_breaking_capacity_ok(i_cu: Current, fault_current: Current, coord: TcvnStarterCoordType) per "QCVN 12:2011-BXD#2.6"
pkg.tcvn.electrical_qcvn.tcvn_7447_xlpe_exceeds_pvc_40c(base_a: Current in 10 A..200 A) per tcvn_7447_5_52_2010.clause("523.1")
pkg.tcvn.electrical_qcvn.tcvn_7447_copper_exceeds_alu_40c(base_a: Current in 10 A..200 A) per tcvn_7447_5_52_2010.clause("523.1")
pkg.tcvn.electrical_qcvn.TcvnElectricalTropicalSpec per "QCVN 12:2011-BXD#2.3"
pkg.tcvn.qcvn_safety.QcvnLiftingDuty {LightDuty, MediumDuty, HeavyDuty, PersonnelLift}
pkg.tcvn.qcvn_safety.QcvnElecProtectionClass {ClassI, ClassII, ClassIII}
pkg.tcvn.qcvn_safety.QcvnEmcEnvironment {Residential, Industrial}
pkg.tcvn.qcvn_safety.QcvnGuardApertureBand {FingerSlot, HandOpening, ArmOpening}
pkg.tcvn.qcvn_safety.qcvn_01_2008_bldtbxh: NormStandard
pkg.tcvn.qcvn_safety.qcvn_04_2009_bkhcn: NormStandard
pkg.tcvn.qcvn_safety.qcvn_09_2019_bkhcn: NormStandard
pkg.tcvn.qcvn_safety.qcvn_24_2016_byt: NormStandard
pkg.tcvn.qcvn_safety.qcvn_27_2016_byt: NormStandard
pkg.tcvn.qcvn_safety.Qcvn01PressureVessel: SafetyCode
pkg.tcvn.qcvn_safety.Qcvn01LiftingGear: SafetyCode
pkg.tcvn.qcvn_safety.qcvn_01_hydro_test_pressure(design_p: Pressure, hydro_factor: Ratio) -> Pressure
pkg.tcvn.qcvn_safety.qcvn_01_wire_rope_sf_min(duty: QcvnLiftingDuty) -> Ratio
pkg.tcvn.qcvn_safety.qcvn_01_wire_rope_allowable_load(min_breaking_load: Force, duty: QcvnLiftingDuty) -> Force
pkg.tcvn.qcvn_safety.qcvn_01_static_load_test_factor() -> Ratio
pkg.tcvn.qcvn_safety.qcvn_01_dynamic_load_test_factor() -> Ratio
pkg.tcvn.qcvn_safety.qcvn_04_min_insulation_resistance(cls: QcvnElecProtectionClass) -> Resistance
pkg.tcvn.qcvn_safety.qcvn_04_max_leakage_current(cls: QcvnElecProtectionClass) -> Current
pkg.tcvn.qcvn_safety.qcvn_04_max_earth_bond_resistance() -> Resistance
pkg.tcvn.qcvn_safety.qcvn_09_emc_margin_db(env: QcvnEmcEnvironment) -> Ratio
pkg.tcvn.qcvn_safety.qcvn_09_emc_max_emission_db(limit_db: Ratio, env: QcvnEmcEnvironment) -> Ratio
pkg.tcvn.qcvn_safety.qcvn_noise_limit_dba(shift_hours: Time) -> Ratio
pkg.tcvn.qcvn_safety.qcvn_vibration_hand_arm_limit() -> Accel
pkg.tcvn.qcvn_safety.qcvn_vibration_whole_body_limit() -> Accel
pkg.tcvn.qcvn_safety.qcvn_guard_min_safety_distance(band: QcvnGuardApertureBand) -> Length
pkg.tcvn.qcvn_safety.qcvn_01_hydro_factor_cap(factor: Ratio) per "QCVN 01:2008-BLDTBXH#4.3"
pkg.tcvn.qcvn_safety.qcvn_01_wire_rope_sf_cap(sf: Ratio) per "QCVN 01:2008-BLDTBXH#6.2"
pkg.tcvn.qcvn_safety.qcvn_04_insulation_ok(r_ins: Resistance, cls: QcvnElecProtectionClass) per "QCVN 04:2009-BKHCN#2.1"
pkg.tcvn.qcvn_safety.qcvn_04_leakage_ok(i_leak: Current, cls: QcvnElecProtectionClass) per "QCVN 04:2009-BKHCN#2.2"
pkg.tcvn.qcvn_safety.qcvn_04_earth_bond_ok(r_earth: Resistance) per "QCVN 04:2009-BKHCN#2.3"
pkg.tcvn.qcvn_safety.qcvn_09_emc_margin_ok(measured_db: Ratio, limit_db: Ratio, env: QcvnEmcEnvironment) per "QCVN 09:2019-BKHCN#2.2"
pkg.tcvn.qcvn_safety.qcvn_noise_cap_ok(level_dba: Ratio, shift_hours: Time) per "QCVN 24:2016-BYT#2.1"
pkg.tcvn.qcvn_safety.qcvn_vibration_hand_arm_ok(a_rms: Accel) per "QCVN 27:2016-BYT#2.1"
pkg.tcvn.qcvn_safety.qcvn_vibration_whole_body_ok(a_rms: Accel) per "QCVN 27:2016-BYT#2.2"
pkg.tcvn.qcvn_safety.qcvn_guard_clearance_ok(distance: Length, band: QcvnGuardApertureBand) per "TCVN 6720:2000#4.2"
pkg.tcvn.qcvn_safety.qcvn_01_hydro_exceeds_design(design_p: Pressure in 100 kPa..5 MPa, factor: Ratio in 1.25..2.0) per "QCVN 01:2008-BLDTBXH#4.3"
pkg.tcvn.qcvn_safety.qcvn_01_wire_rope_load_bounded(mbl: Force in 10 kN..500 kN) per "QCVN 01:2008-BLDTBXH#6.2"
pkg.tcvn.qcvn_safety.QcvnMandatorySafetySpec per "QCVN 01:2008-BLDTBXH#4.3"
pkg.tcvn.steel_5575.TcvnWeldElectrode {E42, E46, E50, E55}
pkg.tcvn.steel_5575.TcvnWeldProcess {ManualArc, SubmergedArcAuto, SemiAuto}
pkg.tcvn.steel_5575.TcvnWeldPosition {Flat, HorizontalVertical, Overhead}
pkg.tcvn.steel_5575.TcvnCastIronGrade {GX15_32, GX18_36, GX21_40}
pkg.tcvn.steel_5575.TcvnGearSteelGrade {C45, Cr40}
pkg.tcvn.steel_5575.TcvnHeatTreatMode {NormalizedTempered, SurfaceHardened}
pkg.tcvn.steel_5575.Tcvn5575MemberClass {MainColumn, SecondaryColumn, MainBrace, LightBrace, MainGirder, Purlin}
pkg.tcvn.steel_5575.tcvn_1659_1975: NormStandard
pkg.tcvn.steel_5575.tcvn_1766_1975: NormStandard
pkg.tcvn.steel_5575.tcvn_5575_gamma_m_thick(thickness: Length) -> Ratio
pkg.tcvn.steel_5575.tcvn_5575_design_f_thick(fy: Stress, thickness: Length) -> Stress
pkg.tcvn.steel_5575.tcvn_5575_weld_beta_f(process: TcvnWeldProcess, pos: TcvnWeldPosition) -> Ratio
pkg.tcvn.steel_5575.tcvn_5575_weld_beta_s(process: TcvnWeldProcess, pos: TcvnWeldPosition) -> Ratio
pkg.tcvn.steel_5575.tcvn_5575_weld_fwf(electrode: TcvnWeldElectrode) -> Stress
pkg.tcvn.steel_5575.tcvn_5575_weld_fws(fu_parent: Stress) -> Stress
pkg.tcvn.steel_5575.tcvn_5575_fillet_weld_cap_f(leg_h: Length, length_w: Length, beta_f: Ratio, fwf: Stress, gamma_c: Ratio) -> Force
pkg.tcvn.steel_5575.tcvn_5575_fillet_weld_cap_s(leg_h: Length, length_w: Length, beta_s: Ratio, fws: Stress, gamma_c: Ratio) -> Force
pkg.tcvn.steel_5575.tcvn_5575_fillet_weld_shear_cap(leg_h: Length, length_w: Length, process: TcvnWeldProcess, pos: TcvnWeldPosition, electrode: TcvnWeldElectrode, fu_parent: Stress, gamma_c: Ratio) -> Force
pkg.tcvn.steel_5575.tcvn_5575_member_slenderness_cap(cls: Tcvn5575MemberClass) -> Ratio
pkg.tcvn.steel_5575.tcvn_cast_iron_tensile_min(grade: TcvnCastIronGrade) -> Stress
pkg.tcvn.steel_5575.tcvn_cast_iron_bending_min(grade: TcvnCastIronGrade) -> Stress
pkg.tcvn.steel_5575.tcvn_cast_iron_compressive_min(grade: TcvnCastIronGrade) -> Stress
pkg.tcvn.steel_5575.tcvn_gear_steel_tensile_min(grade: TcvnGearSteelGrade) -> Stress
pkg.tcvn.steel_5575.tcvn_gear_steel_yield_min(grade: TcvnGearSteelGrade) -> Stress
pkg.tcvn.steel_5575.tcvn_gear_hb_min(mode: TcvnHeatTreatMode) -> Ratio
pkg.tcvn.steel_5575.tcvn_gear_hb_max(mode: TcvnHeatTreatMode) -> Ratio
pkg.tcvn.steel_5575.tcvn_gear_hrc_min(grade: TcvnGearSteelGrade) -> Ratio
pkg.tcvn.steel_5575.tcvn_gear_hrc_max(grade: TcvnGearSteelGrade) -> Ratio
pkg.tcvn.steel_5575.tcvn_5575_drift_cap(drift: Ratio) per "TCVN 5575:2012#Table-31"
pkg.tcvn.steel_5575.tcvn_5575_fillet_leg_bounds(leg_h: Length) per "TCVN 5575:2012#14.1.7"
pkg.tcvn.steel_5575.tcvn_5575_weld_length_min(length_w: Length, leg_h: Length) per "TCVN 5575:2012#14.1.8"
pkg.tcvn.steel_5575.tcvn_5575_member_slenderness_ok(lambda_val: Ratio, cls: Tcvn5575MemberClass) per "TCVN 5575:2012#Table-25"
pkg.tcvn.steel_5575.tcvn_cast_iron_compressive_ok(sigma_c: Stress, grade: TcvnCastIronGrade) per "TCVN 1659:1975#Table-1"
pkg.tcvn.steel_5575.tcvn_gear_hb_band_ok(hb: Ratio) per "TCVN 1766:1975#4.2"
pkg.tcvn.steel_5575.tcvn_gear_hrc_band_ok(hrc: Ratio) per "TCVN 1766:1975#4.3"
pkg.tcvn.steel_5575.tcvn_5575_design_strength_bounded(fy: Stress in 210 MPa..350 MPa, t: Length in 6 mm..60 mm) per "TCVN 5575:2012#6.1"
pkg.tcvn.steel_5575.tcvn_5575_weld_shear_cap_positive(leg: Length in 3 mm..16 mm, len: Length in 40 mm..500 mm) per "TCVN 5575:2012#14.1.16"
pkg.tcvn.steel_5575.Tcvn5575WeldAndGearSpec per "TCVN 5575:2012#14.1.16"
pkg.tcvn.TcvnSteelGrade {CT34, CT38, CT42, Q345, CCT34, CCT38, CCT42, CCT52}
pkg.tcvn.TcvnMemberRole {PrimaryColumn, BracingDiagonal, FloorGirder, SecondaryPurlin}
pkg.tcvn.Tcvn5575Clause {Sec7_1, Sec7_4_1, Table31}
pkg.tcvn.tcvn_2244_1999: NormStandard
pkg.tcvn.tcvn_5575_2012: NormStandard
pkg.tcvn.tcvn_7583_1_2006: NormStandard
pkg.tcvn.en_1993_1_1_2005: NormStandard
pkg.tcvn.TcvnDrawing: DrawingCode
pkg.tcvn.Tcvn7583FirstAngle: DrawingCode
pkg.tcvn.Tcvn5575ToEn1993: StandardBridge
pkg.tcvn.tcvn_5575_clause(clause: Tcvn5575Clause) -> NormRef
pkg.tcvn.tcvn_yield_strength(grade: TcvnSteelGrade) -> Stress
pkg.tcvn.tcvn_slenderness_cap(role: TcvnMemberRole) -> Ratio
pkg.tcvn.tcvn_design_strength(grade: TcvnSteelGrade, gamma_m: Ratio) -> Stress
pkg.tcvn.tcvn_5575_to_en_1993_grade(grade: TcvnSteelGrade) -> Text
pkg.tcvn.tcvn_5575_to_en_1993_design_strength(grade: TcvnSteelGrade, gamma_m0: Ratio) -> Stress
pkg.tcvn.tcvn_column_slenderness(lambda_val: Ratio) per tcvn_5575_2012.clause("7.4.1")
pkg.tcvn.tcvn_brace_slenderness(lambda_val: Ratio) per tcvn_5575_2012.clause("7.4.2")
pkg.tcvn.tcvn_inter_story_drift(drift_ratio: Ratio) per "TCVN 5575:2012#Table-31"
pkg.tcvn.tcvn_tolerance_range(nominal: Length) per tcvn_2244_1999.clause("5.1")
pkg.tcvn.tcvn_drawing_sheet_line(width: Length) per tcvn_7583_1_2006.clause("3.1")
pkg.tcvn.en_1993_gamma_m0_min(gamma_m0: Ratio) per en_1993_1_1_2005.clause("6.1")
pkg.tcvn.TcvnSteelFrameSpec per "TCVN 5575:2012#7.4.1"
pkg.tcvn.welds_castings.Tcvn1691JointType {Butt, Tee, Corner, Lap}
pkg.tcvn.welds_castings.TcvnWeldAcceptClass {ClassI, ClassII, ClassIII}
pkg.tcvn.welds_castings.TcvnCastAlloy {GrayCastIron, CarbonSteel, TinBronze, AluminumAlloy}
pkg.tcvn.welds_castings.TcvnDraftSurface {ExternalWall, InternalPocket}
pkg.tcvn.welds_castings.TcvnMachiningClass {Precision, Normal, Rough}
pkg.tcvn.welds_castings.tcvn_1691_1975: NormStandard
pkg.tcvn.welds_castings.tcvn_5053_1990: NormStandard
pkg.tcvn.welds_castings.tcvn_6700_1_2000: NormStandard
pkg.tcvn.welds_castings.tcvn_1656_1975: NormStandard
pkg.tcvn.welds_castings.tcvn_3859_1984: NormStandard
pkg.tcvn.welds_castings.tcvn_1691_fillet_leg_min(t_max: Length) -> Length
pkg.tcvn.welds_castings.tcvn_1691_fillet_leg_max(t_min: Length) -> Length
pkg.tcvn.welds_castings.tcvn_1691_effective_throat(leg_h: Length) -> Length
pkg.tcvn.welds_castings.tcvn_1691_joint_efficiency(joint: Tcvn1691JointType) -> Ratio
pkg.tcvn.welds_castings.tcvn_1691_overlap_length_min(t_min: Length) -> Length
pkg.tcvn.welds_castings.tcvn_1691_butt_root_gap_min(t_plate: Length) -> Length
pkg.tcvn.welds_castings.tcvn_1691_butt_root_gap_max(t_plate: Length) -> Length
pkg.tcvn.welds_castings.tcvn_1691_intermittent_pitch_max(t_min: Length, compressed: Bool) -> Length
pkg.tcvn.welds_castings.tcvn_5053_undercut_depth_max(t_plate: Length, cls: TcvnWeldAcceptClass) -> Length
pkg.tcvn.welds_castings.tcvn_5053_porosity_area_ratio_max(cls: TcvnWeldAcceptClass) -> Ratio
pkg.tcvn.welds_castings.tcvn_5053_reinforcement_cap_max(cls: TcvnWeldAcceptClass) -> Length
pkg.tcvn.welds_castings.tcvn_5053_misalignment_max(t_plate: Length, cls: TcvnWeldAcceptClass) -> Length
pkg.tcvn.welds_castings.tcvn_6700_ndt_coverage_min(cls: TcvnWeldAcceptClass) -> Ratio
pkg.tcvn.welds_castings.tcvn_1656_shrinkage_ratio(alloy: TcvnCastAlloy) -> Ratio
pkg.tcvn.welds_castings.tcvn_1656_pattern_dimension(nominal: Length, alloy: TcvnCastAlloy) -> Length
pkg.tcvn.welds_castings.tcvn_3859_machining_stock(nominal: Length, cls: TcvnMachiningClass) -> Length
pkg.tcvn.welds_castings.tcvn_3859_min_wall_thickness(span: Length, alloy: TcvnCastAlloy) -> Length
pkg.tcvn.welds_castings.tcvn_1656_draft_angle(wall_height: Length, surface: TcvnDraftSurface) -> Angle
pkg.tcvn.welds_castings.tcvn_1691_fillet_leg_range(leg_h: Length, t_min: Length, t_max: Length) per tcvn_1691_1975.clause("3.2")
pkg.tcvn.welds_castings.tcvn_1691_overlap_ok(overlap: Length, t_min: Length) per tcvn_1691_1975.clause("4.1")
pkg.tcvn.welds_castings.tcvn_1691_butt_gap_ok(gap: Length, t_plate: Length) per tcvn_1691_1975.clause("2.4")
pkg.tcvn.welds_castings.tcvn_5053_undercut_ok(depth: Length, t_plate: Length, cls: TcvnWeldAcceptClass) per tcvn_5053_1990.clause("3.1")
pkg.tcvn.welds_castings.tcvn_5053_porosity_ok(porosity_ratio: Ratio, cls: TcvnWeldAcceptClass) per tcvn_5053_1990.clause("3.3")
pkg.tcvn.welds_castings.tcvn_5053_cap_height_ok(cap_h: Length, cls: TcvnWeldAcceptClass) per tcvn_5053_1990.clause("3.4")
pkg.tcvn.welds_castings.tcvn_6700_ndt_ratio_ok(coverage: Ratio, cls: TcvnWeldAcceptClass) per tcvn_6700_1_2000.clause("5.1")
pkg.tcvn.welds_castings.tcvn_1656_pattern_allowance_ok(pattern_dim: Length, nominal: Length, alloy: TcvnCastAlloy) per tcvn_1656_1975.clause("2.1")
pkg.tcvn.welds_castings.tcvn_3859_wall_thickness_ok(wall_t: Length, span: Length, alloy: TcvnCastAlloy) per tcvn_3859_1984.clause("4.2")
pkg.tcvn.welds_castings.tcvn_1656_draft_angle_ok(draft: Angle, wall_height: Length, surface: TcvnDraftSurface) per tcvn_1656_1975.clause("3.1")
pkg.tcvn.welds_castings.tcvn_1691_throat_below_leg(leg_h: Length in 3 mm..25 mm) per tcvn_1691_1975.clause("3.2")
pkg.tcvn.welds_castings.tcvn_1656_steel_shrinks_more_than_iron(nominal: Length in 10 mm..1000 mm) per tcvn_1656_1975.clause("2.1")
pkg.tcvn.welds_castings.TcvnWeldsAndCastingsSpec per tcvn_1691_1975.clause("3.2")
pkg.ipc.assembly_soldering.AssemblyClass {Class1, Class2, Class3}
pkg.ipc.assembly_soldering.SolderAlloy {Sac305, SnPb}
pkg.ipc.assembly_soldering.LaminateMaterial {Fr4Tg130, Fr4Tg170, Rogers4350B, PolyimideFlex}
pkg.ipc.assembly_soldering.ipc_a_610h_std: NormStandard
pkg.ipc.assembly_soldering.ipc_j_std_001h_std: NormStandard
pkg.ipc.assembly_soldering.ipc_4101e_std: NormStandard
pkg.ipc.assembly_soldering.min_gull_wing_heel_fillet(cls: AssemblyClass, solder_thickness: Length, lead_thickness: Length) -> Length
pkg.ipc.assembly_soldering.min_chip_end_fillet_height(cls: AssemblyClass, solder_thickness: Length, term_height: Length) -> Length
pkg.ipc.assembly_soldering.max_side_lead_overhang_ratio(cls: AssemblyClass) -> Ratio
pkg.ipc.assembly_soldering.max_side_lead_overhang(cls: AssemblyClass, lead_width: Length) -> Length
pkg.ipc.assembly_soldering.min_end_joint_width_ratio(cls: AssemblyClass) -> Ratio
pkg.ipc.assembly_soldering.max_bga_coplanarity() -> Length
pkg.ipc.assembly_soldering.max_bga_void_area_ratio(cls: AssemblyClass) -> Ratio
pkg.ipc.assembly_soldering.reflow_liquidus_temp(alloy: SolderAlloy) -> Temp
pkg.ipc.assembly_soldering.reflow_peak_temp_min(alloy: SolderAlloy) -> Temp
pkg.ipc.assembly_soldering.reflow_peak_temp_max(alloy: SolderAlloy) -> Temp
pkg.ipc.assembly_soldering.reflow_tal_min(alloy: SolderAlloy) -> Time
pkg.ipc.assembly_soldering.reflow_tal_max(alloy: SolderAlloy) -> Time
pkg.ipc.assembly_soldering.k_per_s = 1 K/s
pkg.ipc.assembly_soldering.reflow_max_preheat_ramp() -> k_per_s
pkg.ipc.assembly_soldering.reflow_max_cooldown_ramp() -> k_per_s
pkg.ipc.assembly_soldering.laminate_tg(mat: LaminateMaterial) -> Temp
pkg.ipc.assembly_soldering.laminate_td(mat: LaminateMaterial) -> Temp
pkg.ipc.assembly_soldering.laminate_dk(mat: LaminateMaterial) -> Ratio
pkg.ipc.assembly_soldering.laminate_df(mat: LaminateMaterial) -> Ratio
pkg.ipc.assembly_soldering.laminate_cte_z_below_tg_ppm(mat: LaminateMaterial) -> Ratio
pkg.ipc.assembly_soldering.laminate_cte_z_above_tg_ppm(mat: LaminateMaterial) -> Ratio
pkg.ipc.assembly_soldering.laminate_z_expansion_ratio(mat: LaminateMaterial, dt_below: Temp, dt_above: Temp) -> Ratio
pkg.ipc.assembly_soldering.gull_wing_heel_fillet_ok(heel_height: Length, cls: AssemblyClass, solder_thickness: Length, lead_thickness: Length) per "IPC-A-610H:2020#8.3.2.5"
pkg.ipc.assembly_soldering.chip_end_fillet_ok(fillet_height: Length, cls: AssemblyClass, solder_thickness: Length, term_height: Length) per "IPC-A-610H:2020#8.3.1.4"
pkg.ipc.assembly_soldering.lead_side_overhang_limit(overhang: Length, cls: AssemblyClass, lead_width: Length) per "IPC-A-610H:2020#8.3.2.1"
pkg.ipc.assembly_soldering.end_joint_width_min(joint_width: Length, cls: AssemblyClass, lead_width: Length) per "IPC-A-610H:2020#8.3.2.3"
pkg.ipc.assembly_soldering.bga_coplanarity_limit(coplanarity: Length) per "IPC-A-610H:2020#8.3.12"
pkg.ipc.assembly_soldering.bga_void_ratio_limit(void_ratio: Ratio, cls: AssemblyClass) per "IPC-A-610H:2020#8.3.12.4"
pkg.ipc.assembly_soldering.reflow_peak_in_window(t_peak: Temp, alloy: SolderAlloy) per "IPC-J-STD-001H:2020#7.5.1"
pkg.ipc.assembly_soldering.reflow_tal_in_window(tal: Time, alloy: SolderAlloy) per "IPC-J-STD-001H:2020#7.5.1"
pkg.ipc.assembly_soldering.reflow_preheat_ramp_limit(ramp: k_per_s) per "IPC-J-STD-001H:2020#7.5.1"
pkg.ipc.assembly_soldering.reflow_cooldown_ramp_limit(ramp: k_per_s) per "IPC-J-STD-001H:2020#7.5.1"
pkg.ipc.assembly_soldering.reflow_peak_below_laminate_td(alloy: SolderAlloy, mat: LaminateMaterial) per "IPC-4101E:2017#3.1"
pkg.ipc.assembly_soldering.laminate_z_expansion_safe_for_vias(mat: LaminateMaterial, dt_below: Temp, dt_above: Temp) per "IPC-4101E:2017#3.2"
pkg.ipc.assembly_soldering.class3_overhang_stricter_than_class2(lead_width: Length in 0.15 mm..1.2 mm)
pkg.ipc.assembly_soldering.sac305_peak_above_snpb_peak(check_max: Bool)
pkg.ipc.assembly_soldering.rogers_lower_loss_than_fr4(check_tg170: Bool)
pkg.ipc.assembly_soldering.IpcAssemblySolderingSpec per "IPC-A-610H:2020#8.3"
pkg.ipc.clearance.ConductorClass {B1, B2, B3, B4, A5, A6, A7}
pkg.ipc.clearance.ipc_2221b_table_6_1: NormStandard
pkg.ipc.clearance.high_voltage_spacing_slope(cls: ConductorClass) -> Length
pkg.ipc.clearance.table_6_1_spacing(v_peak: Voltage, cls: ConductorClass) -> Length
pkg.ipc.clearance.spacing_for_altitude(v_peak: Voltage, altitude: Length, coated: Bool) -> Length
pkg.ipc.clearance.voltage_rating_for_spacing(spacing: Length, cls: ConductorClass) -> Voltage
pkg.ipc.clearance.spacing_b1_internal(spacing: Length, v_peak: Voltage) per "IPC 2221B:2012#Table-6-1"
pkg.ipc.clearance.spacing_b2_external_sealevel(spacing: Length, v_peak: Voltage) per "IPC 2221B:2012#Table-6-1"
pkg.ipc.clearance.spacing_b3_external_high_alt(spacing: Length, v_peak: Voltage) per "IPC 2221B:2012#Table-6-1"
pkg.ipc.clearance.spacing_b4_polymer_coated(spacing: Length, v_peak: Voltage) per "IPC 2221B:2012#Table-6-1"
pkg.ipc.clearance.spacing_a5_conformal_coated(spacing: Length, v_peak: Voltage) per "IPC 2221B:2012#Table-6-1"
pkg.ipc.clearance.spacing_a6_leads_uncoated(spacing: Length, v_peak: Voltage) per "IPC 2221B:2012#Table-6-1"
pkg.ipc.clearance.spacing_a7_leads_coated(spacing: Length, v_peak: Voltage) per "IPC 2221B:2012#Table-6-1"
pkg.ipc.clearance.spacing_hv_above_500v(spacing: Length, v_peak: Voltage, cls: ConductorClass) per "IPC 2221B:2012#Table-6-1"
pkg.ipc.clearance.b3_ge_b2_all_voltages(v_peak: Voltage in 0 V..1000 V)
pkg.ipc.clearance.b4_le_b2_all_voltages(v_peak: Voltage in 0 V..1000 V)
pkg.ipc.clearance.table_6_1_monotonic_b2(v_peak: Voltage in 0 V..800 V)
pkg.ipc.clearance.Ipc2221bClearanceSpec per "IPC 2221B:2012#6.1"
pkg.ipc.flex_bend.FlexApplication {StaticOneTwoLayer, StaticMultilayer, DynamicOneLayer, DynamicTwoLayer}
pkg.ipc.flex_bend.CopperFoilType {RolledAnnealed, ElectroDeposited}
pkg.ipc.flex_bend.FlexBendOrientation {Perpendicular, Oblique, Parallel}
pkg.ipc.flex_bend.ipc_2223_std: NormStandard
pkg.ipc.flex_bend.bend_radius_multiplier(app: FlexApplication) -> Ratio
pkg.ipc.flex_bend.min_flex_bend_radius(total_thickness: Length, app: FlexApplication) -> Length
pkg.ipc.flex_bend.neutral_axis_offset(top_cover: Length, bottom_cover: Length, adhesive_top: Length, adhesive_bottom: Length) -> Length
pkg.ipc.flex_bend.min_stiffener_transition_clearance(rigid_thickness: Length) -> Length
pkg.ipc.flex_bend.min_teardrop_fillet_radius(trace_width: Length) -> Length
pkg.ipc.flex_bend.hatched_ground_open_ratio(pitch: Length, line_width: Length) -> Ratio
pkg.ipc.flex_bend.bend_strain_ratio(total_thickness: Length, bend_radius: Length) -> Ratio
pkg.ipc.flex_bend.flex_bend_static_1_2l(bend_radius: Length, total_thickness: Length) per "IPC 2223:2020#5.2.3.1"
pkg.ipc.flex_bend.flex_bend_static_multilayer(bend_radius: Length, total_thickness: Length) per "IPC 2223:2020#5.2.3.1"
pkg.ipc.flex_bend.flex_bend_dynamic_1l(bend_radius: Length, total_thickness: Length) per "IPC 2223:2020#5.2.3.1"
pkg.ipc.flex_bend.flex_bend_dynamic_2l(bend_radius: Length, total_thickness: Length) per "IPC 2223:2020#5.2.3.1"
pkg.ipc.flex_bend.neutral_axis_copper_centered(axis_offset: Length, total_thickness: Length) per "IPC 2223:2020#5.2.3.2"
pkg.ipc.flex_bend.stiffener_transition_trace_clearance(keepout: Length, rigid_thickness: Length) per "IPC 2223:2020#5.2.5"
pkg.ipc.flex_bend.teardrop_pad_transition(fillet_radius: Length, trace_width: Length) per "IPC 2223:2020#5.3.2"
pkg.ipc.flex_bend.hatched_ground_flex_window(pitch: Length, line_width: Length) per "IPC 2223:2020#5.3.4"
pkg.ipc.flex_bend.dynamic_uses_rolled_annealed(foil: CopperFoilType) per "IPC 2223:2020#4.1.2"
pkg.ipc.flex_bend.conductor_perpendicular_to_bend(orient: FlexBendOrientation) per "IPC 2223:2020#5.2.3.3"
pkg.ipc.flex_bend.no_via_in_bend_zone(via_to_bend_dist: Length) per "IPC 2223:2020#5.2.4"
pkg.ipc.flex_bend.dynamic_2l_stricter_than_static(thickness: Length in 50 um..400 um)
pkg.ipc.flex_bend.bend_strain_decreases_with_radius(thickness: Length in 50 um..300 um, radius: Length in 1 mm..20 mm)
pkg.ipc.flex_bend.Ipc2223FlexBendSpec per "IPC 2223:2020#5.2"
pkg.ipc.high_speed_thermal.TransmissionLineType {Microstrip, Stripline, DiffMicrostrip, DiffStripline}
pkg.ipc.high_speed_thermal.ImpedanceTarget {Se50Ohm, Diff90Ohm, Diff100Ohm}
pkg.ipc.high_speed_thermal.deg_k_per_w = 1 K/W
pkg.ipc.high_speed_thermal.w_per_m2k = 1 W / (m ^ 2 * K)
pkg.ipc.high_speed_thermal.ipc_2141a_std: NormStandard
pkg.ipc.high_speed_thermal.ln_positive(x: Ratio) -> Ratio
pkg.ipc.high_speed_thermal.target_impedance(target: ImpedanceTarget) -> Resistance
pkg.ipc.high_speed_thermal.typical_w_over_h_fr4(line: TransmissionLineType, target: ImpedanceTarget) -> Ratio
pkg.ipc.high_speed_thermal.microstrip_z0(trace_width: Length, copper_t: Length, dielectric_h: Length, er: Ratio) -> Resistance
pkg.ipc.high_speed_thermal.stripline_z0(trace_width: Length, copper_t: Length, plane_spacing_b: Length, er: Ratio) -> Resistance
pkg.ipc.high_speed_thermal.microstrip_er_eff(trace_width: Length, dielectric_h: Length, er: Ratio) -> Ratio
pkg.ipc.high_speed_thermal.signal_prop_velocity(er_eff: Ratio) -> Velocity
pkg.ipc.high_speed_thermal.signal_knee_freq(rise_time: Time) -> Frequency
pkg.ipc.high_speed_thermal.crosstalk_3w_center_pitch(trace_width: Length) -> Length
pkg.ipc.high_speed_thermal.crosstalk_3w_edge_gap(trace_width: Length) -> Length
pkg.ipc.high_speed_thermal.via_stub_quarter_wave_freq(stub_length: Length, er: Ratio) -> Frequency
pkg.ipc.high_speed_thermal.diff_pair_max_skew_length(max_skew_time: Time, er_eff: Ratio) -> Length
pkg.ipc.high_speed_thermal.thermal_via_single_r(drill_dia: Length, plating_t: Length, board_t: Length) -> deg_k_per_w
pkg.ipc.high_speed_thermal.thermal_via_array_r(single_r: deg_k_per_w, via_count: Count) -> deg_k_per_w
pkg.ipc.high_speed_thermal.thermal_via_grid_density(via_count: Count, pad_area: Area) -> Ratio
pkg.ipc.high_speed_thermal.copper_pour_min_area(power_diss: Power, delta_t: Temp, h_conv: w_per_m2k) -> Area
pkg.ipc.high_speed_thermal.junction_temp_estimate(t_ambient: Temp, power_diss: Power, r_theta_ja: deg_k_per_w) -> Temp
pkg.ipc.high_speed_thermal.impedance_within_ten_percent(z_actual: Resistance, target: ImpedanceTarget) per "IPC-2141A:2004#4.1.2"
pkg.ipc.high_speed_thermal.microstrip_z0_on_target(trace_width: Length, copper_t: Length, dielectric_h: Length, er: Ratio, z_nom: Resistance) per "IPC-2141A:2004#4.2.1"
pkg.ipc.high_speed_thermal.stripline_z0_on_target(trace_width: Length, copper_t: Length, plane_spacing_b: Length, er: Ratio, z_nom: Resistance) per "IPC-2141A:2004#4.2.2"
pkg.ipc.high_speed_thermal.crosstalk_3w_rule(center_pitch: Length, trace_width: Length) per "IPC-2141A:2004#5.2.3"
pkg.ipc.high_speed_thermal.crosstalk_5w_aggressor_rule(center_pitch: Length, trace_width: Length) per "IPC-2141A:2004#5.2.3"
pkg.ipc.high_speed_thermal.via_stub_resonance_margin(stub_length: Length, er: Ratio, rise_time: Time) per "IPC-2141A:2004#6.3.1"
pkg.ipc.high_speed_thermal.diff_pair_skew_matched(delta_len: Length, max_skew_time: Time, er_eff: Ratio) per "IPC-2141A:2004#5.4.1"
pkg.ipc.high_speed_thermal.thermal_via_array_resistance_cap(drill_dia: Length, plating_t: Length, board_t: Length, via_count: Count, r_max: deg_k_per_w) per "IPC-2141A:2004#7.1"
pkg.ipc.high_speed_thermal.thermal_via_density_min(via_count: Count, pad_area: Area) per "IPC-2141A:2004#7.2"
pkg.ipc.high_speed_thermal.copper_pour_dissipation_ok(pour_area: Area, power_diss: Power, delta_t: Temp, h_conv: w_per_m2k) per "IPC-2141A:2004#7.3"
pkg.ipc.high_speed_thermal.junction_temp_below_max(t_ambient: Temp, power_diss: Power, r_theta_ja: deg_k_per_w, t_j_max: Temp) per "IPC-2141A:2004#7.3"
pkg.ipc.high_speed_thermal.microstrip_z0_decreases_with_width(width: Length in 0.1 mm..0.6 mm)
pkg.ipc.high_speed_thermal.stripline_z0_decreases_with_width(width: Length in 0.1 mm..0.4 mm)
pkg.ipc.high_speed_thermal.shorter_stub_raises_resonance(stub: Length in 0.2 mm..1.5 mm)
pkg.ipc.high_speed_thermal.more_thermal_vias_lowers_resistance(n: Count in 4..32)
pkg.ipc.high_speed_thermal.IpcHighSpeedThermalSpec per "IPC-2141A:2004#4.2"
pkg.ipc.PcbLayerClass {Internal, ExternalUncoated, ExternalConformal}
pkg.ipc.PollutionDegree {PD1, PD2, PD3, Deg1, Deg2, Deg3}
pkg.ipc.MaterialGroup {GroupI, GroupII, GroupIIIa, GroupIIIb}
pkg.ipc.ipc_2221b: NormStandard
pkg.ipc.iec_60664_1_2020: NormStandard
pkg.ipc.min_clearance_mm(v_peak: Voltage, layer_cls: PcbLayerClass) -> Length
pkg.ipc.min_creepage_mm(v_rms: Voltage, pollution: PollutionDegree) -> Length
pkg.ipc.min_cti_voltage(mat_group: MaterialGroup) -> Voltage
pkg.ipc.min_creepage_with_material_mm(v_rms: Voltage, pollution: PollutionDegree, mat_group: MaterialGroup) -> Length
pkg.ipc.conductor_clearance_internal(spacing: Length, v_peak: Voltage) per ipc_2221b.clause("Table-6-1")
pkg.ipc.conductor_clearance_external(spacing: Length, v_peak: Voltage) per "IPC-2221B:2012#Table-6-1"
pkg.ipc.creepage_pollution_deg2(creepage: Length, v_rms: Voltage) per iec_60664_1_2020.clause("5.2")
pkg.ipc.creepage_group_iiia_deg2(creepage: Length, v_rms: Voltage) per iec_60664_1_2020.clause("5.2")
pkg.ipc.thermal_via_pitch(pitch: Length) per ipc_2221b.clause("6.2")
pkg.ipc.annular_ring_class3(ring: Length) per "IPC-2221B:2012#9.1.2"
pkg.ipc.PcbClass3Spec per "IPC-2221B:2012#6.1"
pkg.ipc.land_patterns.DensityLevel {LevelA, LevelB, LevelC}
pkg.ipc.land_patterns.IpcPerfClass {Class1, Class2, Class3}
pkg.ipc.land_patterns.PackageFamily {ChipPassive, SoicQfp, Bga, Connector}
pkg.ipc.land_patterns.ipc_7351b_std: NormStandard
pkg.ipc.land_patterns.ipc_6012e_std: NormStandard
pkg.ipc.land_patterns.courtyard_excess(level: DensityLevel, family: PackageFamily) -> Length
pkg.ipc.land_patterns.courtyard_span(max_body_or_pad_span: Length, level: DensityLevel, family: PackageFamily) -> Length
pkg.ipc.land_patterns.min_annular_ring_external(cls: IpcPerfClass) -> Length
pkg.ipc.land_patterns.min_annular_ring_internal(cls: IpcPerfClass) -> Length
pkg.ipc.land_patterns.drill_aspect_ratio(board_thickness: Length, finished_hole_dia: Length) -> Ratio
pkg.ipc.land_patterns.max_drill_aspect_ratio(cls: IpcPerfClass) -> Ratio
pkg.ipc.land_patterns.min_solder_mask_web(cls: IpcPerfClass) -> Length
pkg.ipc.land_patterns.min_copper_to_edge(is_internal: Bool) -> Length
pkg.ipc.land_patterns.min_plated_copper_thickness(cls: IpcPerfClass) -> Length
pkg.ipc.land_patterns.courtyard_clears_component(actual_courtyard: Length, max_body_or_pad_span: Length, level: DensityLevel, family: PackageFamily) per "IPC 7351B:2010#3.1.5"
pkg.ipc.land_patterns.annular_ring_meets_class(ring: Length, cls: IpcPerfClass) per "IPC 6012E:2020#3.6.2"
pkg.ipc.land_patterns.annular_ring_internal_meets_class(ring: Length, cls: IpcPerfClass) per "IPC 6012E:2020#3.6.2"
pkg.ipc.land_patterns.drill_aspect_ratio_limit(board_thickness: Length, finished_hole_dia: Length, cls: IpcPerfClass) per "IPC 6012E:2020#3.6.3"
pkg.ipc.land_patterns.solder_mask_web_min(web_width: Length, cls: IpcPerfClass) per "IPC 6012E:2020#3.8"
pkg.ipc.land_patterns.copper_to_board_edge_min(clearance: Length, is_internal: Bool) per "IPC 6012E:2020#3.6.1"
pkg.ipc.land_patterns.via_barrel_plating_min(plating_thickness: Length, cls: IpcPerfClass) per "IPC 6012E:2020#Table-3-4"
pkg.ipc.land_patterns.density_a_ge_b_ge_c(is_bga: Bool)
pkg.ipc.land_patterns.class3_annular_ring_ge_class1(is_external: Bool)
pkg.ipc.land_patterns.IpcManufacturingSpec per "IPC 6012E:2020#3.6"
pkg.ipc.trace_ampacity.TraceLayerPosition {InternalTrace, ExternalTrace}
pkg.ipc.trace_ampacity.CopperWeight {HalfOz, OneOz, TwoOz, ThreeOz}
pkg.ipc.trace_ampacity.ipc_2152_std: NormStandard
pkg.ipc.trace_ampacity.copper_thickness(weight: CopperWeight) -> Length
pkg.ipc.trace_ampacity.ipc_2152_k_factor(pos: TraceLayerPosition) -> Ratio
pkg.ipc.trace_ampacity.trace_cross_section_area(width: Length, thickness: Length) -> Area
pkg.ipc.trace_ampacity.trace_area_mil2(area: Area) -> Ratio
pkg.ipc.trace_ampacity.trace_max_current(width: Length, thickness: Length, delta_t: Temp, pos: TraceLayerPosition) -> Current
pkg.ipc.trace_ampacity.required_trace_area(current: Current, delta_t: Temp, pos: TraceLayerPosition) -> Area
pkg.ipc.trace_ampacity.required_trace_width(current: Current, thickness: Length, delta_t: Temp, pos: TraceLayerPosition) -> Length
pkg.ipc.trace_ampacity.trace_resistance(width: Length, thickness: Length, trace_len: Length, temp_rise: Temp) -> Resistance
pkg.ipc.trace_ampacity.via_barrel_area(drill_dia: Length, plating_thickness: Length) -> Area
pkg.ipc.trace_ampacity.via_max_current(drill_dia: Length, plating_thickness: Length, delta_t: Temp) -> Current
pkg.ipc.trace_ampacity.k_per_w = 1 K/W
pkg.ipc.trace_ampacity.via_thermal_resistance(drill_dia: Length, plating_thickness: Length, board_thickness: Length) -> k_per_w
pkg.ipc.trace_ampacity.diff_pair_coupling_ratio(trace_width: Length, edge_gap: Length) -> Ratio
pkg.ipc.trace_ampacity.trace_current_within_ampacity(load_current: Current, width: Length, thickness: Length, delta_t: Temp, pos: TraceLayerPosition) per "IPC 2152:2009#5.2"
pkg.ipc.trace_ampacity.trace_temp_rise_limit(delta_t: Temp, max_rise: Temp) per "IPC 2152:2009#5.3"
pkg.ipc.trace_ampacity.via_current_within_ampacity(via_current: Current, drill_dia: Length, plating_thickness: Length, delta_t: Temp) per "IPC 2152:2009#5.5"
pkg.ipc.trace_ampacity.via_plating_thickness_min(plating_thickness: Length) per "IPC 2152:2009#5.5"
pkg.ipc.trace_ampacity.diff_pair_edge_coupling_ratio(trace_width: Length, edge_gap: Length) per "IPC 2152:2009#6.1"
pkg.ipc.trace_ampacity.diff_pair_impedance_tolerance(z_actual: Resistance, z_target: Resistance) per "IPC 2152:2009#6.1"
pkg.ipc.trace_ampacity.external_carries_more_than_internal(width: Length in 0.1 mm..5.0 mm, delta_t: Temp in 5 K..40 K)
pkg.ipc.trace_ampacity.wider_trace_carries_more_current(width: Length in 0.1 mm..4.0 mm)
pkg.ipc.trace_ampacity.Ipc2152AmpacitySpec per "IPC 2152:2009#5.1"
pkg.iec.batteries_sensors.LiIonChemistry {Nmc, Lfp, Lto}
pkg.iec.batteries_sensors.PlcInputType {Type1, Type2, Type3}
pkg.iec.batteries_sensors.RtdSensorType {Pt100, Pt1000}
pkg.iec.batteries_sensors.RtdAccuracyClass {ClassAA, ClassA, ClassB, ClassC}
pkg.iec.batteries_sensors.amp_hour = 1 A * h
pkg.iec.batteries_sensors.watt_hour = 1 W * h
pkg.iec.batteries_sensors.iec_62133_2_std: NormStandard
pkg.iec.batteries_sensors.iec_61131_2_std: NormStandard
pkg.iec.batteries_sensors.iec_60751_std: NormStandard
pkg.iec.batteries_sensors.cell_min_voltage(chem: LiIonChemistry) -> Voltage
pkg.iec.batteries_sensors.cell_nominal_voltage(chem: LiIonChemistry) -> Voltage
pkg.iec.batteries_sensors.cell_max_voltage(chem: LiIonChemistry) -> Voltage
pkg.iec.batteries_sensors.pack_nominal_voltage(series_cells: Count, chem: LiIonChemistry) -> Voltage
pkg.iec.batteries_sensors.pack_max_voltage(series_cells: Count, chem: LiIonChemistry) -> Voltage
pkg.iec.batteries_sensors.pack_energy(series_cells: Count, capacity_ah: amp_hour, chem: LiIonChemistry) -> watt_hour
pkg.iec.batteries_sensors.cell_charge_temp_min() -> Temp
pkg.iec.batteries_sensors.cell_charge_temp_max() -> Temp
pkg.iec.batteries_sensors.cell_discharge_temp_min() -> Temp
pkg.iec.batteries_sensors.cell_discharge_temp_max() -> Temp
pkg.iec.batteries_sensors.pack_balance_delta_max() -> Voltage
pkg.iec.batteries_sensors.c_rate_current(c_rate: Ratio, capacity_ah: amp_hour) -> Current
pkg.iec.batteries_sensors.short_circuit_fuse_min_rating(max_continuous_i: Current, margin: Ratio) -> Current
pkg.iec.batteries_sensors.cell_ir_sag_voltage(i_load: Current, r_internal: Resistance) -> Voltage
pkg.iec.batteries_sensors.plc_digital_low_max(kind: PlcInputType) -> Voltage
pkg.iec.batteries_sensors.plc_digital_high_min(kind: PlcInputType) -> Voltage
pkg.iec.batteries_sensors.plc_input_current_min_on(kind: PlcInputType) -> Current
pkg.iec.batteries_sensors.plc_input_current_max(kind: PlcInputType) -> Current
pkg.iec.batteries_sensors.plc_supply_24v_min() -> Voltage
pkg.iec.batteries_sensors.plc_supply_24v_max() -> Voltage
pkg.iec.batteries_sensors.rtd_r0_ohms(sensor: RtdSensorType) -> Resistance
pkg.iec.batteries_sensors.rtd_cvd_resistance(sensor: RtdSensorType, temp_k: Temp) -> Resistance
pkg.iec.batteries_sensors.rtd_linear_resistance(sensor: RtdSensorType, temp_k: Temp) -> Resistance
pkg.iec.batteries_sensors.rtd_tolerance_kelvin(cls: RtdAccuracyClass, temp_k: Temp) -> Temp
pkg.iec.batteries_sensors.rtd_tolerance_ohms(sensor: RtdSensorType, cls: RtdAccuracyClass, temp_k: Temp) -> Resistance
pkg.iec.batteries_sensors.rtd_self_heating_power(i_sense: Current, r_rtd: Resistance) -> Power
pkg.iec.batteries_sensors.cell_voltage_window(v_cell: Voltage, chem: LiIonChemistry) per "IEC 62133-2:2017#7.3.1"
pkg.iec.batteries_sensors.nmc_cell_cutoff_window(v_cell: Voltage) per "IEC 62133-2:2017#7.3.1"
pkg.iec.batteries_sensors.pack_charge_temp_window(t_cell: Temp) per "IEC 62133-2:2017#5.6.2"
pkg.iec.batteries_sensors.pack_discharge_temp_window(t_cell: Temp) per "IEC 62133-2:2017#5.6.2"
pkg.iec.batteries_sensors.pack_cell_balance_delta(v_max_cell: Voltage, v_min_cell: Voltage) per "IEC 62133-2:2017#5.6.3"
pkg.iec.batteries_sensors.pack_discharge_c_rate_limit(i_disch: Current, capacity_ah: amp_hour, max_c: Ratio) per "IEC 62133-2:2017#7.3.2"
pkg.iec.batteries_sensors.pack_fuse_short_circuit_margin(i_fuse: Current, i_cont: Current, i_short: Current) per "IEC 62133-2:2017#7.3.2"
pkg.iec.batteries_sensors.pack_voltage_sag_above_cutoff(v_ocv: Voltage, i_peak: Current, r_int: Resistance, chem: LiIonChemistry) per "IEC 62133-2:2017#7.3.1"
pkg.iec.batteries_sensors.plc_input_logic_low(v_in: Voltage, kind: PlcInputType) per "IEC 61131-2:2017#Table-22"
pkg.iec.batteries_sensors.plc_input_logic_high(v_in: Voltage, kind: PlcInputType) per "IEC 61131-2:2017#Table-22"
pkg.iec.batteries_sensors.plc_input_on_current_band(i_in: Current, kind: PlcInputType) per "IEC 61131-2:2017#Table-22"
pkg.iec.batteries_sensors.plc_supply_24v_band(v_supply: Voltage) per "IEC 61131-2:2017#Table-6"
pkg.iec.batteries_sensors.rtd_error_within_class(err_k: Temp, cls: RtdAccuracyClass, temp_k: Temp) per "IEC 60751:2022#5.1.2"
pkg.iec.batteries_sensors.rtd_self_heating_limited(i_sense: Current, sensor: RtdSensorType, temp_k: Temp) per "IEC 60751:2022#6.2"
pkg.iec.batteries_sensors.charge_window_inside_discharge_window(check_low: Bool)
pkg.iec.batteries_sensors.rtd_class_aa_stricter_than_b(temp_k: Temp in 223.15 K..523.15 K)
pkg.iec.batteries_sensors.rtd_cvd_increases_with_temp(temp_k: Temp in 223.15 K..673.15 K)
pkg.iec.batteries_sensors.pt1000_is_ten_times_pt100(temp_k: Temp in 223.15 K..573.15 K)
pkg.iec.batteries_sensors.IecBatteriesSensorsSpec per "IEC 62133-2:2017#5.6"
pkg.iec.emc.EsdLevel {Level1, Level2, Level3, Level4}
pkg.iec.emc.EftLevel {Level1, Level2, Level3, Level4}
pkg.iec.emc.SurgeLevel {Level1, Level2, Level3, Level4}
pkg.iec.emc.EmissionClass {ClassA, ClassB}
pkg.iec.emc.EmcPortType {Enclosure, AcMains, DcPower, SignalLine}
pkg.iec.emc.EmcEnvironment {Residential, Industrial}
pkg.iec.emc.iec_61000_4_2_std: NormStandard
pkg.iec.emc.iec_61000_4_4_std: NormStandard
pkg.iec.emc.iec_61000_4_5_std: NormStandard
pkg.iec.emc.cispr_32_std: NormStandard
pkg.iec.emc.iec_61000_6_std: NormStandard
pkg.iec.emc.esd_contact_voltage(level: EsdLevel) -> Voltage
pkg.iec.emc.esd_air_voltage(level: EsdLevel) -> Voltage
pkg.iec.emc.eft_burst_voltage(level: EftLevel, emc_port: EmcPortType) -> Voltage
pkg.iec.emc.eft_repetition_freq(level: EftLevel) -> Frequency
pkg.iec.emc.surge_voltage_line_to_earth(level: SurgeLevel) -> Voltage
pkg.iec.emc.surge_voltage_line_to_line(level: SurgeLevel) -> Voltage
pkg.iec.emc.conducted_emission_qp_dbuv(cls: EmissionClass, freq: Frequency) -> Ratio
pkg.iec.emc.conducted_emission_avg_dbuv(cls: EmissionClass, freq: Frequency) -> Ratio
pkg.iec.emc.radiated_emission_limit_dbuv_m(cls: EmissionClass, freq: Frequency) -> Ratio
pkg.iec.emc.default_emission_class(env: EmcEnvironment) -> EmissionClass
pkg.iec.emc.decoupling_cap_distance_max(edge_freq: Frequency) -> Length
pkg.iec.emc.esd_contact_immunity(rating: Voltage, level: EsdLevel) per "IEC 61000-4-2:2008#Table-1"
pkg.iec.emc.esd_air_immunity(rating: Voltage, level: EsdLevel) per "IEC 61000-4-2:2008#Table-1"
pkg.iec.emc.eft_burst_immunity(rating: Voltage, level: EftLevel, emc_port: EmcPortType) per "IEC 61000-4-4:2012#Table-1"
pkg.iec.emc.surge_immunity_le(rating: Voltage, level: SurgeLevel) per "IEC 61000-4-5:2014#Table-1"
pkg.iec.emc.surge_immunity_ll(rating: Voltage, level: SurgeLevel) per "IEC 61000-4-5:2014#Table-1"
pkg.iec.emc.conducted_emission_qp_cap(measured_dbuv: Ratio, cls: EmissionClass, freq: Frequency) per "CISPR 32:2015#Table-A.10"
pkg.iec.emc.conducted_emission_avg_cap(measured_dbuv: Ratio, cls: EmissionClass, freq: Frequency) per "CISPR 32:2015#Table-A.10"
pkg.iec.emc.radiated_emission_cap(measured_dbuv_m: Ratio, cls: EmissionClass, freq: Frequency) per "CISPR 32:2015#Table-A.4"
pkg.iec.emc.decoupling_placement_rule(cap_to_pin_dist: Length, edge_freq: Frequency) per "IEC 61000-6-2:2016#9.1"
pkg.iec.emc.ground_return_loop_height(trace_to_plane_h: Length, trace_width: Length) per "IEC 61000-6-2:2016#9.2"
pkg.iec.emc.ground_stitch_via_pitch(pitch: Length) per "IEC 61000-6-2:2016#9.2"
pkg.iec.emc.class_b_stricter_than_class_a_conducted(freq: Frequency in 150 kHz..30 MHz)
pkg.iec.emc.class_b_stricter_than_class_a_radiated(freq: Frequency in 30 MHz..1 GHz)
pkg.iec.emc.esd_air_ge_contact(is_high: Bool)
pkg.iec.emc.IecEmcComplianceSpec per "IEC 61000-6-2:2016#8.1"
pkg.iec.enclosure_ip.IpSolidDigit {IP0X, IP1X, IP2X, IP3X, IP4X, IP5X, IP6X}
pkg.iec.enclosure_ip.IpLiquidDigit {IPX0, IPX1, IPX2, IPX3, IPX4, IPX5, IPX6, IPX7, IPX8, IPX9K}
pkg.iec.enclosure_ip.IpRating {IP00, IP20, IP44, IP54, IP55, IP65, IP66, IP67, IP68, IP69K}
pkg.iec.enclosure_ip.iec_60529_std: NormStandard
pkg.iec.enclosure_ip.solid_digit_value(solid: IpSolidDigit) -> Count
pkg.iec.enclosure_ip.liquid_digit_value(liquid: IpLiquidDigit) -> Count
pkg.iec.enclosure_ip.max_probe_diameter(solid: IpSolidDigit) -> Length
pkg.iec.enclosure_ip.water_test_pressure(liquid: IpLiquidDigit) -> Pressure
pkg.iec.enclosure_ip.water_immersion_depth(liquid: IpLiquidDigit) -> Length
pkg.iec.enclosure_ip.water_test_duration(liquid: IpLiquidDigit) -> Time
pkg.iec.enclosure_ip.lpm = 1 L/min
pkg.iec.enclosure_ip.water_flow_rate(liquid: IpLiquidDigit) -> lpm
pkg.iec.enclosure_ip.min_seal_compression_ratio(solid: IpSolidDigit, liquid: IpLiquidDigit) -> Ratio
pkg.iec.enclosure_ip.rating_solid_digit(rating: IpRating) -> IpSolidDigit
pkg.iec.enclosure_ip.rating_liquid_digit(rating: IpRating) -> IpLiquidDigit
pkg.iec.enclosure_ip.solid_protection_gap(max_opening: Length, solid: IpSolidDigit) per "IEC 60529:2013#Table-2"
pkg.iec.enclosure_ip.dust_tight_seal_ip6x(gap_after_compression: Length, compression_ratio: Ratio) per "IEC 60529:2013#13.6"
pkg.iec.enclosure_ip.submersion_depth_ipx7(depth: Length, duration: Time) per "IEC 60529:2013#14.2.7"
pkg.iec.enclosure_ip.continuous_submersion_ipx8(depth: Length, duration: Time) per "IEC 60529:2013#14.2.8"
pkg.iec.enclosure_ip.high_pressure_jet_ipx9k(pressure: Pressure, flow: lpm) per "IEC 60529:2013#14.2.9"
pkg.iec.enclosure_ip.gasket_compression_band(compression_ratio: Ratio, rating: IpRating) per "IEC 60529:2013#13.4"
pkg.iec.enclosure_ip.probe_diameter_decreases_with_digit(use_high: Bool)
pkg.iec.enclosure_ip.submersible_duration_at_least_30min(continuous: Bool)
pkg.iec.enclosure_ip.Iec60529EnclosureSpec per "IEC 60529:2013#4.1"
pkg.iec.insulation.OvervoltageCategory {CatI, CatII, CatIII, CatIV}
pkg.iec.insulation.PollutionDegree {PD1, PD2, PD3, PD4}
pkg.iec.insulation.MaterialGroup {GroupI, GroupII, GroupIIIa, GroupIIIb}
pkg.iec.insulation.InsulationGrade {Functional, Basic, Supplementary, Reinforced}
pkg.iec.insulation.iec_60664_1_std: NormStandard
pkg.iec.insulation.rated_impulse_voltage(v_nominal: Voltage, ov_cat: OvervoltageCategory) -> Voltage
pkg.iec.insulation.altitude_correction_factor(altitude: Length) -> Ratio
pkg.iec.insulation.min_air_clearance(v_impulse: Voltage, pollution: PollutionDegree) -> Length
pkg.iec.insulation.min_air_clearance_at_altitude(v_impulse: Voltage, pollution: PollutionDegree, altitude: Length) -> Length
pkg.iec.insulation.min_cti_rating(mat_group: MaterialGroup) -> Voltage
pkg.iec.insulation.min_creepage_distance(v_rms: Voltage, pollution: PollutionDegree, mat_group: MaterialGroup) -> Length
pkg.iec.insulation.grade_clearance_multiplier(grade: InsulationGrade) -> Ratio
pkg.iec.insulation.grade_creepage_multiplier(grade: InsulationGrade) -> Ratio
pkg.iec.insulation.required_clearance(v_impulse: Voltage, pollution: PollutionDegree, altitude: Length, grade: InsulationGrade) -> Length
pkg.iec.insulation.required_creepage(v_rms: Voltage, pollution: PollutionDegree, mat_group: MaterialGroup, grade: InsulationGrade) -> Length
pkg.iec.insulation.impulse_meets_category(rated_v_imp: Voltage, v_nominal: Voltage, ov_cat: OvervoltageCategory) per "IEC 60664-1:2020#Table-F.1"
pkg.iec.insulation.clearance_meets_iec_60664(clearance: Length, v_impulse: Voltage, pollution: PollutionDegree) per "IEC 60664-1:2020#Table-F.2"
pkg.iec.insulation.clearance_altitude_derated(clearance: Length, v_impulse: Voltage, pollution: PollutionDegree, altitude: Length) per "IEC 60664-1:2020#Table-A.2"
pkg.iec.insulation.basic_insulation_clearance(clearance: Length, v_impulse: Voltage, pollution: PollutionDegree, altitude: Length) per "IEC 60664-1:2020#5.1.6"
pkg.iec.insulation.reinforced_insulation_clearance_2x(clearance: Length, v_impulse: Voltage, pollution: PollutionDegree, altitude: Length) per "IEC 60664-1:2020#5.1.6"
pkg.iec.insulation.creepage_meets_iec_60664(creepage: Length, v_rms: Voltage, pollution: PollutionDegree, mat_group: MaterialGroup) per "IEC 60664-1:2020#Table-F.5"
pkg.iec.insulation.reinforced_insulation_creepage_2x(creepage: Length, v_rms: Voltage, pollution: PollutionDegree, mat_group: MaterialGroup) per "IEC 60664-1:2020#5.2.4"
pkg.iec.insulation.material_cti_valid(cti: Voltage, mat_group: MaterialGroup) per "IEC 60664-1:2020#4.8.1.3"
pkg.iec.insulation.reinforced_doubles_clearance(v_imp: Voltage in 330 V..8000 V, alt: Length in 0 m..5000 m)
pkg.iec.insulation.reinforced_doubles_creepage(v_rms: Voltage in 12 V..630 V)
pkg.iec.insulation.altitude_factor_monotonic(alt: Length in 0 m..5000 m)
pkg.iec.insulation.Iec60664InsulationSpec per "IEC 60664-1:2020#5.1"
pkg.iec.machine_safety.SilLevel {SIL1, SIL2, SIL3}
pkg.iec.machine_safety.StopCategory {Cat0, Cat1, Cat2}
pkg.iec.machine_safety.ControlSupplyMode {AcControl, DcControl}
pkg.iec.machine_safety.iec_60204_1_std: NormStandard
pkg.iec.machine_safety.iec_61508_1_std: NormStandard
pkg.iec.machine_safety.iec_62061_std: NormStandard
pkg.iec.machine_safety.max_control_circuit_voltage(mode: ControlSupplyMode) -> Voltage
pkg.iec.machine_safety.max_pe_bonding_resistance() -> Resistance
pkg.iec.machine_safety.min_insulation_resistance() -> Resistance
pkg.iec.machine_safety.pe_conductor_min_area(phase_area: Area) -> Area
pkg.iec.machine_safety.sil_pfh_upper_bound(sil: SilLevel) -> Frequency
pkg.iec.machine_safety.sil_pfh_lower_bound(sil: SilLevel) -> Frequency
pkg.iec.machine_safety.sil_min_diagnostic_coverage(sil: SilLevel) -> Ratio
pkg.iec.machine_safety.estop_stop_cat_allowed(cat: StopCategory) -> Bool
pkg.iec.machine_safety.safe_touch_voltage_limit(is_wet: Bool) -> Voltage
pkg.iec.machine_safety.control_voltage_ac_limit(v_ctrl: Voltage) per "IEC 60204-1:2016#9.1.1"
pkg.iec.machine_safety.control_voltage_dc_limit(v_ctrl: Voltage) per "IEC 60204-1:2016#9.1.1"
pkg.iec.machine_safety.pe_bonding_continuity(r_pe: Resistance) per "IEC 60204-1:2016#18.2.2"
pkg.iec.machine_safety.insulation_resistance_min(r_ins: Resistance) per "IEC 60204-1:2016#18.3"
pkg.iec.machine_safety.pe_cross_section_ok(pe_area: Area, phase_area: Area) per "IEC 60204-1:2016#5.2"
pkg.iec.machine_safety.estop_category_valid(cat: StopCategory) per "IEC 60204-1:2016#9.2.3.4.2"
pkg.iec.machine_safety.sil_pfh_in_band(pfh: Frequency, sil: SilLevel) per "IEC 61508-1:2010#Table-3"
pkg.iec.machine_safety.sil3_pfh_bound(pfh: Frequency) per "IEC 62061:2021#Table-3"
pkg.iec.machine_safety.safe_touch_voltage(v_touch: Voltage, is_wet: Bool) per "IEC 60204-1:2016#6.2"
pkg.iec.machine_safety.higher_sil_stricter_pfh(compare_top: Bool)
pkg.iec.machine_safety.pe_area_positive(phase_area: Area in 1 mm^2..120 mm^2)
pkg.iec.machine_safety.IecMachineSafetySpec per "IEC 60204-1:2016#4.1"
pkg.iec.power_motors.MotorEfficiencyClass {IE1, IE2, IE3, IE4}
pkg.iec.power_motors.MotorInsulationClass {ClassB, ClassF, ClassH}
pkg.iec.power_motors.MotorDutyType {S1, S2, S3, S4, S5, S6}
pkg.iec.power_motors.MotorPoleCount {P2, P4, P6}
pkg.iec.power_motors.MainsNominalSystem {V230Single, V400Three, V690Three}
pkg.iec.power_motors.BreakerTripCurve {TypeB, TypeC, TypeD}
pkg.iec.power_motors.OverloadTripClass {Class10A, Class10, Class20, Class30}
pkg.iec.power_motors.iec_60034_1_std: NormStandard
pkg.iec.power_motors.iec_60034_30_1_std: NormStandard
pkg.iec.power_motors.iec_60038_std: NormStandard
pkg.iec.power_motors.iec_60947_2_std: NormStandard
pkg.iec.power_motors.iec_60947_4_1_std: NormStandard
pkg.iec.power_motors.motor_ie_efficiency_min(cls: MotorEfficiencyClass, poles: MotorPoleCount, p_rated: Power) -> Ratio
pkg.iec.power_motors.insulation_temp_rise_limit(cls: MotorInsulationClass) -> Temp
pkg.iec.power_motors.insulation_hotspot_limit(cls: MotorInsulationClass) -> Temp
pkg.iec.power_motors.insulation_hotspot_allowance(cls: MotorInsulationClass) -> Temp
pkg.iec.power_motors.ambient_derated_temp_rise(cls: MotorInsulationClass, t_ambient: Temp) -> Temp
pkg.iec.power_motors.duty_thermal_factor(duty: MotorDutyType, cdf: Ratio) -> Ratio
pkg.iec.power_motors.duty_continuous_allowed(duty: MotorDutyType) -> Bool
pkg.iec.power_motors.motor_pole_pairs(poles: MotorPoleCount) -> Ratio
pkg.iec.power_motors.motor_sync_speed(freq: Frequency, poles: MotorPoleCount) -> AngularVelocity
pkg.iec.power_motors.motor_slip(omega_sync: AngularVelocity, omega_rotor: AngularVelocity) -> Ratio
pkg.iec.power_motors.motor_rated_torque(p_mech: Power, omega_rotor: AngularVelocity) -> Torque
pkg.iec.power_motors.motor_input_power(p_mech: Power, efficiency: Ratio) -> Power
pkg.iec.power_motors.motor_line_current_3ph(p_mech: Power, v_line: Voltage, efficiency: Ratio, power_factor: Ratio) -> Current
pkg.iec.power_motors.motor_service_factor_power(p_rated: Power, service_factor: Ratio) -> Power
pkg.iec.power_motors.mains_nominal_voltage(sys: MainsNominalSystem) -> Voltage
pkg.iec.power_motors.mains_voltage_min(sys: MainsNominalSystem) -> Voltage
pkg.iec.power_motors.mains_voltage_max(sys: MainsNominalSystem) -> Voltage
pkg.iec.power_motors.breaker_magnetic_trip_low(curve: BreakerTripCurve, i_n: Current) -> Current
pkg.iec.power_motors.breaker_magnetic_trip_high(curve: BreakerTripCurve, i_n: Current) -> Current
pkg.iec.power_motors.overload_min_trip_time_7_2x(cls: OverloadTripClass) -> Time
pkg.iec.power_motors.overload_max_trip_time_7_2x(cls: OverloadTripClass) -> Time
pkg.iec.power_motors.breaker_ics_min_ratio(is_industrial_heavy: Bool) -> Ratio
pkg.iec.power_motors.motor_meets_ie_efficiency(eff: Ratio, cls: MotorEfficiencyClass, poles: MotorPoleCount, p_rated: Power) per "IEC 60034-30-1:2014#Table-6"
pkg.iec.power_motors.motor_temp_rise_within_class(delta_t: Temp, cls: MotorInsulationClass) per "IEC 60034-1:2022#Table-7"
pkg.iec.power_motors.motor_hotspot_within_class(t_hotspot: Temp, cls: MotorInsulationClass) per "IEC 60034-1:2022#Table-7"
pkg.iec.power_motors.motor_rise_derated_ambient(delta_t: Temp, cls: MotorInsulationClass, t_ambient: Temp) per "IEC 60034-1:2022#8.10"
pkg.iec.power_motors.motor_service_factor_band(sf: Ratio) per "IEC 60034-1:2022#5.2"
pkg.iec.power_motors.motor_slip_operating_band(omega_sync: AngularVelocity, omega_rotor: AngularVelocity) per "IEC 60034-1:2022#9.4"
pkg.iec.power_motors.motor_torque_meets_load(t_load: Torque, p_mech: Power, omega_rotor: AngularVelocity) per "IEC 60034-1:2022#9.3"
pkg.iec.power_motors.motor_duty_s1_or_s6_continuous(duty: MotorDutyType) per "IEC 60034-1:2022#4.2"
pkg.iec.power_motors.mains_voltage_tolerance_iec_60038(v_actual: Voltage, sys: MainsNominalSystem) per "IEC 60038:2009#Table-1"
pkg.iec.power_motors.breaker_icu_clears_fault(i_cu: Current, i_sc_prospective: Current) per "IEC 60947-2:2016#4.3.6.2"
pkg.iec.power_motors.breaker_ics_meets_ratio(i_cs: Current, i_cu: Current, is_industrial_heavy: Bool) per "IEC 60947-2:2016#4.3.6.3"
pkg.iec.power_motors.breaker_magnetic_trip_band(i_trip: Current, curve: BreakerTripCurve, i_n: Current) per "IEC 60947-2:2016#8.3.3.3"
pkg.iec.power_motors.overload_trip_time_in_class(t_trip: Time, cls: OverloadTripClass) per "IEC 60947-4-1:2018#Table-2"
pkg.iec.power_motors.contactor_thermal_current_margin(i_th: Current, i_motor_flc: Current) per "IEC 60947-4-1:2018#5.7.4"
pkg.iec.power_motors.ie4_exceeds_ie3_4pole(p_rated: Power in 0.75 kW..110 kW)
pkg.iec.power_motors.ie3_exceeds_ie2_4pole(p_rated: Power in 0.75 kW..110 kW)
pkg.iec.power_motors.insulation_rise_monotonic(is_top: Bool)
pkg.iec.power_motors.mains_band_symmetric_ten_percent(is_high: Bool)
pkg.iec.power_motors.overload_class_monotonic(is_top: Bool)
pkg.iec.power_motors.IecPowerMotorsSpec per "IEC 60034-1:2022#4.1"
