use super::Quantity;

impl Quantity {
    pub(crate) fn in_name(&self) -> String {
        let (number, unit) = self.shown();
        let short = match number.parse::<f64>() {
            Ok(value) if value.abs() >= 0.1 => format!("{value:.3}")
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_owned(),
            _ => number,
        };
        let mut text = short;
        for tail in [unit.as_str(), self.fit.as_deref().unwrap_or("")] {
            if !tail.is_empty() {
                text.push(' ');
                text.push_str(tail);
            }
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::Quantity;

    #[test]
    fn a_long_fraction_is_cut_to_the_micron_in_a_name() {
        let quantity = Quantity::length(1.437_944_3);
        assert_eq!(quantity.in_name(), "1.438 mm");
        assert_eq!(Quantity::length(6.3).in_name(), "6.3 mm");
        assert_eq!(Quantity::length(128.0).in_name(), "128 mm");
    }
}
