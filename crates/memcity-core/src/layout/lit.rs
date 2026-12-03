//! Lit_Fraction (fraction of lit windows) by role and entropy.
use crate::FunctionRole;

/// Fixed lit fraction of ruins (Req 11.2: at most 0.10).
pub const RUIN_LIT_FRACTION: f64 = 0.05;
/// Lit fraction of `sign` buildings (strings glow steadily; not specified by the requirements).
pub const SIGN_LIT_FRACTION: f64 = 0.6;

/// entry/export/function: `clamp(0.15 + (entropy / 8.0) * 0.80, 0.15, 0.95)`; ruin: `RUIN_LIT_FRACTION`.
/// Plain IEEE arithmetic only, so the result is identical on every platform.
pub fn lit_fraction(role: FunctionRole, entropy: f64) -> f64 {
    let entropy = if entropy.is_finite() { entropy } else { 0.0 };
    match role {
        FunctionRole::Ruin => RUIN_LIT_FRACTION,
        _ => (0.15 + (entropy / 8.0) * 0.80).clamp(0.15, 0.95),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn examples() {
        assert_eq!(lit_fraction(FunctionRole::Function, 0.0), 0.15);
        assert_eq!(lit_fraction(FunctionRole::Function, 8.0), 0.95);
        assert_eq!(lit_fraction(FunctionRole::Function, 4.0), 0.15 + 0.5 * 0.80);
        assert!(lit_fraction(FunctionRole::Ruin, 8.0) <= 0.10);
    }
}
