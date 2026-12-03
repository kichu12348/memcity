# Design Document

## Overview

memcity is a single Rust executable that turns a compiled x86-64 binary (PE32+ or ELF64) into a navigable 3D night city rendered in the browser. It parses the binary at startup (Tier 1, no disassembly), serves an embedded three.js frontend over a loopback-only axum server, disassembles a function only when the user clicks it (Tier 2, cached), and explains a function with an LLM only when the user clicks Explain (Tier 3, cached).

The project is a Cargo workspace plus a Bun-managed TypeScript/Vite/three.js frontend. The release binary embeds `frontend/dist`, `assets/buildings`, and `assets/props` with rust-embed so it runs with no external files. Existing `.glb`, `.blend`, `.png`, and `.py` files under `assets/` are read-only inputs: the build never generates or modifies them.

This design satisfies all 24 requirements. Code examples use Rust for the backend and TypeScript for the frontend, matching the chosen stack.

### Goals

- One command (`memcity <path-to-binary>`) to a browser city.
- Lazy three-tier evaluation so startup stays cheap even for 20,000 functions.
- Deterministic, platform-independent layout that is unit-testable without toolchains.
- Strict GLB-only rendering with obvious error reporting and no procedural fallbacks.
- LLM key safety: no outbound requests and no key exposure unless the user opts in.

### Non-Goals

- 32-bit, ARM, live process memory, debugging, or writing to binaries.
- Generating or editing any 3D asset.

## Architecture

### Workspace layout

```
memcity/
  Cargo.toml                  # workspace
  crates/
    memcity-core/             # Parser, Layout_Engine, models, entropy, demangle (no I/O to network)
    memcity-server/           # axum Server, rust-embed, Disassembler, Explainer; bin `memcity`
    memcity-fixtures/         # Fixture_Generator bin: writes tests/fixtures/*.{exe,elf}
  frontend/                   # Bun + Vite + three.js (package.json, bun.lock, src/)
  frontend/dist/              # build output, embedded in release
  assets/buildings/           # read-only .glb + manifest.json (embedded)
  assets/props/               # read-only .glb + manifest.json (embedded)
  tests/fixtures/             # committed generated PE/ELF fixtures
  .kiro/steering/             # product.md, tech.md, structure.md, assets.md
  .kiro/hooks/                # cargo-test-on-rs-change rule
  README.md
```

Rationale: `memcity-core` holds all deterministic, network-free logic so it can be property-tested in isolation; `memcity-server` owns all I/O (disk reads, HTTP, LLM). This split keeps the determinism and no-network guarantees (Req 8.8, 15.12) enforceable by crate boundaries.

### Component diagram

```
CLI args ─► Memcity_CLI (memcity-server bin)
                │ 1. parse Input_Binary  ──► memcity-core::Parser ──► Tier_1_Data
                │ 2. run Layout_Engine    ──► memcity-core::Layout_Engine ──► Layout
                │ 3. build City_JSON (cached once)
                │ 4. bind 127.0.0.1:7878 (or OS free port)
                │ 5. open browser
                ▼
        axum Router
          GET /                         ► embedded frontend (rust-embed)
          GET /assets/buildings/*       ► embedded .glb + manifest.json
          GET /assets/props/*           ► embedded .glb + manifest.json
          GET /api/city                 ► cached City_JSON bytes
          GET /api/function/{addr}/disasm ► Disassembler (+ Disasm_Cache)
          POST /api/function/{addr}/explain ► Explainer (+ Explain_Cache, Tier 2 dep)
                ▲
        Frontend (three.js): Asset_Loader ► Renderer (InstancedMesh + Window_Shader + bloom)
                              Side_Panel, Minimap, Search_Box, Tooltip, Call_Roads
```

### Three-tier lazy evaluation

- **Tier 1 (startup):** Parser reads headers, sections, symbols, exception tables, exports, entry point, and rodata strings using goblin. Produces Tier_1_Data without any disassembly (Req 3.2). Layout_Engine runs once; City_JSON is serialized once and cached for the process lifetime (Req 13.2).
- **Tier 2 (click a building):** `GET /api/function/{addr}/disasm` reads only that function's file-backed bytes from disk and decodes with iced-x86, capped at 65536 bytes (Req 14). Result cached by address in Disasm_Cache.
- **Tier 3 (click Explain):** `POST /api/function/{addr}/explain` sends disassembly + metadata to an OpenAI-compatible endpoint, only when `LLM_API_KEY` is set and only on user click (Req 15). Result cached by address in Explain_Cache.

