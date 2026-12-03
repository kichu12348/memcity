//! Tier 2: on-demand x86-64 disassembly of one function (Req 14).
use crate::error::ApiError;
use iced_x86::{Decoder, DecoderOptions, FlowControl, Formatter, IntelFormatter, OpKind};
use memcity_core::hexaddr;
use memcity_core::{FunctionRecord, Tier1Data};
use serde::Serialize;
use std::collections::BTreeSet;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// Maximum number of function bytes decoded (Disasm_Cap).
pub const DISASM_CAP: u64 = 65_536;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Instruction {
    #[serde(with = "hexaddr")]
    pub addr: u64,
    /// Lowercase hex, no spaces.
    pub bytes: String,
    /// Intel syntax, or `(bad)` for an undecodable byte.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CallTarget {
    #[serde(with = "hexaddr")]
    pub addr: u64,
    pub is_known_function: bool,
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DisasmResult {
    #[serde(with = "hexaddr")]
    pub addr: u64,
    /// The function's full size, not the number of bytes decoded.
    #[serde(with = "hexaddr")]
    pub size: u64,
    /// True exactly when `size > DISASM_CAP`.
    pub truncated: bool,
    /// Number of bytes actually decoded (`<= DISASM_CAP`).
    pub decoded_bytes: u64,
    pub instructions: Vec<Instruction>,
    pub call_targets: Vec<CallTarget>,
}

/// Decodes `bytes` (the function's file-backed bytes) as 64-bit x86.
///
/// At most `DISASM_CAP` bytes of `bytes` are decoded. `size` is the function's full size and
/// drives `truncated`. `lookup` maps a call target to a known function's name.
pub fn disassemble_bytes(
    addr: u64,
    size: u64,
    bytes: &[u8],
    lookup: &dyn Fn(u64) -> Option<String>,
) -> DisasmResult {
    let capped_len = bytes.len().min(DISASM_CAP as usize);
    let code = &bytes[..capped_len];

    let mut decoder = Decoder::with_ip(64, code, addr, DecoderOptions::NONE);
    let mut formatter = IntelFormatter::new();
    {
        let opts = formatter.options_mut();
        opts.set_hex_prefix("0x");
        opts.set_hex_suffix("");
        opts.set_uppercase_hex(false);
        opts.set_branch_leading_zeros(false);
    }

    let mut instructions = Vec::new();
    let mut targets: BTreeSet<u64> = BTreeSet::new();
    let mut insn = iced_x86::Instruction::default();
    let mut text = String::new();

    while decoder.can_decode() {
        let start = decoder.position();
        decoder.decode_out(&mut insn);
        let insn_addr = addr.wrapping_add(start as u64);
        if insn.is_invalid() {
            // Emit the single offending byte and resume at the next byte.
            let next = start + 1;
            // `set_position` only fails past the end, which cannot happen here (`start < len`).
            if decoder.set_position(next).is_ok() {
                decoder.set_ip(addr.wrapping_add(next as u64));
            }
            instructions.push(Instruction {
                addr: insn_addr,
                bytes: hex_lower(&code[start..next]),
                text: "(bad)".to_string(),
            });
            continue;
        }
        let end = (start + insn.len()).min(code.len());
        if insn.flow_control() == FlowControl::Call
            && matches!(
                insn.op0_kind(),
                OpKind::NearBranch16 | OpKind::NearBranch32 | OpKind::NearBranch64
            )
        {
            targets.insert(insn.near_branch_target());
        }
        text.clear();
        formatter.format(&insn, &mut text);
        instructions.push(Instruction {
            addr: insn_addr,
            bytes: hex_lower(&code[start..end]),
            text: text.clone(),
        });
    }

    let call_targets = targets
        .into_iter()
        .map(|t| {
            let name = lookup(t);
            CallTarget { addr: t, is_known_function: name.is_some(), name }
        })
        .collect();

    DisasmResult {
        addr,
        size,
        truncated: size > DISASM_CAP,
        decoded_bytes: capped_len as u64,
        instructions,
        call_targets,
    }
}

fn hex_lower(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(DIGITS[(b >> 4) as usize] as char);
        s.push(DIGITS[(b & 0xf) as usize] as char);
    }
    s
}

/// Reads only the function's file-backed bytes (at most `DISASM_CAP`) from `path`.
/// `Ok(None)` means the function has zero file-backed bytes.
pub fn read_function_bytes(
    path: &Path,
    tier1: &Tier1Data,
    func: &FunctionRecord,
) -> Result<Option<Vec<u8>>, ApiError> {
    let Some((offset, len)) = tier1.function_file_range(func) else {
        return Ok(None);
    };
    let want = len.min(DISASM_CAP);
    let io_err = |e: std::io::Error| {
        ApiError::internal(format!("cannot read input binary {}: {e}", path.display()))
    };
    let mut file = std::fs::File::open(path).map_err(io_err)?;
    file.seek(SeekFrom::Start(offset)).map_err(io_err)?;
    let mut buf = Vec::with_capacity(want as usize);
    file.take(want).read_to_end(&mut buf).map_err(io_err)?;
    if buf.is_empty() {
        return Ok(None);
    }
    Ok(Some(buf))
}

/// Tier 2 end to end: read the function's bytes from disk and decode them.
pub fn disassemble_function(
    path: &Path,
    tier1: &Tier1Data,
    func: &FunctionRecord,
) -> Result<DisasmResult, ApiError> {
    let Some(bytes) = read_function_bytes(path, tier1, func)? else {
        return Err(ApiError::no_bytes(format!(
            "function {} has no bytes on disk",
            hexaddr::to_hex(func.addr)
        )));
    };
    let lookup = |target: u64| {
        tier1
            .function_index_by_addr(target)
            .and_then(|i| tier1.functions.get(i))
            .map(|f| f.demangled_name.clone())
    };
    Ok(disassemble_bytes(func.addr, func.size, &bytes, &lookup))
}


