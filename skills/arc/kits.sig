# arc-dev gen-sig kits (114 symbols) @generated
# query: rg -i 'WORD' skills/arc/kits.sig
kits.gearbox.WormHelicalReducer(duty: Duty, choices: Choices) [solid]
kits.gearbox.Drive(duty: Duty, gears: GearChoices, losses: LossChoices) [spec]
kits.gearbox.WormPair(gears: GearChoices) [spec]
kits.gearbox.ToothPair(ratio: Ratio, gears: GearChoices) [spec]
kits.gearbox.Duty(power: Power, speed: AngularVelocity, years: Ratio, days: Count, shifts: Count, shift_hours: Ratio, shock: Ratio) [spec]
kits.gearbox.ShaftFit {H6, H7, J6, K6, M6, N6}
kits.gearbox.apply_shaft_fit(d: Length, fit: ShaftFit) -> Length
kits.gearbox.KeySeat(place: Text, shaft_d: Length, hub: Length, setback: Length, torque: Torque, limit: Stress, given_width: Length = 0 mm, given_length: Length = 0 mm, given_at: Length = -1 mm) [spec]
kits.gearbox.setback() -> Length
kits.gearbox.steel_hub_crush_limit() -> Stress
kits.gearbox.iron_hub_crush_limit() -> Stress
kits.gearbox.shaft_twist_limit() -> Stress
kits.gearbox.WormLine(pair: WormPair, drive: Drive, choices: Choices) [spec]
kits.gearbox.MiddleLine(tooth_pair: ToothPair, worm_pair: WormPair, drive: Drive, choices: Choices) [spec]
kits.gearbox.OutputLine(pair: ToothPair, middle: MiddleLine, drive: Drive, choices: Choices) [spec]
kits.gearbox.hypot_force(a: Force, b: Force) -> Force
kits.gearbox.tooth_angle() -> Angle
kits.gearbox.AngularFactor(lean: Angle, fill: Ratio) [spec]
kits.gearbox.BearingLife(place: Text, load: Force, dynamic: Force, speed: AngularVelocity, power: Ratio, duty: Duty) [spec]
kits.gearbox.AngularPair(first: Force, second: Force, push: Force, lean: Angle, dynamic: Force, static: Force) [spec]
kits.gearbox.WormLoads(pair: WormPair, drive: Drive, line: WormLine, duty: Duty, choices: Choices) [spec]
kits.gearbox.MiddleSide(turn: Ratio, tooth_pair: ToothPair, worm_pair: WormPair, drive: Drive, line: MiddleLine, choices: Choices) [spec]
kits.gearbox.MiddleLoads(tooth_pair: ToothPair, worm_pair: WormPair, drive: Drive, line: MiddleLine, duty: Duty, choices: Choices) [spec]
kits.gearbox.OutputLoads(pair: ToothPair, drive: Drive, line: OutputLine, duty: Duty, choices: Choices) [spec]
kits.gearbox.GearChoices(motor_speed: AngularVelocity, belt_ratio: Ratio, worm_ratio: Ratio, worm_starts: Count, worm_module: Length, worm_q: Ratio, centre: Length, module: Length, pinion_teeth: Count = 0, gear_teeth: Count = 0, helix: Angle = 0 deg, width: Length, gear_hand: Text) [spec]
kits.gearbox.LossChoices(belt: Ratio, worm: Ratio, helical: Ratio, bearings: Ratio, coupling: Ratio) [spec]
kits.gearbox.WormShaftChoices(end_d: Length, end_length: Length, sleeve_length: Length, seat_d: Length, step_d: Length, shoulder_d: Length, inset: Length, ring_length: Length, left_step: Length, left_shoulder: Length, right_shoulder: Length, right_step: Length, far_play: Length, tail: Length, fixed_bearing: TaperedRollerCode, fixed_code: Text, fixed_rating: Force, fixed_lean: Angle, far_bearing: DeepGrooveCode, far_code: Text, far_rating: Force, belt_pull: Force, key_length: Length = 0 mm, key_at: Length = -1 mm) [spec]
kits.gearbox.MiddleShaftChoices(seat_d: Length, gear_seat_d: Length, collar_d: Length, collar_length: Length, left_gap: Length, right_gap: Length, bearing: AngularContactCode, bearing_code: Text, bearing_rating: Force, bearing_static: Force, bearing_lean: Angle, key_width: Length = 0 mm, pinion_key: Length = 0 mm, pinion_key_at: Length = -1 mm, wheel_key: Length = 0 mm, wheel_key_at: Length = -1 mm) [spec]
kits.gearbox.OutputShaftChoices(end_d: Length, end_length: Length, sleeve_length: Length, seat_d: Length, gear_seat_d: Length, hub_length: Length, left_gap: Length, right_gap: Length, tail: Length, bearing: AngularContactCode, bearing_code: Text, bearing_rating: Force, bearing_static: Force, bearing_lean: Angle, coupling_pull: Force, end_key: Length = 0 mm, end_key_at: Length = -1 mm, gear_key: Length = 0 mm, gear_key_at: Length = -1 mm) [spec]
kits.gearbox.FitChoices(bearing: ShaftFit, hub: ShaftFit, end: ShaftFit) [spec]
kits.gearbox.MaterialChoices(worm_shaft: Text = "", shafts: Text = "", gears: Text = "", keys: Text = "", wheel_rim: Text = "", wheel_hub: Text = "") [spec]
kits.gearbox.LayoutChoices(worm_on_top: Bool = true, input_left: Bool = true, output_front: Bool = true, pinion_first: Bool = true) [spec]
kits.gearbox.ReportedData(power_motor: Text = "", power_i: Text = "", power_ii: Text = "", power_iii: Text = "", power_out: Text = "", torque_motor: Text = "", torque_i: Text = "", torque_ii: Text = "", torque_iii: Text = "", torque_out: Text = "") [spec]
kits.gearbox.SheetChoices(sheet: Text = "A0", scale: Ratio = 0.5, views: List<Text> = ["front", "left", "section"], open: List<Open> = [], reported: ReportedData = ReportedData()) [spec]
kits.gearbox.Choices(gears: GearChoices, losses: LossChoices, worm_shaft: WormShaftChoices, middle_shaft: MiddleShaftChoices, output_shaft: OutputShaftChoices, fits: FitChoices, materials: MaterialChoices, layout: LayoutChoices = LayoutChoices(), housing: HousingChoices = HousingChoices(), hardware: HardwareChoices = HardwareChoices(), sheet: SheetChoices = SheetChoices()) [spec]
kits.gearbox.PositiveLen = Length require self > 0 mm
kits.gearbox.OilFlinger(item_name: Text, bore: PositiveLen, outer_d: PositiveLen, flange_d: PositiveLen, total_len: PositiveLen, flange_at: Length, flange_len: PositiveLen) [solid]
kits.gearbox.PlainSleeve(item_name: Text, bore: PositiveLen, d: PositiveLen, length: PositiveLen, mat: Text = "GX15") [solid]
kits.gearbox.BomShim(item_name: Text, bore: PositiveLen, d: PositiveLen, thick: PositiveLen, pcd: PositiveLen, bolts: Count, bolt_d: PositiveLen, turn: Angle = 0 deg) [solid]
kits.gearbox.BomSeal(item_name: Text, bore: PositiveLen, outside: PositiveLen, width: PositiveLen) [solid]
kits.gearbox.BomBolt(item_name: Text, size: BoltSize, length: PositiveLen, mat: Text = "Steel CT3") [solid]
kits.gearbox.BomKey(item_name: Text, item_code: Text, width: PositiveLen, height: PositiveLen, length: PositiveLen, mat: Text = "Steel C45") [solid]
kits.gearbox.BomKeyway(width: PositiveLen, depth: PositiveLen, length: PositiveLen) [spec]
kits.gearbox.BomHubKeyway(bore: PositiveLen, width: PositiveLen, hub_depth: PositiveLen, length: PositiveLen) [spec]
kits.gearbox.BomTaperBearing(item_name: Text, size: TaperedRollerCode, bom_code: Text) [spec]
kits.gearbox.BomAngularBearing(item_name: Text, size: AngularContactCode, bom_code: Text) [spec]
kits.gearbox.BomBallBearing(item_name: Text, size: DeepGrooveCode, bom_code: Text) [spec]
kits.gearbox.ConveyorSpec() [spec]
kits.gearbox.Golden() [spec]
kits.gearbox.GoldenGear() [spec]
kits.gearbox.HousingBase(layout: HousingLayout, hw: HousingHardware) [solid]
kits.gearbox.InspectionGasket(opening_w: Length = 100 mm, opening_h: Length = 120 mm, margin_x: Length = 18 mm, margin_y: Length = 15 mm, thick: Length = 1.5 mm, corner_r: Length = 6 mm, bolt_hole_d: Length = 9 mm, bolt_edge_x: Length = 8 mm, bolt_edge_y: Length = 11.5 mm) [solid]
kits.gearbox.InspectionCover(opening_w: Length = 100 mm, opening_h: Length = 120 mm, margin_x: Length = 18 mm, margin_y: Length = 15 mm, thick: Length = 5.7 mm, corner_r: Length = 6 mm, bolt_hole_d: Length = 9 mm, bolt_edge_x: Length = 8 mm, bolt_edge_y: Length = 11.5 mm) [solid]
kits.gearbox.BreatherGasket(thread_d: Length = 27 mm per "ARC REDUCER-1:2026#breather-plug", od: Length = 38.3 mm per "ARC REDUCER-1:2026#breather-plug", thick: Length = 1.0 mm per "ARC REDUCER-1:2026#breather-plug") [solid]
kits.gearbox.BreatherBody(thread_d: Length = 27 mm per "ARC REDUCER-1:2026#breather-plug", pitch: Length = 2 mm per "ARC REDUCER-1:2026#breather-plug", stem_len: Length = 14.5 mm per "ARC REDUCER-1:2026#breather-plug", collar_d: Length = 36.3 mm per "ARC REDUCER-1:2026#breather-plug", collar_len: Length = 5.6 mm per "ARC REDUCER-1:2026#breather-plug", neck_d: Length = 25.0 mm per "ARC REDUCER-1:2026#breather-plug", neck_len: Length = 13.0 mm per "ARC REDUCER-1:2026#breather-plug", bore_d: Length = 15.3 mm per "ARC REDUCER-1:2026#breather-plug") [solid]
kits.gearbox.BreatherCap(collar_d: Length = 36.3 mm per "ARC REDUCER-1:2026#breather-plug", head_len: Length = 6.0 mm per "ARC REDUCER-1:2026#breather-plug", skirt_d: Length = 32.3 mm per "ARC REDUCER-1:2026#breather-plug", skirt_bore: Length = 25.1 mm per "ARC REDUCER-1:2026#breather-plug", skirt_len: Length = 15.5 mm per "ARC REDUCER-1:2026#breather-plug", vent_d: Length = 3.0 mm per "ARC REDUCER-1:2026#breather-plug") [solid]
kits.gearbox.BreatherPlug(thread_d: Length = 27 mm per "ARC REDUCER-1:2026#breather-plug", pitch: Length = 2 mm per "ARC REDUCER-1:2026#breather-plug", lift: Length = 18.0 mm per "ARC REDUCER-1:2026#breather-plug", stem_len: Length = 14.5 mm per "ARC REDUCER-1:2026#breather-plug", collar_d: Length = 36.3 mm per "ARC REDUCER-1:2026#breather-plug", collar_len: Length = 5.6 mm per "ARC REDUCER-1:2026#breather-plug", neck_d: Length = 25.0 mm per "ARC REDUCER-1:2026#breather-plug", neck_len: Length = 13.0 mm per "ARC REDUCER-1:2026#breather-plug", bore_d: Length = 15.3 mm per "ARC REDUCER-1:2026#breather-plug", head_len: Length = 6.0 mm per "ARC REDUCER-1:2026#breather-plug", skirt_d: Length = 32.3 mm per "ARC REDUCER-1:2026#breather-plug", skirt_bore: Length = 25.1 mm per "ARC REDUCER-1:2026#breather-plug", skirt_len: Length = 15.5 mm per "ARC REDUCER-1:2026#breather-plug", vent_d: Length = 3.0 mm per "ARC REDUCER-1:2026#breather-plug") [solid]
kits.gearbox.OilScraper(length: Length = 12.6 mm, width: Length = 6.5 mm, height: Length = 10 mm) [solid]
kits.gearbox.DrainPlug(thread_d: Length = 20 mm per "ARC REDUCER-1:2026#drain-plug", pitch: Length = 1.5 mm per "ARC REDUCER-1:2026#drain-plug", thread_len: Length = 14.1 mm per "ARC REDUCER-1:2026#drain-plug", flange_d: Length = 30 mm per "ARC REDUCER-1:2026#drain-plug", flange_len: Length = 4.4 mm per "ARC REDUCER-1:2026#drain-plug", hex_af: Length = 21 mm per "ARC REDUCER-1:2026#drain-plug", head_len: Length = 9 mm per "ARC REDUCER-1:2026#drain-plug") [solid]
kits.gearbox.DrainGasket(thread_d: Length = 20 mm per "ARC REDUCER-1:2026#drain-plug", od: Length = 30 mm per "ARC REDUCER-1:2026#drain-plug", thick: Length = 2.6 mm per "ARC REDUCER-1:2026#drain-plug") [solid]
kits.gearbox.dipstick_stem_len(tip_len: Length, gauge_len: Length, top_len: Length) -> Length
kits.gearbox.Dipstick(thread_d: Length = 12 mm per "ARC REDUCER-1:2026#oil-dipstick", pitch: Length = 1.5 mm per "ARC REDUCER-1:2026#oil-dipstick", stem_d: Length = 6 mm per "ARC REDUCER-1:2026#oil-dipstick", tip_len: Length = 15.6 mm per "ARC REDUCER-1:2026#oil-dipstick", gauge_len: Length = 22.5 mm per "ARC REDUCER-1:2026#oil-dipstick", top_len: Length = 74.8 mm per "ARC REDUCER-1:2026#oil-dipstick", neck_len: Length = 11.0 mm per "ARC REDUCER-1:2026#oil-dipstick", washer_d: Length = 18 mm per "ARC REDUCER-1:2026#oil-dipstick", washer_t: Length = 1.2 mm per "ARC REDUCER-1:2026#oil-dipstick", knob_d: Length = 18 mm per "ARC REDUCER-1:2026#oil-dipstick", knob_len: Length = 6 mm per "ARC REDUCER-1:2026#oil-dipstick") [solid]
kits.gearbox.bolt_of_d(d: Length) -> BoltSize
kits.gearbox.foundation_bolt_size(centre: Length) -> BoltSize
kits.gearbox.lug_bolt_size(d1_d: Length) -> BoltSize
kits.gearbox.flange_bolt_size(d2_d: Length) -> BoltSize
kits.gearbox.cover_bolt_size(bearing_od: Length) -> BoltSize
kits.gearbox.cover_bolt_count(bearing_od: Length) -> Count
kits.gearbox.cover_bolt_pcd(bearing_od: Length) -> Length
kits.gearbox.cover_flange_od(bearing_od: Length) -> Length
kits.gearbox.clearance_hole_d(size: BoltSize) -> Length
kits.gearbox.spotface_d(size: BoltSize) -> Length
kits.gearbox.tap_depth(size: BoltSize) -> Length
kits.gearbox.drill_depth(size: BoltSize) -> Length
kits.gearbox.taper_pin_d(flange_bolt_d: Length) -> Length
kits.gearbox.seal_outer_d(shaft_d: Length) -> Length
kits.gearbox.seal_width(shaft_d: Length) -> Length
kits.gearbox.standard_bolt_len(min_len: Length) -> Length
kits.gearbox.bolt_stack_len(size: BoltSize, grip: Length) -> Length
kits.gearbox.or_len(pick: Length, fallback: Length) -> Length
kits.gearbox.jam_nut(size: BoltSize, given_height: Length = 0 mm, mat: Text = "Steel CT3") [solid]
kits.gearbox.FastenerSpec(size: BoltSize, length: Length, given_hole_d: Length = 0 mm, given_spotface_d: Length = 0 mm, given_tap: Length = 0 mm, given_drill: Length = 0 mm) [spec]
kits.gearbox.CoverHardware(bearing_od: Length, flange_thick: Length = 13 mm, given_d: Length = 0 mm, given_count: Count = 0, given_pcd: Length = 0 mm, given_flange_od: Length = 0 mm, given_shim_od: Length = 0 mm, given_len: Length = 0 mm, given_tap: Length = 0 mm, given_shim: Length = 0 mm) [spec]
kits.gearbox.SealSpec(shaft_d: Length, given_od: Length = 0 mm, given_width: Length = 0 mm) [spec]
kits.gearbox.PinSpec(flange_bolt_d: Length, grip: Length = 35 mm, given_d: Length = 0 mm, given_len: Length = 0 mm, given_hole_d: Length = 0 mm) [spec]
kits.gearbox.HardwareChoices(foundation_d: Length = 0 mm, foot_hole_d: Length = 0 mm, foot_hole_depth: Length = 0 mm, spotface_d: Length = 0 mm, spotface_depth: Length = 0 mm, lug_d: Length = 0 mm, lug_len: Length = 0 mm, lug_hole_depth: Length = 0 mm, flange_d: Length = 0 mm, flange_len: Length = 0 mm, flange_depth_base: Length = 0 mm, flange_depth_lid: Length = 0 mm, pin_d: Length = 0 mm, pin_len: Length = 0 mm, pin_hole_d: Length = 0 mm, pin_depth_base: Length = 0 mm, pin_depth_lid: Length = 0 mm, jack_d: Length = 0 mm, jack_len: Length = 0 mm, jack_nut_h: Length = 0 mm, win_d: Length = 0 mm, win_len: Length = 0 mm, win_tap: Length = 0 mm, win_drill: Length = 0 mm, worm_d: Length = 0 mm, worm_n: Count = 0, worm_pcd: Length = 0 mm, worm_od: Length = 0 mm, worm_len: Length = 0 mm, worm_tap: Length = 0 mm, worm_shim: Length = 0 mm, worm_cart_shim: Length = 0 mm, mid_d: Length = 0 mm, mid_n: Count = 0, mid_pcd: Length = 0 mm, mid_od: Length = 0 mm, mid_len: Length = 0 mm, mid_tap: Length = 0 mm, mid_shim: Length = 0 mm, out_d: Length = 0 mm, out_n: Count = 0, out_pcd: Length = 0 mm, out_od: Length = 0 mm, out_shim_od: Length = 0 mm, out_len: Length = 0 mm, out_tap: Length = 0 mm, out_shim: Length = 0 mm, worm_seal_od: Length = 0 mm, worm_seal_w: Length = 0 mm, out_seal_od: Length = 0 mm, out_seal_w: Length = 0 mm) [spec]
kits.gearbox.HousingHardware(centre: Length, worm_bearing_od: Length, mid_bearing_od: Length, out_bearing_od: Length, worm_seal_d: Length, out_seal_d: Length, choices: HardwareChoices, foot_grip: Length = 28 mm, lug_grip: Length = 140 mm, flange_grip: Length = 35 mm) [spec]
kits.gearbox.HousingChoices(wall: Length = 0 mm, inner_half: Length = 0 mm, base_x_left: Length = 0 mm, base_x_right: Length = 0 mm, lid_x_left: Length = 0 mm, z_bot: Length = 0 mm, z_foot_top: Length = 0 mm, z_recess: Length = 0 mm, z_top: Length = 0 mm, foot_x_left: Length = 0 mm, foot_width: Length = 0 mm, flange_width: Length = 0 mm, flange_x_left: Length = 0 mm, flange_x_right: Length = 0 mm, base_rim_h: Length = 0 mm, lid_rim_h: Length = 0 mm, boss2_od: Length = 0 mm, boss3_od: Length = 0 mm, boss_proj: Length = 0 mm, lug_z_bot: Length = 0 mm, lug_z_top: Length = 0 mm, lug_proj: Length = 0 mm, lug2_l_x: Length = 0 mm, lug2_r_x: Length = 0 mm, lug3_l_x: Length = 0 mm, lug3_r_x: Length = 0 mm, lug_bolt_x0: Length = 0 mm, lug_bolt_x1: Length = 0 mm, lug_bolt_x2: Length = 0 mm, lug_bolt_x3: Length = 0 mm, lug_bolt_back_off: Length = 0 mm, end_x_l: Length = 0 mm, end_x_r: Length = 0 mm, end_y_off: Length = 0 mm, pin_l_x: Length = 0 mm, pin_l_y_off: Length = 0 mm, pin_r_x: Length = 0 mm, pin_r_y_off: Length = 0 mm, jack_x: Length = 0 mm, foot_bolt_x0: Length = 0 mm, foot_bolt_x1: Length = 0 mm, foot_bolt_x2: Length = 0 mm, foot_bolt_y_off: Length = 0 mm, worm_y_g: Length = 0 mm, worm_bore_d: Length = 0 mm, post_bore_x_g: Length = 0 mm, post_end_bore_d: Length = 0 mm, post_end_bore_x_g: Length = 0 mm, worm_bolt_half: Length = 0 mm, boss2_bolt_xy: Length = 0 mm, boss3_bolt_x_off: Length = 0 mm, boss3_bolt_y_low: Length = 0 mm, boss3_bolt_y_high: Length = 0 mm, oil_low: Length = 0 mm, oil_high: Length = 0 mm, mid_join_off: Length = 0 mm, out_join_off: Length = 0 mm, worm_join_x: Length = 0 mm) [spec]
kits.gearbox.HousingLayout(worm_pair: WormPair, tooth_pair: ToothPair, worm_line: WormLine, middle_line: MiddleLine, output_line: OutputLine, choices: Choices, housing: HousingChoices = HousingChoices()) [spec]
kits.gearbox.HousingLid(layout: HousingLayout, hw: HousingHardware) [solid]
kits.gearbox.CompactReducer() [spec]
kits.gearbox.MidShaftSolid(line: MiddleLine, choices: Choices) [solid]
kits.gearbox.HelicalPinion(pair: ToothPair, key: KeySeat, choices: Choices) [solid]
kits.gearbox.WormWheelRim(pair: WormPair, choices: Choices) [solid]
kits.gearbox.WormWheelHub(pair: WormPair, key: KeySeat, choices: Choices) [solid]
kits.gearbox.WormWheel(pair: WormPair, key: KeySeat, choices: Choices) [solid]
kits.gearbox.MidClosedCover(item_name: Text, bearing_od: Length, flange_d: Length, across: Length, bolt_hole_d: Length, bolts: Count, turn: Angle, flange_len: Length = 13.0 mm, spigot_x: Length = 15.0 mm, spigot_len: Length = 3.5 mm) [solid]
kits.gearbox.MidAssembly(tooth_pair: ToothPair, worm_pair: WormPair, line: MiddleLine, choices: Choices, hw: HousingHardware) [solid]
kits.gearbox.OutShaftSolid(line: OutputLine, choices: Choices) [solid]
kits.gearbox.DrivenHelicalGear(pair: ToothPair, key: KeySeat, choices: Choices) [solid]
kits.gearbox.OutOpenCover(bearing_od: Length, seal_bore: Length, seal_od: Length, seal_w: Length, flange_d: Length, across: Length, bolt_hole_d: Length, bolts: Count, turn: Angle, seal_x: Length = 4.8 mm, spigot_len: Length = 2.8 mm) [solid]
kits.gearbox.OutClosedCover(bearing_od: Length, flange_d: Length, across: Length, bolt_hole_d: Length, bolts: Count, turn: Angle, face_off: Length = 2.0 mm, flange_end: Length = 21.0 mm, spigot_x: Length = 27.0 mm, spigot_len: Length = 8.3 mm) [solid]
kits.gearbox.OutAssembly(pair: ToothPair, line: OutputLine, choices: Choices, hw: HousingHardware) [solid]
kits.gearbox.WormShaftSolid(pair: WormPair, line: WormLine, choices: Choices) [solid]
kits.gearbox.WormCartridge(bearing_od: Length, barrel_d: Length, flange_d: Length, across: Length, bolt_hole_d: Length, bolts: Count, turn: Angle, body_len: Length = 6.7 mm, barrel_len: Length = 61.4 mm, lip_len: Length = 13.94 mm, lip_bore_gap: Length = 7 mm) [solid]
kits.gearbox.WormOpenCover(bearing_od: Length, seal_bore: Length, seal_od: Length, seal_w: Length, flange_d: Length, across: Length, bolt_hole_d: Length, bolts: Count, turn: Angle, flange_len: Length = 7.1 mm, body_len: Length = 14.2 mm, spigot_len: Length = 11.12 mm) [solid]
kits.gearbox.WormAssembly(pair: WormPair, line: WormLine, choices: Choices, hw: HousingHardware) [solid]
kits.gearbox.DrivenGear(pair: ToothPair, shift: Count = 0, rim_width: Length = 100 mm, hub_len: Length = 196 mm, bore_d: Length = 120 mm, hole_pcd: Length = 296 mm, rim_id: Length = 415 mm, web_recess: Length = 20 mm, hole_d: Length = 40 mm, hub_r: Length = 0 mm, kw_w: Length = 0 mm, kw_depth_total: Length = 131 mm, chamfer: Length = 2 mm, fillet_r: Length = 8 mm, end_fillet_r: Length = 4 mm, draft: Angle = 7 deg, accuracy: Text = "8", material_name: Text = "STEEL C45", title_project: Text = "CHAIN CONVEYOR DRIVE SYSTEM DESIGN", title_name: Text = "DRIVEN HELICAL GEAR", title_number: Text = "ARCHEE-L01-01", title_drawn: Text = "Archee", title_guided: Text = "", title_organisation: Text = "Archee Studio") [solid]
kits.gearbox.or_text(pick: Text, fallback: Text) -> Text
kits.gearbox.comma_num(x: Ratio, decimals: Count) -> Text
kits.gearbox.shaft_fit_code(fit: ShaftFit) -> Text
kits.gearbox.fit_note(fits: FitChoices) -> Text
kits.gearbox.assembly_notes(fits: FitChoices) -> List<Text>
kits.gearbox.TechData(duty: Duty, drive: Drive, gears: GearChoices, tooth_pair: ToothPair, reported: ReportedData = ReportedData()) [spec]