### Request lifecycle and panic safety

All handlers run behind a `tower`/axum catch-panic layer so a panicking handler yields HTTP 500 with an Error_Body while the Server keeps serving (Req 7.3). `GET /api/city` returns the single cached byte buffer; it never recomputes.

## Components and Interfaces

### Memcity_CLI (memcity-server bin)

```rust
fn main() -> std::process::ExitCode {
    // 1. Require exactly one path arg, else usage to stderr, exit 2 (Req 1.8)
    // 2. Read file, else error naming path + OS reason to stderr, exit 1 (Req 1.9)
    // 3. Detect format: PE32+ x86-64 or ELF64 x86-64, else error + exit 1 (Req 1.10)
    // 4. Parse -> Tier_1_Data (Req 1.1), run Layout, build cached City_JSON
    // 5. Bind 127.0.0.1:7878; if in use, bind 127.0.0.1:0 (Req 1.4, 1.5, 2 loopback)
    // 6. Print http://127.0.0.1:<port>/ to stdout (Req 1.3)
    // 7. Request OS open browser; on failure print warning w/ URL and continue (Req 1.6, 1.7)
    // 8. Serve until terminated
}
```

Format detection reads the magic bytes and goblin's parsed object to confirm machine type `x86-64` and 64-bit class before parsing proceeds. Browser opening uses a cross-platform crate (e.g. `open`) so no platform-specific API calls are needed (Req 2.5). The `LLM_API_KEY` value is read from the environment once and stored in a wrapper type whose `Debug`/`Display` are redacted, so it never reaches logs, stdout/stderr, responses, or assets (Req 15.10).

### Parser (memcity-core)

```rust
pub struct Tier1Data {
    pub sections: Vec<Section>,
    pub functions: Vec<FunctionRecord>,   // sorted ascending by address (Req 3.9)
    pub strings: Vec<StringRecord>,       // sorted ascending by address (Req 6.4)
    pub strings_total: usize,             // total found, may exceed emitted (Req 6.3)
    pub warnings: u32,                    // malformed/out-of-bounds counter (Req 3.12, 7.2)
    pub entry_addr: Option<u64>,
}

pub struct Section {
    pub name: String, pub vaddr: u64, pub vsize: u64,
    pub file_offset: u64, pub file_size: u64,
    pub section_type: SectionType,       // Code | RoData | Data | Other
    pub flags: SectionFlags,             // read/write/exec
}

pub enum DiscoverySource { Symbol, ExceptionTable, Export, Entry }
pub enum FunctionRole { Entry, Export, Ruin, Function }

pub struct FunctionRecord {
    pub addr: u64, pub size: u64,
    pub raw_name: String, pub demangled_name: String,
    pub section_index: usize,
    pub role: FunctionRole,
    pub entropy: f64,                    // 0.0..=8.0, 3 decimals (Req 3.10, 3.11)
    pub source: DiscoverySource,
}

pub struct StringRecord { pub addr: u64, pub section_index: usize, pub text: String, pub truncated: bool }
```

Discovery pipeline (Req 3.3–3.8):
1. Collect candidate starts from symbol table, Exception_Table (.pdata runtime functions / .eh_frame FDEs), exports, and entry point, each tagged with source priority symbol > exception_table > export/entry.
2. Deduplicate by address, keeping the name from the highest-priority *named* source and the Discovery_Source of the highest-priority source (Req 3.4).
3. Drop any start outside every executable Section (Req 3.7).
4. Size = symbol size if non-zero, else Exception_Table range, else distance to next start in the same Section (Req 3.5); clamp so end <= Section end (Req 3.6).
5. Unnamed records get Fallback_Name `sub_<lowercase hex>` (Req 3.8).
6. Entropy from file-backed bytes, 3 decimals; empty bytes -> 0.0 (Req 3.10, 3.11).
7. Malformed or out-of-bounds entries are skipped and counted in `warnings` (Req 3.12, 7.2).

Roles are assigned by precedence entry > export > ruin > function (Req 4). Demangling: try rustc-demangle (legacy and v0) first and strip the trailing hash; else try cpp_demangle for Itanium names; else fall back to the raw name (Req 5). Both raw and demangled names are retained.

