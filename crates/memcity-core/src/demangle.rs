//! Demangling: Rust (legacy and v0, hash stripped) first, then Itanium C++, else the raw name.

/// Demangle `raw`. The result is never empty when `raw` is non-empty; it equals `raw`
/// whenever demangling does not succeed.
pub fn demangle(raw: &str) -> String {
    if raw.is_empty() {
        return String::new();
    }
    // `{:#}` omits the trailing `::h<16 hex>` hash of legacy Rust symbols.
    if let Ok(d) = rustc_demangle::try_demangle(raw) {
        let s = format!("{d:#}");
        if !s.is_empty() {
            return s;
        }
    }
    // Only `_Z...` names are Itanium symbols; without this gate cpp_demangle would turn a plain
    // identifier such as `a` or `i` into a builtin type name ("signed char", "int").
    if raw.starts_with("_Z") || raw.starts_with("__Z") {
        if let Ok(sym) = cpp_demangle::Symbol::new(raw) {
            if let Ok(s) = sym.demangle() {
                if !s.is_empty() {
                    return s;
                }
            }
        }
    }
    raw.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rust_legacy_strips_hash() {
        assert_eq!(demangle("_ZN4core3fmt5write17h0123456789abcdefE"), "core::fmt::write");
    }

    #[test]
    fn itanium() {
        assert_eq!(demangle("_ZN3foo3barEi"), "foo::bar(int)");
    }

    #[test]
    fn single_letter_names_are_not_types() {
        for n in ["a", "i", "v", "c"] {
            assert_eq!(demangle(n), n);
        }
    }

    #[test]
    fn plain_falls_back() {
        assert_eq!(demangle("main"), "main");
        assert_eq!(demangle("sub_401000"), "sub_401000");
    }
}
