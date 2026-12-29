use crate::front::lint::rule::{LintReport, LintRuleId, RULE_COUNT, slot_get, slot_get_mut};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RatchetBudget {
    pub by_rule: [usize; RULE_COUNT],
    pub total_errors: usize,
    pub total_warnings: usize,
}

impl Default for RatchetBudget {
    fn default() -> Self {
        Self::zero()
    }
}

impl RatchetBudget {
    pub const fn zero() -> Self {
        Self {
            by_rule: [0; RULE_COUNT],
            total_errors: 0,
            total_warnings: 0,
        }
    }

    pub const fn from_report(report: &LintReport) -> Self {
        Self {
            by_rule: report.counts,
            total_errors: report.error_count,
            total_warnings: report.warning_count,
        }
    }

    pub const fn count_of(&self, rule: LintRuleId) -> usize {
        slot_get(&self.by_rule, rule)
    }

    pub fn with_rule_count(mut self, rule: LintRuleId, count: usize) -> Self {
        *slot_get_mut(&mut self.by_rule, rule) = count;
        self
    }

    pub const fn with_totals(mut self, total_errors: usize, total_warnings: usize) -> Self {
        self.total_errors = total_errors;
        self.total_warnings = total_warnings;
        self
    }

    pub const fn total(&self) -> usize {
        self.by_rule[0]
            .saturating_add(self.by_rule[1])
            .saturating_add(self.by_rule[2])
            .saturating_add(self.by_rule[3])
            .saturating_add(self.by_rule[4])
            .saturating_add(self.by_rule[5])
            .saturating_add(self.by_rule[6])
            .saturating_add(self.by_rule[7])
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuleDelta {
    pub rule: LintRuleId,
    pub baseline: usize,
    pub current: usize,
}

impl RuleDelta {
    pub fn delta(self) -> i64 {
        let cur = i64::try_from(self.current).unwrap_or(i64::MAX);
        let base = i64::try_from(self.baseline).unwrap_or(i64::MAX);
        cur.saturating_sub(base)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RatchetVerdict {
    Pass {
        improved: Vec<RuleDelta>,
        total_delta: i64,
    },
    Regressed {
        regressions: Vec<RuleDelta>,
        improved: Vec<RuleDelta>,
        error_delta: i64,
        warning_delta: i64,
        total_delta: i64,
    },
}

impl RatchetVerdict {
    pub const fn is_pass(&self) -> bool {
        matches!(self, Self::Pass { .. })
    }

    pub fn regressions(&self) -> &[RuleDelta] {
        match self {
            Self::Pass { .. } => &[],
            Self::Regressed { regressions, .. } => regressions.as_slice(),
        }
    }

    pub fn improved(&self) -> &[RuleDelta] {
        match self {
            Self::Pass { improved, .. } | Self::Regressed { improved, .. } => improved.as_slice(),
        }
    }
}

fn signed_delta(baseline: usize, current: usize) -> i64 {
    let cur = i64::try_from(current).unwrap_or(i64::MAX);
    let base = i64::try_from(baseline).unwrap_or(i64::MAX);
    cur.saturating_sub(base)
}

pub fn compare_ratchet(baseline: &RatchetBudget, current: &RatchetBudget) -> RatchetVerdict {
    let mut regressions = Vec::new();
    let mut improved = Vec::new();
    let mut base_total: usize = 0;
    let mut cur_total: usize = 0;

    for rule in LintRuleId::ALL {
        let base_count = baseline.count_of(rule);
        let cur_count = current.count_of(rule);
        base_total = base_total.saturating_add(base_count);
        cur_total = cur_total.saturating_add(cur_count);
        if cur_count > base_count {
            regressions.push(RuleDelta {
                rule,
                baseline: base_count,
                current: cur_count,
            });
        } else if cur_count < base_count {
            improved.push(RuleDelta {
                rule,
                baseline: base_count,
                current: cur_count,
            });
        }
    }

    let error_delta = signed_delta(baseline.total_errors, current.total_errors);
    let warning_delta = signed_delta(baseline.total_warnings, current.total_warnings);
    let total_delta = signed_delta(base_total, cur_total);

    if regressions.is_empty() && error_delta <= 0 && warning_delta <= 0 {
        RatchetVerdict::Pass {
            improved,
            total_delta,
        }
    } else {
        RatchetVerdict::Regressed {
            regressions,
            improved,
            error_delta,
            warning_delta,
            total_delta,
        }
    }
}