String extraction scans file-backed bytes of rodata sections for runs of >=4 printable ASCII bytes (0x20–0x7E), truncates each to 256 chars with a `truncated` flag, emits at most 5000 in ascending-address order, and reports the total found (Req 6).

### Layout_Engine (memcity-core)

```rust
pub struct Layout {
    pub districts: Vec<District>,
    pub buildings: Vec<Building>,        // includes sign buildings
    pub stacks: Vec<StackedBuilding>,
    pub props: Vec<PropInstance>,
}
pub struct District { pub section_index: usize, pub rect: Rect, pub label: String, pub tint: [f32;3], pub special: bool }
pub struct Building { pub func_index: Option<usize>, pub archetype: String, pub pos: Vec3, pub rot_y: f32, pub y_scale: f32, pub lit_fraction: f32 }
pub struct StackedBuilding { pub func_index: usize, pub base: Vec3, pub n_mid: u32, pub lit_fraction: f32 }
pub struct PropInstance { pub name: String, pub pos: Vec3, pub rot_y: f32 }

pub fn layout(t1: &Tier1Data, buildings_manifest: &BuildingManifest, props_manifest: &PropsManifest) -> Layout;
```

Deterministic rules:
- One District per Section with >=1 function or >=1 string (Req 8.1). Base side from `log2(section_byte_size)`, enlarged if it cannot hold all building+sign cells (Req 8.2).
- Districts ordered by ascending Section virtual address, separated by fixed-width Avenues, placed with no overlap (Req 8.3, 8.4). Each gets a Section-name label and a Section_Type tint (Req 8.5, 8.6).
- Buildings placed on a row-major grid in ascending function address order; cell sized to fit the archetype footprint; footprints stay inside the District and never overlap (Req 9.1–9.3).
- Archetype mapping (Req 9.4–9.8): entry -> `landmark_clocktower`; export -> `gate`; ruin < 1024 B -> `ruin_small`, else `ruin_tall`; function < Stack_Threshold -> the role=`function` archetype whose `sizeRangeBytes` bucket contains the size; function >= Stack_Threshold (262144) -> Stacked_Building. Bucket bounds, footprints, native heights, and `stackStep` are read from the Building_Manifest, not hard-coded (Req 9.9); only Stack_Threshold and Ruin_Size_Threshold are constants.
- Non-stacked buildings use y-scale 1.0 (height == nativeHeight) (Req 9.10).
- One `sign` per String_Record on its rodata District grid in ascending string address order (Req 9.11).
- Stacked building: one `tier_base`, N `tier_mid`, one `tier_roof`; piece k at `k * stackStep` on Y; every piece y-scale 1.0 (Req 10.1–10.3). N chosen so total height exceeds `mega_tower` nativeHeight (36.0) and is non-decreasing in size, increasing by >=1 per doubling above Stack_Threshold (Req 10.4, 10.5): `n_mid = base_n + floor(log2(size / Stack_Threshold))`.
- Lit_Fraction: entry/export/function -> `clamp(0.15 + (entropy/8.0)*0.80, 0.15, 0.95)`; ruin -> fixed value <= 0.10; all pieces of one stack share one value (Req 11).
- Every output coordinate and dimension is quantized to 0.001 m (Req 8.7), making serialized output byte-identical across platforms for the same inputs (Req 8.8). All arithmetic uses platform-independent operations and fixed iteration order; no hash-map iteration leaks into output ordering.

Prop placement (Req 12): props selected from Props_Manifest by `name`. `prop_streetlamp` along every Avenue at fixed spacing; `prop_iron_fence` along every Special_District perimeter spaced by its footprint width; `prop_pumpkin` around every `landmark_clocktower` and `gate`; `prop_dead_tree` in unused grid cells and margins; >=1 `prop_tombstone` and >=1 `prop_wisp` adjacent to every ruin; >=1 `prop_wisp` adjacent to every building with Entropy >= 7.0 (High_Entropy_Threshold). No prop footprint overlaps a building footprint (Req 12.8). Any rotation/offset variation derives from a fixed seed plus Layout content, preserving determinism (Req 12.9).

### Server (memcity-server)

