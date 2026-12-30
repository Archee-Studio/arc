use crate::cam::error::CamError;
use crate::cam::turn::tool::TurnTool;

const TABLE: &str = include_str!("../../../data/cutting.txt");

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metal {
    pub name: &'static str,
    pub kc11_n_mm2: f64,
    pub mc: f64,
    pub rough_m_min: f64,
    pub finish_m_min: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lathe {
    pub max_rpm: f64,
    pub power_kw: f64,
    pub efficiency: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cut {
    pub speed_m_min: f64,
    pub feed_mm: f64,
    pub depth_mm: f64,
    pub force_n: f64,
    pub power_kw: f64,
}

fn plain(text: &str) -> String {
    let kept = text.chars().filter(char::is_ascii_alphanumeric);
    kept.collect::<String>().to_ascii_lowercase()
}

fn middle(text: &str) -> Option<f64> {
    let (low, high) = text.split_once(' ')?;
    Some(f64::midpoint(low.parse().ok()?, high.parse().ok()?))
}

fn read(line: &'static str) -> Option<(&'static str, Metal)> {
    let mut cells = line.split('|');
    let keys = cells.next()?;
    let metal = Metal {
        name: cells.next()?,
        kc11_n_mm2: cells.next()?.parse().ok()?,
        mc: cells.next()?.parse().ok()?,
        rough_m_min: middle(cells.next()?)?,
        finish_m_min: middle(cells.next()?)?,
    };
    Some((keys, metal))
}

impl Metal {
    pub fn of(material: &str) -> Result<Self, CamError> {
        let asked = plain(material);
        let rows = TABLE.lines().filter(|line| !line.starts_with('#')).filter_map(read);
        let grade = |keys: &str| {
            keys.split(' ').any(|key| {
                asked.match_indices(key).any(|(at, _)| {
                    let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
                    let before = asked.get(..at).and_then(|text| text.chars().next_back());
                    let after = asked.get(at + key.len()..).and_then(|text| text.chars().next());
                    let inside = key.starts_with(|c: char| c.is_ascii_digit()) && digit(before);
                    !inside && !digit(after)
                })
            })
        };
        rows.into_iter()
            .find(|(keys, _)| grade(keys))
            .map(|(_, metal)| metal)
            .ok_or_else(|| CamError::NoCuttingData { material: material.to_owned() })
    }

    #[must_use]
    pub fn cut(&self, lathe: &Lathe, lead_deg: f64, speed: f64, feed: f64, depth: f64) -> Cut {
        let thick = feed * lead_deg.to_radians().sin();
        let force = self.kc11_n_mm2 * thick.powf(-self.mc) * depth * feed;
        Cut {
            speed_m_min: speed,
            feed_mm: feed,
            depth_mm: depth,
            force_n: force,
            power_kw: force * speed / 60_000.0 / lathe.efficiency,
        }
    }

    pub fn roughing(&self, lathe: &Lathe, tool: &TurnTool) -> Result<Cut, CamError> {
        let feed = tool.feed_mm.1.min(tool.nose_mm / 2.0);
        let full = self.cut(lathe, tool.lead_deg, self.rough_m_min, feed, tool.max_depth_mm);
        if !full.power_kw.is_finite() || full.power_kw <= 0.0 {
            return Err(CamError::InvalidCuttingParams {
                field: "lathe",
                reason: "power and efficiency must be finite and > 0",
            });
        }
        let share = (lathe.power_kw / full.power_kw).min(1.0);
        let depth = tool.max_depth_mm * share;
        if !depth.is_finite() || depth < tool.nose_mm / 2.0 {
            return Err(CamError::ExcessiveSpindlePower {
                required_kw: full.power_kw * tool.nose_mm / 2.0 / tool.max_depth_mm,
                limit_kw: lathe.power_kw,
            });
        }
        Ok(self.cut(lathe, tool.lead_deg, self.rough_m_min, feed, depth))
    }
}

#[must_use]
pub fn feed_mark_ra_um(feed_mm: f64, nose_mm: f64) -> f64 {
    feed_mm * feed_mm / (32.0 * nose_mm) * 1000.0
}

pub fn finishing_feed(tool: &TurnTool, ra_um: Option<f64>) -> Result<f64, CamError> {
    let (least, most) = tool.feed_mm;
    let most = most.min(tool.nose_mm / 2.0);
    let Some(ra) = ra_um else { return Ok(most) };
    let feed = (32.0 * tool.nose_mm * ra / 1000.0).sqrt().min(most);
    if !feed.is_finite() || feed < least {
        return Err(CamError::TooSmooth {
            ra_um: ra,
            best_um: feed_mark_ra_um(least, tool.nose_mm),
        });
    }
    Ok(feed)
}
