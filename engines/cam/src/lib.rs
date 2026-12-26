#![forbid(unsafe_code)]

pub mod cnc;
pub mod emit;
mod engine;
pub mod error;
mod fixture_gen;
mod flat_pattern;
pub mod geom;
mod id;
mod nesting;
mod part;
pub mod shop;
pub mod steps;
pub mod tables;
mod toolpath;
pub mod trochoidal;
pub mod verify;
mod words;

pub use emit::{default_target, gcode};
pub use engine::{ENGINE, plan, program};
pub use error::CamError;
pub use fixture_gen::{FixtureRequest, FixtureStyle, GeneratedFixture, generate_fixture};
pub use flat_pattern::{
    BendDirection, BendLine, BendSpec, BendsJson, FlatHole, FlatPattern, FlatPatternError,
    FlatWarning, SheetLeg, SheetMetalPart, bend_allowance_mm, bend_deduction_mm,
    outside_setback_mm, unfold_sheet_metal,
};
pub use id::PartId;
pub use nesting::{NestPart, NestPlan, PlacedBlank, SheetStock, nest_parts, verify_nest_plan};
pub use part::{
    Fixture, FixtureBlock, FixtureKind, Operation, OperationKind, Part, PartKind, Setup, Stock,
    Tool, ToolKind,
};
pub use shop::{ShopLimits, check_stock_against_shop};
pub use steps::{
    BottomForm, CamOp, CatalogueRef, CellTool, DepthRef, DrillCycle, Feature, Form, Hand, HoleForm,
    Lead, Placement, PlanFeature, PlanOp, Row, Sourced, StepKind, StepOp, StockEnvelope,
    StockState, SyncTap, TapCycle, TapMethod, Target, ThreadInput, ToolpathError, Workingstep,
    plan_feature, resolve_feature,
};
pub use tables::{Access, CellMatch, SourceRef, Table, TableError, TableRow, Tables};
pub use toolpath::{Arc, Move, MoveKind, Toolpath, ToolpathStats, Turn};
pub use verify::{PocketCheck, verify, verify_all, verify_pocket};

#[cfg(test)]
#[path = "nesting_flat.test.rs"]
mod nesting_flat_tests;