axum router bound to 127.0.0.1 (Req 1.2). Routes as in the component diagram. City_JSON is serialized once at startup into a byte buffer and returned verbatim per request (Req 13.1, 13.2). All addresses serialize as lowercase `0x`-prefixed hex via a custom serde helper (Req 13.3). Unknown `/api/` routes return 404 with an Error_Body (Req 13.4). Embedded static assets are served from rust-embed with no disk access in release (Req 2.1, 2.2).

```rust
pub struct ErrorBody { pub error: ErrorDetail }
pub struct ErrorDetail { pub code: String, pub message: String }
```

### Disassembler (memcity-server, Tier 2)

```rust
pub struct DisasmResult {
    pub instructions: Vec<Instruction>,  // addr, bytes_hex, intel_text
    pub call_targets: Vec<CallTarget>,   // addr, is_known_function, name?
    pub truncated: bool,
}
```

`GET /api/function/{addr}/disasm`: validate `{addr}` as hex with optional `0x` (else 400, Req 14.7); require a known Function_Record start (else 404, Req 14.8); if zero file-backed bytes, 422 (Req 14.9). Read only that function's bytes from disk (Req 14.1), decode as 64-bit x86 with iced-x86 producing address/hex-bytes/Intel text (Req 14.2). Collect distinct direct call targets, flag those equal to a known Function_Record start and attach its name (Req 14.3). Cap decoding at 65536 bytes and set `truncated` when the function is larger (Req 14.4). Invalid instructions emit `(bad)` and decoding continues at the next byte (Req 14.10). Cache by address; cached results are returned without re-reading the file (Req 14.5, 14.6).

### Explainer (memcity-server, Tier 3)

`POST /api/function/{addr}/explain`: if `LLM_API_KEY` unset/empty -> 503 Error_Body code `llm_unavailable` (Req 15.8); while unset the process makes no outbound requests at all (Req 15.12). Otherwise obtain Tier 2 result (from Disasm_Cache or by running the Disassembler, Req 15.3) and send one chat completions request to `<LLM_BASE_URL>/chat/completions` with model `LLM_MODEL`, including raw name, demangled name, address, size, Section name, role, the disassembly (first 2000 instructions max), and known call-target names (Req 15.1, 15.2). Defaults: base URL `https://openrouter.ai/api/v1`, model `baidu/ernie-5.5-flash-preview:free` (Req 15.6, 15.7). On success -> 200 with text, cached (Req 15.4); cache hit returns without contacting the LLM (Req 15.5). On failure, 60 s timeout, or non-success status -> 502 Error_Body, cache unchanged (Req 15.9). reqwest uses rustls (no C toolchain, Req 2.5). The Explainer contacts the LLM only for explain requests (Req 15.11).

### Frontend (TypeScript + Vite + three.js, Bun)

Bun is the only package manager/runner: committed `bun.lock`, `package.json` scripts `dev`/`build`, invoked via `bun install`/`bun run`/`bunx`; no `package-lock.json`, `npm-shrinkwrap.json`, or `yarn.lock` (Req 2.3, 2.4).

