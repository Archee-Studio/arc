use arc_kernel::units::{Dims, Quantity, parse_unit};

use crate::ecad::pcb::error::PcbError;

pub fn mm_quantity(mm: f64) -> Result<Quantity, PcbError> {
    let unit = parse_unit("mm")?;
    Ok(Quantity::from_unit(mm, &unit)?)
}

pub fn quantity_to_mm(qty: Quantity) -> Result<f64, PcbError> {
    let unit = parse_unit("mm")?;
    Ok(qty.in_unit(&unit)?)
}

pub fn um_quantity(um: f64) -> Result<Quantity, PcbError> {
    let unit = parse_unit("um")?;
    Ok(Quantity::from_unit(um, &unit)?)
}

pub fn amps_quantity(amps: f64) -> Result<Quantity, PcbError> {
    let unit = parse_unit("A")?;
    Ok(Quantity::from_unit(amps, &unit)?)
}

pub fn volts_quantity(volts: f64) -> Result<Quantity, PcbError> {
    let unit = parse_unit("V")?;
    Ok(Quantity::from_unit(volts, &unit)?)
}

pub fn temp_rise_quantity(delta_c: f64) -> Result<Quantity, PcbError> {
    let unit = parse_unit("dK")?;
    Ok(Quantity::from_unit(delta_c, &unit)?)
}

pub fn check_dims(qty: Quantity, expected: Dims) -> Result<Quantity, PcbError> {
    if qty.dims != expected {
        return Err(PcbError::InvalidGeometry {
            reason: format!("expected dimension {expected}, got {}", qty.dims),
        });
    }
    Ok(qty)
}
