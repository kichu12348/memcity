mod common;

use common::*;
use memcity_server::disasm::{disassemble_bytes, disassemble_function, DISASM_CAP};
use std::path::Path;

fn no_lookup(_: u64) -> Option<String> {
    None
}

#[test]
fn invalid_bytes_become_bad_and_decoding_resumes_at_the_next_byte() {
    // 0x06 (push es) is invalid in 64-bit mode.
    let r = disassemble_bytes(0x4000, 3, &[0x06, 0x90, 0xc3], &no_lookup);
    let texts: Vec<_> = r.instructions.iter().map(|i| i.text.as_str()).collect();
    assert_eq!(texts, ["(bad)", "nop", "ret"]);
    assert_eq!(r.instructions[0].bytes, "06");
    assert_eq!(r.instructions[0].addr, 0x4000);
    assert_eq!(r.instructions[1].addr, 0x4001);
    assert_eq!(r.instructions[1].bytes, "90");
    assert_eq!(r.instructions[2].addr, 0x4002);
    assert!(!r.truncated);
    assert_eq!(r.decoded_bytes, 3);
}

#[test]
fn a_cut_off_instruction_is_emitted_as_bad_bytes() {
    // `e8` needs four more bytes; only two are present.
    let r = disassemble_bytes(0x10, 3, &[0xe8, 0x01, 0x02], &no_lookup);
    assert_eq!(r.instructions[0].text, "(bad)");
    assert_eq!(r.instructions[0].bytes, "e8");
    assert_eq!(r.instructions[1].addr, 0x11, "decoding resumes at the next byte");
}

#[test]
fn instruction_bytes_are_lowercase_hex_without_spaces() {
    let r = disassemble_bytes(0x1000, 4, &[0x48, 0x83, 0xec, 0x28], &no_lookup);
    assert_eq!(r.instructions.len(), 1);
    assert_eq!(r.instructions[0].bytes, "4883ec28");
    let t = &r.instructions[0].text;
    assert!(t.starts_with("sub rsp"), "{t}");
    assert!(t.contains("0x28"), "{t}");
    assert_eq!(t, &t.to_lowercase());
}

#[test]
fn direct_calls_are_collected_distinct_sorted_and_flagged() {
    let (file, _t1) = synthetic_binary();
    let code = &file[0x200..0x200 + 0x18];
    let lookup = |a: u64| (a == F1).then(|| "helper".to_string());
    let r = disassemble_bytes(F0, 0x18, code, &lookup);
    assert_eq!(r.instructions.len(), 6);
    let calls: Vec<_> = r.call_targets.iter().map(|t| (t.addr, t.is_known_function, t.name.clone())).collect();
    assert_eq!(
        calls,
        vec![(F1, true, Some("helper".to_string())), (UNKNOWN_CALL_TARGET, false, None)]
    );
    // Absolute addresses in the formatted call text.
    assert!(r.instructions[1].text.contains("0x1020"), "{}", r.instructions[1].text);
}

#[test]
fn indirect_and_jump_instructions_are_not_call_targets() {
    // jmp +0 (eb 00), call rax (ff d0), jmp rel32 (e9 00 00 00 00), ret
    let code = [0xeb, 0x00, 0xff, 0xd0, 0xe9, 0, 0, 0, 0, 0xc3];
    let r = disassemble_bytes(0x1000, code.len() as u64, &code, &no_lookup);
    assert!(r.call_targets.is_empty(), "{:?}", r.call_targets);
}

#[test]
fn addresses_are_function_address_plus_offset() {
    let r = disassemble_bytes(0xdead_0000, 3, &[0x90, 0x90, 0xc3], &no_lookup);
    let addrs: Vec<_> = r.instructions.iter().map(|i| i.addr).collect();
    assert_eq!(addrs, [0xdead_0000, 0xdead_0001, 0xdead_0002]);
}

#[test]
fn json_shape_matches_the_contract() {
    let r = disassemble_bytes(0x1000, 0x18, &synthetic_binary().0[0x200..0x218], &|a| {
        (a == F1).then(|| "helper".into())
    });
    let v = serde_json::to_value(&r).unwrap();
    assert_eq!(v["addr"], "0x1000");
    assert_eq!(v["size"], "0x18");
    assert_eq!(v["truncated"], false);
    assert_eq!(v["decodedBytes"], 24);
    assert_eq!(v["instructions"][0]["addr"], "0x1000");
    assert_eq!(v["callTargets"][0]["addr"], "0x1020");
    assert_eq!(v["callTargets"][0]["isKnownFunction"], true);
    assert_eq!(v["callTargets"][0]["name"], "helper");
    assert_eq!(v["callTargets"][1]["isKnownFunction"], false);
    assert!(v["callTargets"][1]["name"].is_null());
}

#[test]
fn the_cap_truncates_large_functions() {
    let big = vec![0x90u8; 70_000];
    let r = disassemble_bytes(0x1000, 70_000, &big, &no_lookup);
    assert!(r.truncated);
    assert_eq!(r.decoded_bytes, DISASM_CAP);
    assert_eq!(r.instructions.len(), DISASM_CAP as usize);
    let exact = disassemble_bytes(0x1000, DISASM_CAP, &big[..DISASM_CAP as usize], &no_lookup);
    assert!(!exact.truncated);
    let over = disassemble_bytes(0x1000, DISASM_CAP + 1, &big[..DISASM_CAP as usize], &no_lookup);
    assert!(over.truncated);
}

#[test]
fn disassemble_function_reads_only_the_function_range_from_disk() {
    let dir = tempfile::tempdir().unwrap();
    let (path, t1) = write_synthetic(dir.path());
    let f0 = &t1.functions[t1.function_index_by_addr(F0).unwrap()];
    let r = disassemble_function(&path, &t1, f0).unwrap();
    assert_eq!(r.instructions.len(), 6);
    assert_eq!(r.decoded_bytes, 0x18);
    let helper = r.call_targets.iter().find(|t| t.addr == F1).unwrap();
    assert!(helper.is_known_function);
    assert_eq!(helper.name.as_deref(), Some("helper"));

    // A file that only contains the function's bytes at the right offset is enough.
    let sparse = dir.path().join("sparse.bin");
    let mut bytes = vec![0xffu8; 0x200];
    bytes.extend_from_slice(&std::fs::read(&path).unwrap()[0x200..0x218]);
    std::fs::write(&sparse, bytes).unwrap();
    let again = disassemble_function(&sparse, &t1, f0).unwrap();
    assert_eq!(again.instructions, r.instructions);
}

#[test]
fn zero_file_backed_bytes_is_no_bytes_error() {
    let dir = tempfile::tempdir().unwrap();
    let (path, t1) = write_synthetic(dir.path());
    let f = &t1.functions[t1.function_index_by_addr(F3_NO_BYTES).unwrap()];
    let err = disassemble_function(&path, &t1, f).unwrap_err();
    assert_eq!(err.status.as_u16(), 422);
    assert_eq!(err.code, "no_bytes");
}

#[test]
fn a_missing_input_file_is_an_internal_error_not_a_panic() {
    let (_, t1) = synthetic_binary();
    let f = &t1.functions[0];
    let err = disassemble_function(Path::new("definitely/not/here.bin"), &t1, f).unwrap_err();
    assert_eq!(err.status.as_u16(), 500);
}