- **Asset_Loader:** fetch both manifests and load every referenced `.glb` with `GLTFLoader`; verify each building model has materials named `body` and `windows` (Req 16.1, 16.2). Any fetch/parse failure or missing material shows the Error_Overlay listing exact failing paths / missing material names (Req 16.3, 16.4).
- **Renderer:** one `InstancedMesh` per primitive of each archetype and prop; the `body` and `windows` primitives of an archetype share instance matrices and per-instance attributes (`instanceLitFraction`, selection flag) (Req 17.1). Draw-call count is independent of building/prop count (Req 17.2). Transforms applied in glTF Y-up meters from Layout (Req 17.3). Frustum culling + exponential fog (Req 17.4). Only GLB geometry is drawn; no procedural box/mesh substitutes at any distance or scale (Req 16.5, 17.5).
- **Window_Shader:** `onBeforeCompile` on the `windows` material; a window is lit when `vUv.x < instanceLitFraction` (Req 18.3); lit color blends warm tungsten to cool by `vUv.y` (Req 18.4); slow time-based flicker on a UV-selected subset (Req 18.5); selected building pulses all windows to full brightness (Req 18.6); ruin archetypes stay mostly dark with irregular flicker (Req 18.7).
- **Night look:** midnight-navy background, exponential fog, one dim cool-blue directional light, ambient intensity <= 0.15 (Req 18.1); `body` lit by scene lights, `windows` and emissive prop accents rendered emissive (Req 18.2).
- **Quality_Setting:** High -> `UnrealBloomPass` with a luminance threshold limiting bloom to windows, lamps, wisps, selected building, and Call_Roads, plus shadows; Low -> bloom on, shadows off; Off -> both off (Req 18.8–18.10). Changing it applies without page reload and persists to local storage (Req 18.11).
- **Selection / Side_Panel / Call_Roads:** hover Tooltip with name/address/size/section (Req 19.1); click selects, requests Tier 2, opens Side_Panel with loading indicator (Req 19.2, 19.3); on response show instructions + clickable outgoing calls and draw one Call_Road to each known target excluding self (Req 19.4, 19.5); Call_Roads only for the current selection (Req 19.6); clicking a known call entry selects and moves camera (Req 19.7); closing or Escape deselects and removes roads (Req 19.8); Tier 2 failure shows the Error_Body message (Req 19.9).
- **Explain button:** disabled with "Set LLM_API_KEY to enable Explain" while `llmAvailable` is false (Req 20.1); click sends the explain POST (Req 20.2); pending shows loading and disables the button (Req 20.3); success shows text (Req 20.4); failure shows Error_Body message and re-enables (Req 20.5); requests sent only on button clicks (Req 20.6).
- **Navigation / Search / Minimap:** orbit camera + WASD fly mode (Req 21.1); Search_Box lists up to 20 matches on raw name, demangled name, or hex address, case-insensitive (Req 21.2); choosing a result or Enter moves camera and selects (Req 21.3); Minimap shows district rects, labels, and camera position (Req 21.4), and clicking moves the camera (Req 21.5); WASD ignored while the Search_Box has focus (Req 21.6).

### Fixture_Generator (memcity-fixtures)

A Rust bin that writes one minimal valid PE32+ x86-64 and one minimal valid ELF64 x86-64 file byte by byte into `tests/fixtures/`, with no C compiler or cross toolchain (Req 22.1). Each fixture includes a named function symbol, a Rust mangled name, an Itanium C++ mangled name, a function present only in the Exception_Table, an entry point, at least one direct call between two functions, and >=2 rodata strings of length >=4 (Req 22.2); the PE fixture includes at least one export (Req 22.3). Output is byte-identical across runs (Req 22.4). Both the generator source and generated files are committed (Req 22.5).

## Data Models

### City_JSON (GET /api/city)

```jsonc
{
  "sections": [ { "name": ".text", "vaddr": "0x1000", "vsize": "0x...", "fileOffset": "0x400",
                  "fileSize": "0x...", "sectionType": "code", "flags": {"r":true,"w":false,"x":true} } ],
  "functions": [ { "addr": "0x1400", "size": "0x120", "rawName": "_ZN3foo3barE",
                   "demangledName": "foo::bar", "sectionIndex": 0, "role": "function",
                   "entropy": 5.123, "source": "symbol" } ],
  "strings": [ { "addr": "0x3000", "sectionIndex": 1, "text": "hello", "truncated": false } ],
  "stringsTotal": 1234,
  "warnings": 2,
  "layout": { "districts": [...], "buildings": [...], "stacks": [...], "props": [...] },
  "llmAvailable": true
}
```

All address-valued fields serialize as lowercase `0x`-prefixed hex (Req 13.3).

### Manifest bindings

The Building_Manifest and Props_Manifest are deserialized with serde and consumed by the Layout_Engine. Size buckets come from `assets[].sizeRangeBytes` (role `function`), footprints from `bbox.width`/`bbox.depth`, heights from `nativeHeight`, and `stackStep` from the manifest root. Props are matched by `name`. No manifest value is hard-coded in the engine except Stack_Threshold (262144) and Ruin_Size_Threshold (1024).

## Error Handling

