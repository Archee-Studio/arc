# Strength and failure

| Term | Vietnamese | People say | What it is | Settle first | In Arc |
| --- | --- | --- | --- | --- | --- |
| stress | ứng suất | force squeezed into a small area; how hard the metal is working | force divided by the area that carries it | load, section, material | std/strength |
| yield strength | giới hạn chảy | when it stays bent; bends and does not spring back | the stress where a material stays deformed | material, heat treatment | steel_strength |
| safety factor | hệ số an toàn | how much stronger than needed; margin so it does not break; how strong should it be to be safe | strength divided by the stress in use | what happens if it fails, how sure the load is | check |
| stiffness | độ cứng vững | it flexes too much; feels floppy; bends under load; make it stronger so it does not bend | how little a part moves under load | load, allowed movement | beam_load |
| deflection | độ võng | how much it sags; droops in the middle; bends too much under weight | how far a part moves under load | load, span, limit | beam_load |
| hardness | độ cứng | scratches easily; wears out; dents | resistance to being dented or worn | contact, process, HRC or HB value | steel_strength |
| fatigue | mỏi | broke after months though it was strong enough; cracks from repeated loading; snapped after a while; breaks again and again | cracking caused by many load cycles | load range, cycles, notches | shaft_fatigue |
| stress concentration | tập trung ứng suất | cracks start at the corner; always breaks at the notch | a local rise of stress at a hole, notch or sharp step | shape, radius | start_fillet |
| buckling | mất ổn định | long thin rod bows out when pushed; column folds sideways | sudden sideways bending of a slender part in compression | length, ends, section, load | column_load |
| torque | mô-men xoắn | twisting force; how hard it turns; turning strength | force times its distance from the axis | power, speed | drive_step |
| bending moment | mô-men uốn | force trying to bend the bar; long handle makes it worse | load times its distance from the section | loads, supports | beam_load |
| shear | lực cắt | cut like scissors; pin gets chopped | load that slides one face across another | load, area, planes cut | guide |
| bearing life | tuổi thọ ổ lăn | how long before the bearing fails; how many hours it runs | hours or turns that 90 percent of bearings outlast | load, speed, hours wanted | bearing_life |
| shock load | tải va đập | sudden hits; jerks; it slams | load applied suddenly, higher than the steady one | how often, how sudden, service factor | check |
| resonance | cộng hưởng | shakes badly at one speed; hums and vibrates at some rpm | large vibration when a load matches a natural frequency | speed range, mass, stiffness | rpm |
| dynamic balance | cân bằng động | vibrates when fast; heavier on one side; shaking at high speed | mass placed evenly so a turning part does not shake | speed, mass, grade | g |
| moment of inertia | mô men quán tính | MASSPROP; how hard it is to bend the shape; how hard it is to spin up | a number for how a section resists bending, or how a mass resists turning | which axis, section or mass | guide |
| finite element analysis | phân tích phần tử hữu hạn | FEA; FEM; colour picture of the stress; simulate the load | finding stress by cutting the shape into many small pieces | loads, holds, material | guide |
