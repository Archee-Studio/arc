use arc_design::Holds::{Plain, Record};
use arc_design::{Word, word};

const ID: Word = word("id", Plain("text"), "its name in this record");
const ROUGH: Word = word("roughness_m", Plain("length"), "roughness of the pipe wall");
const WIDE: Word = word("diameter_m", Plain("length"), "inside diameter");

pub(crate) const WORDS: &[Word] = &[
    word(
        "fluid",
        Record(&[
            word("name", Plain("text"), "what flows"),
            word("density_kg_m3", Plain("density"), "mass per volume"),
            word("viscosity_Pa_s", Plain("number"), "dynamic viscosity"),
            word("conductivity_W_mK", Plain("number"), "heat conductivity"),
            word("specific_heat_J_kgK", Plain("number"), "specific heat"),
        ]),
        "what flows through the pipes",
    ),
    ROUGH,
    word(
        "runs",
        Record(&[
            ID,
            word(
                "points_m",
                Plain("list"),
                "the corners of the pipe, as in `path`",
            ),
            WIDE,
        ]),
        "pipes given by their path",
    ),
    word(
        "marks",
        Record(&[
            word("name", Plain("text"), "the name a flow case uses"),
            word("at_m", Plain("list"), "the point it names"),
        ]),
        "names for points on the runs",
    ),
    word("nodes", Record(&[ID]), "the points branches run between"),
    word(
        "branches",
        Record(&[
            ID,
            word("from_node", Plain("text"), "where it starts"),
            word("to_node", Plain("text"), "where it ends"),
            word("length_m", Plain("length"), "length of the pipe"),
            WIDE,
            ROUGH,
            word("fittings", Plain("list"), "ids of bends, tees and valves"),
            word(
                "heat",
                Record(&[
                    word("heat_W", Plain("power"), "heat put in"),
                    word(
                        "wall_temperature_C",
                        Plain("number"),
                        "wall temperature in °C",
                    ),
                ]),
                "heat through the wall",
            ),
        ]),
        "pipes given by their length",
    ),
    word(
        "flow_cases",
        Record(&[
            ID,
            word(
                "pressures",
                Record(&[
                    word("node", Plain("text"), "where"),
                    word("pressure_Pa", Plain("stress"), "the pressure held there"),
                ]),
                "points at a known pressure",
            ),
            word(
                "flows",
                Record(&[
                    word("node", Plain("text"), "where"),
                    word("flow_kg_s", Plain("number"), "mass put in each second"),
                ]),
                "points with a known flow",
            ),
            word(
                "available_head_Pa",
                Plain("stress"),
                "the most pressure the pump gives",
            ),
            word(
                "velocity_limit_m_s",
                Plain("velocity"),
                "the fastest it may flow",
            ),
            word(
                "inlet_temperature_C",
                Plain("number"),
                "inlet temperature in °C",
            ),
            word(
                "ambient_temperature_C",
                Plain("number"),
                "air temperature in °C",
            ),
            word(
                "temperature_limit_C",
                Plain("number"),
                "the hottest it may get in °C",
            ),
        ]),
        "what is pumped and what must hold",
    ),
    word(
        "heat_sinks",
        Record(&[
            ID,
            word("base_width_m", Plain("length"), "width of the base"),
            word("base_length_m", Plain("length"), "length of the base"),
            word("fin_height_m", Plain("length"), "height of a fin"),
            word("fin_thickness_m", Plain("length"), "thickness of a fin"),
            word("fin_count", Plain("number"), "how many fins"),
            word(
                "conductivity_W_mK",
                Plain("number"),
                "heat conductivity of the metal",
            ),
            word("heat_load_W", Plain("power"), "heat to carry away"),
            word(
                "approach_velocity_m_s",
                Plain("velocity"),
                "speed of the air",
            ),
            word("branch", Plain("text"), "the branch that feeds it"),
        ]),
        "finned coolers",
    ),
];