| Condition | Behavior | Requirement |
|---|---|---|
| No path arg | usage to stderr, exit 2 | 1.8 |
| Unreadable input | error w/ path + OS reason, exit 1 | 1.9 |
| Unsupported format/arch | error w/ detected format, exit 1 | 1.10 |
| Port 7878 busy | bind OS free port, print URL | 1.5 |
| Browser open fails | warning w/ URL, continue | 1.7 |
| Malformed symbol/export/table entry | skip, increment `warnings`, continue | 3.12 |
| Offset/table outside file bounds | skip item, record warning | 7.2 |
| Handler panic | HTTP 500 + Error_Body, keep serving | 7.3 |
| Unknown /api/ route | HTTP 404 + Error_Body | 13.4 |
| Bad addr syntax | HTTP 400 + Error_Body | 14.7 |
| Unknown function addr | HTTP 404 + Error_Body | 14.8 |
| Function with no bytes on disk | HTTP 422 + Error_Body | 14.9 |
| Invalid instruction | emit `(bad)`, continue decoding | 14.10 |
| LLM key unset/empty | HTTP 503 Error_Body `llm_unavailable` | 15.8 |
| LLM failure/timeout/non-2xx | HTTP 502 Error_Body, cache unchanged | 15.9 |
| Manifest/.glb load/material failure | Error_Overlay with exact paths/materials | 16.3, 16.4 |

Error_Body shape is uniform: `{"error": {"code": "...", "message": "..."}}`.

## Testing Strategy

Dual approach: property-based tests for universal invariants over generated input, example/integration/smoke tests for UI, wiring, and configuration. Property tests run >=100 iterations and each is tagged `Feature: memcity, Property N: <text>`. `cargo test` passes on Windows/Linux/macOS with no network (Req 22.9).

- **Parser tests (Req 22.6):** per fixture, verify expected Function_Record addresses, sizes, names, demangled names, roles, Discovery_Sources, and String_Records.
- **Layout tests (Req 22.7):** determinism, no district overlap, no building footprint overlap, archetype mapping at every Size_Bucket boundary, Stacked_Building vertical offsets, Lit_Fraction mapping.
- **API integration test (Req 22.8):** start the Server on a fixture, verify `GET /api/city` and `GET /api/function/{addr}/disasm`.
- **Property tests:** the correctness properties below (via proptest).
- **Frontend:** example/unit tests for Asset_Loader material checks, Error_Overlay, Window_Shader lit-threshold logic, and quality switching; these are not property tests (behavior is visual/config, per the prework).

## Correctness Properties

*A property is a characteristic or behavior that should hold true across all valid executions of a system-essentially, a formal statement about what the system should do. Properties serve as the bridge between human-readable specifications and machine-verifiable correctness guarantees.*

### Property 1: Start-address deduplication keeps highest-priority source

*For any* multiset of discovered starts (address, source, optional name), the Parser emits exactly one Function_Record per distinct address, whose name comes from the highest-priority named source and whose Discovery_Source is that of the highest-priority source.

**Validates: Requirements 3.4**

### Property 2: Function size never exceeds its section

*For any* Function_Record in a Section, `addr + size` is less than or equal to the Section end.

**Validates: Requirements 3.6**

### Property 3: Function and string ordering

*For any* Input_Binary, emitted Function_Records are sorted by ascending address and emitted String_Records are sorted by ascending address.

**Validates: Requirements 3.9, 6.4**

### Property 4: Entropy bounds and rounding

*For any* byte sequence, computed Entropy lies in the range 0.0 to 8.0 and equals its value rounded to 3 decimal places; for an empty byte sequence Entropy is exactly 0.0.

**Validates: Requirements 3.10, 3.11**

### Property 5: Role assignment is total with fixed precedence

*For any* Function_Record classification inputs (is-entry, is-export, has-name), exactly one Function_Role is assigned following precedence entry > export > ruin > function.

**Validates: Requirements 4.1, 4.2, 4.3, 4.4**

### Property 6: Demangling always yields a non-empty name and falls back to raw

*For any* raw name, the demangled name is non-empty, and whenever demangling does not succeed the demangled name equals the raw name.

**Validates: Requirements 5.1, 5.2, 5.3**

### Property 7: Extracted strings satisfy the extraction contract

*For any* rodata byte buffer, every emitted String_Record text is a run of at least 4 printable ASCII bytes with length at most 256 (and is flagged `truncated` exactly when the source run exceeded 256), at most 5000 records are emitted in ascending-address order, and the reported total is greater than or equal to the emitted count.

**Validates: Requirements 6.1, 6.2, 6.3**

### Property 8: Districts never overlap

*For any* set of Sections, no two District rectangles produced by the Layout_Engine overlap.

