use crate::toolpath::Toolpath;

use crate::cnc::error::CncError;

use super::{Dialect, Settings, post_program};

const DIALECT: Dialect = Dialect {
    title: "ARC FANUC POST",
    program_number: 2002,
    numbered: true,
    work_offset: Some(54),
    trim_zeros: true,
    decimals: 4,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FanucPost {
    pub spindle_rpm: Option<u32>,
    pub feed: Option<f64>,
    pub plunge_feed: Option<f64>,
}

impl FanucPost {
    fn settings(self) -> Settings {
        Settings {
            spindle_rpm: self.spindle_rpm,
            feed: self.feed,
            plunge_feed: self.plunge_feed,
        }
    }
}

pub fn post_fanuc(toolpath: &Toolpath, post: &FanucPost) -> Result<String, CncError> {
    post_program(toolpath, &post.settings(), &DIALECT)
}
