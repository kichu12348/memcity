// Feature: memcity, Property 18: Disassembly byte cap
//
// For any function byte length, the Disassembler decodes at most 65536 bytes and sets
// `truncated` to true exactly when the function size exceeds 65536 bytes.
use memcity_server::disasm::{disassemble_bytes, DISASM_CAP};
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    /// Function size in 0..=200_000 with a file-backed byte count that is at most the size.
    #[test]
    fn decodes_at_most_the_cap_and_truncated_iff_size_exceeds_it(
        size in 0u64..200_000,
        backed_permille in 0u64..=1000,
        fill in any::<u8>(),
    ) {
        // Feature: memcity, Property 18: Disassembly byte cap
        let backed = (size * backed_permille / 1000) as usize;
        let bytes = vec![fill; backed];
        let r = disassemble_bytes(0x1000, size, &bytes, &|_| None);

        prop_assert!(r.decoded_bytes <= DISASM_CAP);
        prop_assert_eq!(r.decoded_bytes, (backed as u64).min(DISASM_CAP));
        prop_assert_eq!(r.truncated, size > DISASM_CAP);

        // Decoded instructions cover exactly the decoded bytes, contiguously.
        let mut expected_addr = 0x1000u64;
        let mut covered = 0u64;
        for ins in &r.instructions {
            prop_assert_eq!(ins.addr, expected_addr);
            let len = (ins.bytes.len() / 2) as u64;
            prop_assert!(len >= 1);
            expected_addr += len;
            covered += len;
        }
        prop_assert_eq!(covered, r.decoded_bytes);
    }
}
