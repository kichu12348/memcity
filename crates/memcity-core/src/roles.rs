//! Final role assignment: which functions may be a landmark, a gate or a ruin.
//!
//! Discovery assigns a role per function from its own evidence (entry point, export table, symbol
//! name, size). That alone can flood a city: a stripped binary has no symbol names, and a DLL can
//! export thousands of functions. [`effective_roles`] applies the city-wide limits so regular
//! functions dominate the skyline:
//!
//! * `entry`: at most one (the binary's entry point). Any other entry role becomes `function`.
//! * `ruin`: at most [`MAX_RUIN_PERCENT`] percent of all functions. The smallest ruins are kept;
//!   the rest become `function`.
//! * `export`: at most `max(`[`MIN_EXPORT_GATES`]`, `[`EXPORT_PERCENT`]` percent)` gates. The largest
//!   exports are kept; the rest become `function`.
//!
//! The result is deterministic and idempotent: applying it to already-limited roles changes nothing.
use crate::{FunctionRecord, FunctionRole};

/// Ruins never exceed this share of all functions.
pub const MAX_RUIN_PERCENT: usize = 8;
/// Share of all functions that may be gates.
pub const EXPORT_PERCENT: usize = 12;
/// Gates allowed regardless of the share (so small binaries keep their exports).
pub const MIN_EXPORT_GATES: usize = 16;
/// An unnamed function this small (or smaller) is a dead stub.
pub const RUIN_STUB_MAX_BYTES: u64 = 16;

/// Role of every function after the city-wide limits, in `functions` order.
pub fn effective_roles(functions: &[FunctionRecord], entry_addr: Option<u64>) -> Vec<FunctionRole> {
    let n = functions.len();
    let mut roles: Vec<FunctionRole> = functions.iter().map(|f| f.role).collect();

    // Entry: exactly the entry point if flagged, else the lowest-address entry.
    let mut keep_entry: Option<usize> = None;
    for (i, f) in functions.iter().enumerate() {
        if f.role != FunctionRole::Entry {
            continue;
        }
        let better = match keep_entry {
            None => true,
            Some(k) => {
                let is_entry_addr = |idx: usize| Some(functions[idx].addr) == entry_addr;
                match (is_entry_addr(i), is_entry_addr(k)) {
                    (true, false) => true,
                    (false, true) => false,
                    _ => (f.addr, i) < (functions[k].addr, k),
                }
            }
        };
        if better {
            keep_entry = Some(i);
        }
    }
    for (i, r) in roles.iter_mut().enumerate() {
        if *r == FunctionRole::Entry && Some(i) != keep_entry {
            *r = FunctionRole::Function;
        }
    }

    // Ruins: keep the smallest `cap` (ties by address, then index).
    let ruin_cap = n * MAX_RUIN_PERCENT / 100;
    let mut ruins: Vec<usize> = (0..n).filter(|&i| roles[i] == FunctionRole::Ruin).collect();
    if ruins.len() > ruin_cap {
        ruins.sort_by_key(|&i| (functions[i].size, functions[i].addr, i));
        for &i in &ruins[ruin_cap..] {
            roles[i] = FunctionRole::Function;
        }
    }

    // Exports: keep the largest `cap` (ties by address, then index).
    let export_cap = MIN_EXPORT_GATES.max(n * EXPORT_PERCENT / 100);
    let mut exports: Vec<usize> = (0..n).filter(|&i| roles[i] == FunctionRole::Export).collect();
    if exports.len() > export_cap {
        exports.sort_by_key(|&i| (std::cmp::Reverse(functions[i].size), functions[i].addr, i));
        for &i in &exports[export_cap..] {
            roles[i] = FunctionRole::Function;
        }
    }
    roles
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DiscoverySource;

    fn rec(addr: u64, size: u64, role: FunctionRole) -> FunctionRecord {
        FunctionRecord {
            addr,
            size,
            raw_name: format!("f{addr}"),
            demangled_name: format!("f{addr}"),
            section_index: 0,
            role,
            entropy: 4.0,
            source: DiscoverySource::Symbol,
        }
    }

    #[test]
    fn caps_ruins_exports_and_entries() {
        let mut fs = Vec::new();
        for i in 0..200u64 {
            let role = match i {
                0..=2 => FunctionRole::Entry,
                3..=62 => FunctionRole::Ruin,
                63..=112 => FunctionRole::Export,
                _ => FunctionRole::Function,
            };
            fs.push(rec(0x1000 + i * 16, 8 + i, role));
        }
        let roles = effective_roles(&fs, Some(0x1000 + 16));
        let count = |r| roles.iter().filter(|&&x| x == r).count();
        assert_eq!(count(FunctionRole::Entry), 1);
        assert_eq!(roles[1], FunctionRole::Entry);
        assert_eq!(count(FunctionRole::Ruin), 16);
        assert_eq!(count(FunctionRole::Export), 24);
        // Smallest ruins survive; largest exports survive.
        assert_eq!(roles[3], FunctionRole::Ruin);
        assert_eq!(roles[62], FunctionRole::Function);
        assert_eq!(roles[112], FunctionRole::Export);
        assert_eq!(roles[63], FunctionRole::Function);
    }

    #[test]
    fn is_idempotent() {
        let fs: Vec<FunctionRecord> = (0..300u64)
            .map(|i| {
                let role = match i % 5 {
                    0 => FunctionRole::Ruin,
                    1 => FunctionRole::Export,
                    _ => FunctionRole::Function,
                };
                rec(0x1000 + i * 32, (i * 37) % 900 + 1, role)
            })
            .collect();
        let once = effective_roles(&fs, None);
        let again: Vec<FunctionRecord> =
            fs.iter().zip(&once).map(|(f, &r)| FunctionRecord { role: r, ..f.clone() }).collect();
        assert_eq!(effective_roles(&again, None), once);
    }

    #[test]
    fn tiny_binaries_have_no_ruins_but_keep_exports() {
        let fs = vec![
            rec(0x10, 4, FunctionRole::Ruin),
            rec(0x20, 40, FunctionRole::Export),
            rec(0x30, 40, FunctionRole::Function),
        ];
        let roles = effective_roles(&fs, None);
        assert_eq!(roles, vec![FunctionRole::Function, FunctionRole::Export, FunctionRole::Function]);
    }
}