**Validates: Requirements 8.4**

### Property 9: Coordinate quantization

*For any* Layout, every output coordinate and dimension is an exact multiple of 0.001 meters.

**Validates: Requirements 8.7**

### Property 10: Layout determinism

*For any* Input_Binary bytes and pair of manifests, running the Layout_Engine twice produces byte-identical serialized Layout output.

**Validates: Requirements 8.8, 12.9**

### Property 11: Buildings lie inside their district and never overlap

*For any* District, every building footprint lies entirely within the District rectangle and no two building footprints in the Layout overlap.

**Validates: Requirements 9.3**

### Property 12: Archetype mapping follows role and size bucket

*For any* (Function_Role, size) pair, the assigned Archetype matches the role rules (entry -> `landmark_clocktower`, export -> `gate`, ruin -> `ruin_small` below 1024 bytes else `ruin_tall`) and, for role `function` below Stack_Threshold, the role=`function` Archetype whose manifest size bucket contains the size.

**Validates: Requirements 9.4, 9.5, 9.6, 9.7, 9.8**

### Property 13: Stack piece vertical offsets

*For any* Stacked_Building with N mid pieces, stack piece k (k = 0 base, 1..N mid, N+1 roof) is placed at exactly `k * Stack_Step` meters above ground.

**Validates: Requirements 10.2**

### Property 14: Stack height monotonicity and dominance

*For any* two function sizes at or above Stack_Threshold with `s2 >= s1`, the mid-piece count satisfies `N(s2) >= N(s1)` and increases by at least 1 for each doubling of size above Stack_Threshold, and every Stacked_Building's total height exceeds the `mega_tower` nativeHeight.

**Validates: Requirements 10.1, 10.4, 10.5**

### Property 15: Lit fraction bounds by role

*For any* Entropy in 0.0 to 8.0, a building with role entry/export/function has Lit_Fraction equal to `clamp(0.15 + (Entropy/8.0)*0.80, 0.15, 0.95)`, a building with role ruin has Lit_Fraction at most 0.10, and all pieces of one Stacked_Building share the same Lit_Fraction.

**Validates: Requirements 11.1, 11.2, 11.3**

### Property 16: Props never overlap buildings

*For any* Layout, no prop footprint overlaps any building footprint.

**Validates: Requirements 12.8**

### Property 17: Address serialization round-trip

*For any* address value, its City_JSON serialization matches lowercase `0x`-prefixed hexadecimal and parsing that string recovers the original address.

**Validates: Requirements 13.3**

### Property 18: Disassembly byte cap

*For any* function byte length, the Disassembler decodes at most 65536 bytes and sets `truncated` to true exactly when the function size exceeds 65536 bytes.

**Validates: Requirements 14.4**

### Property 19: Address parsing validation

*For any* input string, the `{addr}` parser accepts it exactly when it is a hexadecimal number with an optional `0x` prefix, and rejects it otherwise.

**Validates: Requirements 14.7**

## Delivery Phases

Work is ordered per Requirement 24.1 so the project builds and passes `cargo test` (and `bun run build` from phase 3 on) at each phase boundary (Req 24.2):

1. Cargo workspace and Parser with fixture tests (incl. Fixture_Generator).
2. Layout_Engine with determinism and geometry tests.
3. Server, rust-embed, and Frontend rendering with Window_Shader, bloom, and Quality_Setting.
4. Tier 2 disassembly, Disasm_Cache, Side_Panel, and Call_Roads.
5. Tier 3 Explainer with Explain_Cache and offline mode.
6. Search_Box, Minimap, Tooltip, API integration test, and README.

## Documentation and Kiro Artifacts

- README covering install with Rust and Bun, usage, an architecture diagram, the Tier 1/2/3 lazy-evaluation explanation, the LLM_Config environment variables, and a note that the 3D assets were produced with a Blender/Codex workflow (Req 23.1).
- `.kiro/steering/product.md`, `tech.md`, `structure.md`, and `assets.md` (Req 23.2); `assets.md` documents both manifest schemas, file names, roles, dimensions, `stackStep`, the `body`/`windows` material contract, and the props-selected-by-`name` rule (Req 23.3).
- `.kiro/hooks/` rule that runs `cargo test` when any `*.rs` file changes (Req 23.4).
