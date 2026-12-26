use crate::toolpath::Toolpath;

use crate::cnc::error::CncError;

use super::{Dialect, Settings, post_program};

const DIALECT: Dialect = Dialect {
    title: "ARC ISO POST",
    program_number: 1001,
    numbered: false,
    work_offset: None,
    trim_zeros: true,
    decimals: 3,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IsoPost {
    pub spindle_rpm: Option<u32>,
    pub feed: Option<f64>,
    pub plunge_feed: Option<f64>,
}

impl IsoPost {
    fn settings(self) -> Settings {
        Settings {
            spindle_rpm: self.spindle_rpm,
            feed: self.feed,
            plunge_feed: self.plunge_feed,
        }
    }
}

pub fn post_iso(toolpath: &Toolpath, post: &IsoPost) -> Result<String, CncError> {
    post_program(toolpath, &post.settings(), &DIALECT)
}
