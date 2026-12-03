//! Tiny helpers: little-endian byte writer and hand-assembled x86-64 snippets.

/// Growable little-endian byte buffer.
#[derive(Debug, Default, Clone)]
pub struct W(pub Vec<u8>);

impl W {
    pub fn new() -> Self {
        W(Vec::new())
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn u8(&mut self, v: u8) -> &mut Self {
        self.0.push(v);
        self
    }
    pub fn u16(&mut self, v: u16) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn u32(&mut self, v: u32) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn i32(&mut self, v: i32) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn u64(&mut self, v: u64) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn bytes(&mut self, b: &[u8]) -> &mut Self {
        self.0.extend_from_slice(b);
        self
    }
    /// ASCII string followed by a NUL.
    pub fn cstr(&mut self, s: &str) -> &mut Self {
        self.0.extend_from_slice(s.as_bytes());
        self.0.push(0);
        self
    }
    /// 8-byte, NUL-padded name field.
    pub fn name8(&mut self, s: &str) -> &mut Self {
        let b = s.as_bytes();
        assert!(b.len() <= 8);
        self.0.extend_from_slice(b);
        self.0.resize(self.0.len() + (8 - b.len()), 0);
        self
    }
    /// Pad with `fill` up to absolute length `len`.
    pub fn pad_to(&mut self, len: usize, fill: u8) -> &mut Self {
        assert!(self.0.len() <= len, "buffer already longer than {len:#x}");
        self.0.resize(len, fill);
        self
    }
}

pub const INT3: u8 = 0xCC;

/// `call rel32` located at absolute address `at`, targeting `target`.
pub fn call(at: u64, target: u64) -> [u8; 5] {
    let rel = (target as i64).wrapping_sub(at as i64 + 5) as i32;
    let r = rel.to_le_bytes();
    [0xE8, r[0], r[1], r[2], r[3]]
}

/// `lea rcx, [rip + rel32]` located at absolute address `at`, targeting `target`.
pub fn lea_rcx_rip(at: u64, target: u64) -> [u8; 7] {
    let rel = (target as i64).wrapping_sub(at as i64 + 7) as i32;
    let r = rel.to_le_bytes();
    [0x48, 0x8D, 0x0D, r[0], r[1], r[2], r[3]]
}

/// Pad `body` with int3 up to `size` bytes.
pub fn padded(mut body: Vec<u8>, size: usize) -> Vec<u8> {
    assert!(body.len() <= size, "function body {} > {size}", body.len());
    body.resize(size, INT3);
    body
}

/// `main`-style function: prologue, `lea rcx,[string]`, a `call` per target, epilogue.
/// `at` is the function's absolute start address.
pub fn main_body(at: u64, string_addr: u64, call_targets: &[u64], size: usize) -> Vec<u8> {
    let mut v = vec![0x55, 0x48, 0x89, 0xE5, 0x48, 0x83, 0xEC, 0x20]; // push rbp; mov rbp,rsp; sub rsp,0x20
    v.extend_from_slice(&lea_rcx_rip(at + v.len() as u64, string_addr));
    for &t in call_targets {
        v.extend_from_slice(&call(at + v.len() as u64, t));
    }
    v.extend_from_slice(&[0x31, 0xC0, 0x48, 0x83, 0xC4, 0x20, 0x5D, 0xC3]); // xor eax,eax; add rsp,0x20; pop rbp; ret
    padded(v, size)
}

/// Windows-style entry stub: `sub rsp,0x28; call main; add rsp,0x28; ret`.
pub fn pe_entry_body(at: u64, main: u64, size: usize) -> Vec<u8> {
    let mut v = vec![0x48, 0x83, 0xEC, 0x28];
    v.extend_from_slice(&call(at + v.len() as u64, main));
    v.extend_from_slice(&[0x48, 0x83, 0xC4, 0x28, 0xC3]);
    padded(v, size)
}

/// Linux-style `_start`: `call main; mov edi,eax; mov eax,60; syscall`.
pub fn elf_start_body(at: u64, main: u64, size: usize) -> Vec<u8> {
    let mut v = Vec::new();
    v.extend_from_slice(&call(at, main));
    v.extend_from_slice(&[0x89, 0xC7, 0xB8, 0x3C, 0x00, 0x00, 0x00, 0x0F, 0x05]);
    padded(v, size)
}

/// `mov eax,1; ret`.
pub fn ret_one(size: usize) -> Vec<u8> {
    padded(vec![0xB8, 0x01, 0x00, 0x00, 0x00, 0xC3], size)
}

/// `lea eax,[rcx+1]; ret`.
pub fn lea_inc(size: usize) -> Vec<u8> {
    padded(vec![0x8D, 0x41, 0x01, 0xC3], size)
}

/// `mov eax,42; ret`.
pub fn ret_42(size: usize) -> Vec<u8> {
    padded(vec![0xB8, 0x2A, 0x00, 0x00, 0x00, 0xC3], size)
}

/// `xor eax,eax; ret`.
pub fn ret_zero(size: usize) -> Vec<u8> {
    padded(vec![0x31, 0xC0, 0xC3], size)
}

/// A large, high-entropy function: `push rbp; mov rbp,rsp; <fixed-seed xorshift bytes>; pop rbp; ret`.
/// Deterministic. `E8` (call) bytes are replaced by `90` so the body has no accidental direct calls.
pub fn noisy_body(size: usize) -> Vec<u8> {
    assert!(size > 8);
    let mut v = vec![0x55, 0x48, 0x89, 0xE5];
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    while v.len() < size - 2 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        let b = (x >> 24) as u8;
        v.push(if b == 0xE8 { 0x90 } else { b });
    }
    v.push(0x5D);
    v.push(0xC3);
    v
}
