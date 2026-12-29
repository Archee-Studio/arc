use arc_kernel::mesh::{Broken, Skin, carved, skin_of};

use crate::error::MachineError;
use crate::gear::{Gear, gears};
use crate::motion::meshed;
use crate::roll::{apart, rolls};
use crate::Machine;

impl Machine {
    pub fn skins(&self) -> Result<Vec<(String, Skin)>, MachineError> {
        let mut gears = gears(&self.design, &self.bodies);
        meshed(&mut gears);
        let broken = |why: Broken| MachineError::Design(why.to_string());
        let mut out = Vec::new();
        for (index, body) in self.bodies.iter().enumerate() {
            if rolls(&self.design, body) {
                for one in apart(&self.design, body) {
                    let skin = skin_of(&one).map_err(broken)?;
                    out.push((one.path, skin));
                }
                continue;
            }
            let own = gears.iter().filter(|gear| gear.body == index);
            let gaps: Vec<Skin> = own.clone().map(Gear::gaps).collect();
            let skin = if gaps.is_empty() {
                skin_of(body)
            } else {
                let mut body = body.clone();
                for gear in own {
                    if let Some(leaf) = body.leaves.get_mut(gear.leaf)
                        && let Some(sunk) = gear.sunk(leaf)
                    {
                        *leaf = sunk;
                    }
                }
                carved(&body, &gaps)
            };
            out.push((body.path.clone(), skin.map_err(broken)?));
        }
        Ok(out)
    }
}
