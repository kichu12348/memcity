# Implementation Plan: memcity

## Overview

The plan follows the six delivery phases from Requirement 24.1. Each phase ends with a checkpoint where the repository builds and `cargo test` passes, and from phase 3 onward `bun run build` also passes. Backend code is Rust (Cargo workspace with `memcity-core`, `memcity-server`, `memcity-fixtures`). Frontend code is TypeScript + Vite + three.js, managed only with Bun (`bun install`, `bun run dev`, `bun run build`, `bunx`, `bun test`). Never use Node, npm, or yarn.

No task generates, modifies, or overwrites any file under `assets/`. The existing `.glb`, `.blend`, `.png`, `.py`, and `manifest.json` files are read-only inputs.

Property-based tests use `proptest`, run at least 100 cases, and are tagged `Feature: memcity, Property N: <text>`. Each property test lives in its own file under `crates/<crate>/tests/` so parallel tasks never edit the same file.

## Tasks

### Phase 1: Cargo workspace, Parser, fixtures, Kiro artifacts

- [x] 1. Set up the workspace and Kiro repo artifacts
  - [x] 1.1 Create the Cargo workspace and crate skeletons
    - Root `Cargo.toml` workspace with members `crates/memcity-core`, `crates/memcity-server`, `crates/memcity-fixtures`; stable Rust only, no crates that need a C compiler (use rustls-based TLS later)
    - `crates/memcity-core/src/lib.rs` declaring modules `model`, `hexaddr`, `entropy`, `demangle`, `strings`, `parser`, `manifest`, `layout`, each with an empty stub file (`parser/mod.rs` and `layout/mod.rs` as directories)
    - Add core dependencies: `goblin`, `rustc-demangle`, `cpp_demangle`, `serde`, `serde_json`; dev-dependency `proptest`
    - `crates/memcity-fixtures/src/main.rs` declaring modules `pe` and `elf` with empty stub files
    - `crates/memcity-server` as an empty lib + bin placeholder (`src/lib.rs`, `src/main.rs`) that compiles
    - `.gitignore` for `target/`, `frontend/node_modules/`, `frontend/dist/`; never ignore or touch `assets/`
    - _Requirements: 2.5, 2.6, 24.1_
  - [x] 1.2 Write `.kiro/steering/product.md`, `.kiro/steering/tech.md`, and `.kiro/steering/structure.md`
    - product.md: purpose, Tier 1/2/3 lazy model, scope and non-goals
    - tech.md: Rust crates (goblin, iced-x86, axum, rust-embed, reqwest+rustls), Bun-only frontend tooling rule, test commands
    - structure.md: workspace layout from the design
    - _Requirements: 23.2_
  - [x] 1.3 Write `.kiro/steering/assets.md`
    - Read `assets/buildings/manifest.json` and `assets/props/manifest.json` (read-only) and document both schemas: file names, roles, bbox/footprint dimensions, `nativeHeight`, `sizeRangeBytes`, `stackStep`
    - Document the `body` and `windows` material contract and the rule that props are selected by `name`
    - State that files under `assets/` are never generated or modified
    - _Requirements: 23.2, 23.3, 2.6_
  - [x] 1.4 Create the `.kiro/hooks/` rule that runs `cargo test` when any `*.rs` file changes
    - _Requirements: 23.4_

- [x] 2. Implement core models and pure helpers in `memcity-core`
  - [x] 2.1 Implement Tier 1 data models and the address serde helper
    - `model.rs`: `Tier1Data`, `Section`, `SectionType`, `SectionFlags`, `FunctionRecord`, `FunctionRole`, `DiscoverySource`, `StringRecord` with camelCase serde and lowercase enum names
    - `hexaddr.rs`: serialize/deserialize `u64` addresses as lowercase `0x`-prefixed hex; use it for every address field
    - _Requirements: 3.1, 5.4, 13.3_
  - [x]* 2.2 Write property test for address serialization round-trip
    - **Property 17: Address serialization round-trip**
    - **Validates: Requirements 13.3**
  - [x] 2.3 Implement Shannon entropy in `entropy.rs`
    - Bits per byte, rounded to 3 decimal places; empty input returns exactly 0.0
    - _Requirements: 3.10, 3.11_
  - [x]* 2.4 Write property test for entropy bounds and rounding
    - **Property 4: Entropy bounds and rounding**
    - **Validates: Requirements 3.10, 3.11**
  - [x] 2.5 Implement demangling in `demangle.rs`
    - Try rustc-demangle (legacy and v0) and strip the trailing hash; else cpp_demangle for Itanium names; else return the raw name
    - _Requirements: 5.1, 5.2, 5.3_
  - [x]* 2.6 Write property test for demangling fallback
    - **Property 6: Demangling always yields a non-empty name and falls back to raw**
    - **Validates: Requirements 5.1, 5.2, 5.3**
  - [x] 2.7 Implement rodata string extraction in `strings.rs`
    - Runs of >= 4 bytes in 0x20â€“0x7E, truncate to 256 chars with `truncated` flag, emit at most 5000 in ascending address order, return the total found
    - _Requirements: 6.1, 6.2, 6.3, 6.4_
  - [x]* 2.8 Write property test for the string extraction contract
    - **Property 7: Extracted strings satisfy the extraction contract**
    - **Validates: Requirements 6.1, 6.2, 6.3**

- [x] 3. Implement the Parser
  - [x] 3.1 Implement format detection and section parsing in `parser/mod.rs`
    - Detect PE32+ x86-64 or ELF64 x86-64 via goblin; return a typed error naming the detected format/architecture otherwise
    - Record name, vaddr, vsize, file offset, file size, Section_Type, and flags for each Section
    - Skip sections whose file range lies outside the file and increment `warnings`
    - Declare submodules `discovery`, `pe`, `elf` with empty stub files
    - _Requirements: 1.10, 3.1, 7.2_
  - [x] 3.2 Implement the format-independent discovery pipeline in `parser/discovery.rs`
    - Input: candidate starts tagged with source, optional name, optional symbol size, optional exception-table range, export flag, entry flag
    - Deduplicate by address (name from highest-priority named source, Discovery_Source from highest-priority source), drop starts outside executable Sections, compute sizes (symbol size, else exception range, else distance to next start in the same Section), clamp to Section end, assign Fallback_Name `sub_<hex>`, assign roles with precedence entry > export > ruin > function, sort ascending
    - _Requirements: 3.3, 3.4, 3.5, 3.6, 3.7, 3.8, 3.9, 4.1, 4.2, 4.3, 4.4_
  - [x]* 3.3 Write property test for start-address deduplication
    - **Property 1: Start-address deduplication keeps highest-priority source**
    - **Validates: Requirements 3.4**
  - [x]* 3.4 Write property test for section size clamping
    - **Property 2: Function size never exceeds its section**
    - **Validates: Requirements 3.6**
  - [x]* 3.5 Write property test for role precedence
    - **Property 5: Role assignment is total with fixed precedence**
    - **Validates: Requirements 4.1, 4.2, 4.3, 4.4**
  - [x] 3.6 Implement PE candidate extraction in `parser/pe.rs`
    - COFF symbols (when present), `.pdata` runtime functions, export table, entry point
    - Skip malformed or out-of-bounds entries and increment `warnings`; work when there is no symbol table
    - _Requirements: 3.3, 3.12, 3.13, 7.2_
  - [x] 3.7 Implement ELF candidate extraction in `parser/elf.rs`
    - `.symtab`/`.dynsym` function symbols, `.eh_frame` FDE ranges, dynamic exports, entry point
    - Skip malformed or out-of-bounds entries and increment `warnings`; work when there is no symbol table
    - _Requirements: 3.3, 3.12, 3.13, 7.2_
  - [x] 3.8 Wire `parse(bytes) -> Result<Tier1Data, ParseError>` in `parser/mod.rs`
    - Combine sections, PE/ELF candidates, discovery, demangling, per-function entropy from file-backed bytes, and rodata string extraction; no disassembly anywhere in Tier 1
    - _Requirements: 3.2, 3.9, 3.10, 3.11, 5.4, 6.4_
  - [x]* 3.9 Write property test for function and string ordering
    - **Property 3: Function and string ordering**
    - **Validates: Requirements 3.9, 6.4**

- [x] 4. Implement the Fixture_Generator and parser fixture tests
  - [x] 4.1 Write the PE32+ x86-64 fixture builder in `crates/memcity-fixtures/src/pe.rs`
    - Byte-by-byte: headers, `.text`, `.rdata`, `.pdata`, export table, COFF symbol table
    - Include a named function, a Rust mangled name, an Itanium mangled name, a function present only in `.pdata`, an entry point, one direct `call` between two functions, >= 2 rodata strings of length >= 4, and >= 1 export
    - _Requirements: 22.1, 22.2, 22.3_
  - [x] 4.2 Write the ELF64 x86-64 fixture builder in `crates/memcity-fixtures/src/elf.rs`
    - Byte-by-byte: ELF header, `.text`, `.rodata`, `.eh_frame`, `.symtab`, `.strtab`, `.shstrtab`
    - Include a named function, a Rust mangled name, an Itanium mangled name, a function present only in `.eh_frame`, an entry point, one direct `call`, and >= 2 rodata strings of length >= 4
    - _Requirements: 22.1, 22.2_
  - [x] 4.3 Wire `crates/memcity-fixtures/src/main.rs` and commit generated fixtures
    - Write `tests/fixtures/sample.exe` and `tests/fixtures/sample.elf` with no timestamps or randomness; run the generator and commit its output
    - _Requirements: 22.1, 22.4, 22.5_
  - [x] 4.4 Write parser fixture tests in `crates/memcity-core/tests/parser_fixtures.rs`
    - For each fixture assert Function_Record addresses, sizes, raw and demangled names, roles, Discovery_Sources, and String_Records
    - Assert unsupported input (for example a truncated header) returns the format error
    - _Requirements: 22.6, 1.10, 3.13_
  - [x]* 4.5 Write fixture determinism test in `crates/memcity-fixtures/tests/determinism.rs`
    - Generate twice into temp directories and compare bytes with each other and with the committed files
    - _Requirements: 22.4_

- [x] 5. Checkpoint: Phase 1 complete
  - Ensure all tests pass, ask the user if questions arise.

### Phase 2: Deterministic Layout_Engine

- [x] 6. Implement the Layout_Engine in `memcity-core`
  - [x] 6.1 Implement manifest bindings in `manifest.rs`
    - serde models for Building_Manifest (`stackStep`, `assets[]` with `id`, `role`, `file`, `bbox`, `nativeHeight`, `sizeRangeBytes`) and Props_Manifest (`props[]` with `name`, `file`, `role`, `nativeHeight`, `footprint`)
    - Unit test that deserializes the real `assets/*/manifest.json` files read-only via `include_str!`
    - _Requirements: 9.9, 12.1_
  - [x] 6.2 Implement layout types and quantization in `layout/mod.rs`
    - `Layout`, `District`, `Building`, `StackedBuilding`, `PropInstance`, `Rect`, `Vec3`; `quantize(f64) -> f64` to 0.001 m using integer millimeter arithmetic
    - Declare submodules `archetype`, `lit`, `stack`, `district`, `grid`, `props` with empty stub files
    - _Requirements: 8.7_
  - [x] 6.3 Implement archetype mapping in `layout/archetype.rs`
    - entry -> `landmark_clocktower`, export -> `gate`, ruin -> `ruin_small` below 1024 else `ruin_tall`, function below 262144 -> manifest Size_Bucket match, function >= 262144 -> stacked; bucket bounds read from the manifest (treat `mega_tower` upper bound `null` as Stack_Threshold)
    - _Requirements: 9.4, 9.5, 9.6, 9.7, 9.8, 9.9_
  - [x]* 6.4 Write property test for archetype mapping
    - **Property 12: Archetype mapping follows role and size bucket**
    - **Validates: Requirements 9.4, 9.5, 9.6, 9.7, 9.8**
  - [x] 6.5 Implement Lit_Fraction in `layout/lit.rs`
    - `clamp(0.15 + entropy/8*0.80, 0.15, 0.95)` for entry/export/function; fixed value <= 0.10 for ruin
    - _Requirements: 11.1, 11.2_
  - [x]* 6.6 Write property test for lit fraction bounds
    - **Property 15: Lit fraction bounds by role**
    - **Validates: Requirements 11.1, 11.2, 11.3**
  - [x] 6.7 Implement Stacked_Building computation in `layout/stack.rs`
    - `n_mid = base_n + floor(log2(size / 262144))` with `base_n` chosen from manifest heights so total height exceeds `mega_tower` nativeHeight; piece k at `k * stackStep`, y-scale 1.0, one shared Lit_Fraction
    - _Requirements: 10.1, 10.2, 10.3, 10.4, 10.5, 11.3_
  - [x]* 6.8 Write property test for stack piece offsets
    - **Property 13: Stack piece vertical offsets**
    - **Validates: Requirements 10.2**
  - [x]* 6.9 Write property test for stack height monotonicity and dominance
    - **Property 14: Stack height monotonicity and dominance**
    - **Validates: Requirements 10.1, 10.4, 10.5**
  - [x] 6.10 Implement District sizing and placement in `layout/district.rs`
    - One District per Section with >= 1 function or string; base side from `log2(section_byte_size)`, enlarged to fit all cells; ordered by ascending vaddr, fixed-width Avenues, no overlap; Section-name label; distinct tint per Section_Type; `special` flag for entry/export
    - _Requirements: 8.1, 8.2, 8.3, 8.4, 8.5, 8.6_
  - [x]* 6.11 Write property test for district non-overlap
    - **Property 8: Districts never overlap**
    - **Validates: Requirements 8.4**
  - [x] 6.12 Implement building and sign grid placement in `layout/grid.rs`
    - Row-major grid in ascending address order; cell sized to the largest footprint in the District; footprints inside the District and non-overlapping; y-scale 1.0 for non-stacked buildings; one `sign` per String_Record in ascending address order on its rodata District
    - _Requirements: 9.1, 9.2, 9.3, 9.10, 9.11_
  - [x]* 6.13 Write property test for building containment and non-overlap
    - **Property 11: Buildings lie inside their district and never overlap**
    - **Validates: Requirements 9.3**
  - [x] 6.14 Implement prop placement in `layout/props.rs`
    - Select props by `name`; streetlamps along every Avenue at fixed spacing; iron fences around Special_District perimeters spaced by fence footprint width; pumpkins around clocktowers and gates; dead trees in unused cells and margins; tombstone + wisp next to every ruin; wisp next to every building with Entropy >= 7.0
    - Reject any prop position whose footprint overlaps a building footprint; variation from a fixed-seed integer hash of layout content (no `HashMap` iteration, no OS RNG)
    - _Requirements: 12.1, 12.2, 12.3, 12.4, 12.5, 12.6, 12.7, 12.8, 12.9_
  - [x]* 6.15 Write property test for prop/building non-overlap
    - **Property 16: Props never overlap buildings**
    - **Validates: Requirements 12.8**
  - [x] 6.16 Wire `layout(t1, buildings_manifest, props_manifest) -> Layout` in `layout/mod.rs`
    - Compose districts, grid, stacks, lit fractions, and props; quantize every output coordinate and dimension; fixed iteration order throughout
    - _Requirements: 8.7, 8.8_
  - [x]* 6.17 Write property test for coordinate quantization
    - **Property 9: Coordinate quantization**
    - **Validates: Requirements 8.7**
  - [x]* 6.18 Write property test for layout determinism
    - **Property 10: Layout determinism**
    - **Validates: Requirements 8.8, 12.9**
  - [x] 6.19 Write layout unit tests in `crates/memcity-core/tests/layout_examples.rs`
    - Determinism on both fixtures, no District overlap, no building overlap, archetype mapping at every Size_Bucket boundary (63/64, 255/256, ... 262143/262144) and Ruin_Size_Threshold, stack offsets, Lit_Fraction examples
    - Synthetic 20,000-function Tier1Data lays out without panic
    - _Requirements: 22.7, 7.1_

- [x] 7. Checkpoint: Phase 2 complete
  - Ensure all tests pass, ask the user if questions arise.

### Phase 3: Server, rust-embed, and night-city rendering

- [x] 8. Implement the Server and CLI in `memcity-server`
  - [x] 8.1 Create the server skeleton: `lib.rs`, `error.rs`, `server.rs`
    - `lib.rs` declares modules `error`, `server`, `embed`, `city`, `config`, `addr`, `disasm`, `explain` (empty stubs for later ones)
    - `ErrorBody`/`ErrorDetail` with `IntoResponse`; `AppState` holding cached City_JSON bytes; axum router with `GET /api/city` returning the cached bytes, `/api/*` fallback 404 Error_Body, and a catch-panic layer returning 500 Error_Body
    - Add axum, tokio, tower-http dependencies
    - _Requirements: 7.3, 13.2, 13.4_
  - [x] 8.2 Implement embedded static serving in `embed.rs` and register it in `server.rs`
    - rust-embed structs for `frontend/dist`, `assets/buildings`, `assets/props`; serve `/`, `/assets/buildings/*`, `/assets/props/*` with correct content types (`model/gltf-binary` for `.glb`)
    - `build.rs` creates an empty `frontend/dist` only if it is missing so `cargo test` compiles before the frontend is built; never writes under `assets/`
    - _Requirements: 2.1, 2.2, 2.6_
  - [x] 8.3 Implement City_JSON construction in `city.rs`
    - Serialize sections, functions, strings, `stringsTotal`, `warnings`, layout, and `llmAvailable` once into a `Bytes` buffer; addresses via the hex helper
    - _Requirements: 13.1, 13.2, 13.3_
  - [x] 8.4 Implement the CLI in `main.rs` and the redacted key wrapper in `config.rs`
    - Exactly one path arg else usage `memcity <path-to-binary>` to stderr, exit 2; unreadable file -> error with path and OS reason, exit 1; unsupported format -> error naming it, exit 1
    - Parse, lay out, build City_JSON before binding; bind 127.0.0.1:7878, fall back to 127.0.0.1:0; print `http://127.0.0.1:<port>/`; open browser with the `open` crate, warn with URL on failure
    - `LlmKey` wrapper with redacted `Debug`/`Display`, read once from `LLM_API_KEY`
    - _Requirements: 1.1, 1.2, 1.3, 1.4, 1.5, 1.6, 1.7, 1.8, 1.9, 1.10, 15.10_
  - [x]* 8.5 Write server unit tests in `crates/memcity-server/tests/server_basics.rs`
    - CLI exit codes 2/1/1 via `assert_cmd`-style process spawning; unknown `/api/x` returns 404 Error_Body; a test-only panicking route returns 500 and the next request still succeeds; `LlmKey` Debug output contains no key text
    - _Requirements: 1.8, 1.9, 1.10, 7.3, 13.4, 15.10_

- [x] 9. Build the Bun/Vite/three.js frontend
  - [x] 9.1 Scaffold `frontend/` with Bun
    - `package.json` with scripts `dev` (`vite`) and `build` (`tsc --noEmit && vite build`), dependencies `three`, dev deps `vite`, `typescript`, `@types/three`; run `bun install` to produce and commit `bun.lock`
    - `vite.config.ts` proxying `/api` and `/assets` to `http://127.0.0.1:7878` for `bun run dev`; output to `frontend/dist`
    - No `package-lock.json`, `npm-shrinkwrap.json`, or `yarn.lock`
    - _Requirements: 2.3, 2.4_
  - [x] 9.2 Implement the API client and City_JSON types in `src/api.ts`
    - Typed `fetchCity()`; parse hex address strings; Error_Body type and helper to extract its message
    - _Requirements: 13.1, 13.3_
  - [x] 9.3 Implement the Asset_Loader in `src/assets/loader.ts` and the Error_Overlay in `src/ui/errorOverlay.ts`
    - Fetch both manifests, load every `.glb` with `GLTFLoader`, verify `body` and `windows` materials on building models, collect every failing path and missing material, then show the Error_Overlay listing them; never fall back to procedural geometry
    - _Requirements: 16.1, 16.2, 16.3, 16.4, 16.5_
  - [x]* 9.4 Write `bun test` unit tests for the material check and overlay content in `frontend/src/assets/loader.test.ts`
    - _Requirements: 16.2, 16.3, 16.4_
  - [x] 9.5 Implement the Window_Shader in `src/render/windowShader.ts`
    - `onBeforeCompile` patch for the `windows` material: lit when `vUv.x < instanceLitFraction`, warm-to-cool blend by `vUv.y`, slow UV-selected flicker, full-brightness pulse when `instanceSelected` is set, ruin mode mostly dark with irregular flicker; export a pure TS `isWindowLit(uvX, litFraction)` mirror for tests
    - _Requirements: 18.3, 18.4, 18.5, 18.6, 18.7_
  - [x] 9.6 Implement the scene and instanced rendering in `src/render/scene.ts` and `src/render/instancing.ts`
    - Midnight-navy background, `FogExp2`, one dim cool-blue directional light, ambient <= 0.15; `body` lit, `windows` and prop accents emissive
    - One `InstancedMesh` per primitive of each archetype and prop; `body` and `windows` share instance matrices and per-instance attributes `instanceLitFraction` and `instanceSelected`; stack pieces placed at their layout offsets; Y-up meters; frustum culling on; apply `windowShader` to every `windows` material
    - _Requirements: 16.5, 17.1, 17.2, 17.3, 17.4, 17.5, 18.1, 18.2_
  - [x]* 9.7 Write `bun test` unit tests for the lit threshold in `frontend/src/render/windowShader.test.ts`
    - _Requirements: 18.3_
  - [x] 9.8 Implement post-processing and the Quality_Setting in `src/render/quality.ts` and `src/ui/qualityToggle.ts`
    - High: `UnrealBloomPass` with luminance threshold limited to emissive elements, shadows on; Low: bloom on, shadows off; Off: both off; switch live without reload and persist in `localStorage`
    - _Requirements: 18.8, 18.9, 18.10, 18.11_
  - [x]* 9.9 Write `bun test` unit tests for Quality_Setting persistence and preset flags in `frontend/src/render/quality.test.ts`
    - _Requirements: 18.8, 18.9, 18.10, 18.11_
  - [x] 9.10 Wire `src/main.ts` and `index.html`
    - Fetch City_JSON, load assets, build the scene, add OrbitControls and a WASD fly mode, render loop with the quality pipeline and the quality toggle UI
    - _Requirements: 16.1, 17.3, 21.1_

- [x] 10. Checkpoint: Phase 3 complete
  - Ensure all tests pass (`cargo test`, `bun test`, and `bun run build` in `frontend/`), ask the user if questions arise.

### Phase 4: Tier 2 disassembly, cache, Side_Panel, Call_Roads

- [x] 11. Implement Tier 2 on the server
  - [x] 11.1 Implement `{addr}` parsing in `addr.rs`
    - Accept hex with optional `0x`/`0X` prefix, reject empty, non-hex, and overflow
    - _Requirements: 14.7_
  - [x]* 11.2 Write property test for address parsing validation
    - **Property 19: Address parsing validation**
    - **Validates: Requirements 14.7**
  - [x] 11.3 Implement the Disassembler in `disasm.rs`
    - Read only the function's file-backed byte range from the Input_Binary path; cap at 65536 bytes and set `truncated`; decode 64-bit with iced-x86 to address, hex bytes, Intel text; emit `(bad)` with its byte and resume at the next byte; collect distinct direct call targets flagged against known Function_Record starts with names
    - Add `iced-x86` dependency
    - _Requirements: 14.1, 14.2, 14.3, 14.4, 14.10_
  - [x]* 11.4 Write property test for the disassembly byte cap
    - **Property 18: Disassembly byte cap**
    - **Validates: Requirements 14.4**
  - [x]* 11.5 Write Disassembler unit tests in `crates/memcity-server/tests/disasm_examples.rs`
    - `(bad)` emission on invalid bytes; the fixture's direct call is reported as a known target with its name
    - _Requirements: 14.3, 14.10_
  - [x] 11.6 Add Disasm_Cache and the `GET /api/function/{addr}/disasm` route
    - Cache keyed by address in `AppState` (`RwLock<BTreeMap>` or similar); 400 bad addr, 404 unknown function, 422 zero file-backed bytes; cache hit returns without reading the file; register the route in `server.rs`
    - _Requirements: 14.5, 14.6, 14.7, 14.8, 14.9_
  - [x]* 11.7 Write route tests in `crates/memcity-server/tests/disasm_route.rs`
    - 400/404/422 responses with Error_Body; second request served from cache after the input file is deleted
    - _Requirements: 14.6, 14.7, 14.8, 14.9_

- [x] 12. Implement selection, Side_Panel, and Call_Roads in the frontend
  - [x] 12.1 Implement picking and selection in `src/render/picking.ts`
    - Raycast instanced meshes to a building index; set and clear the `instanceSelected` attribute; expose hover and click events
    - _Requirements: 19.2, 18.6_
  - [x] 12.2 Implement the Side_Panel in `src/ui/sidePanel.ts`
    - Dark panel with details, loading indicator while Tier 2 is pending, instruction list, clickable outgoing call entries, Error_Body message on failure, close button and Escape to deselect
    - _Requirements: 19.2, 19.3, 19.4, 19.7, 19.8, 19.9_
  - [x] 12.3 Implement Call_Roads in `src/render/callRoads.ts`
    - One glowing emissive arc from the selected building to each known call target building, excluding self; clear on deselect or new selection
    - _Requirements: 19.5, 19.6, 19.8_
  - [x] 12.4 Wire selection, Side_Panel, and Call_Roads into `src/main.ts`
    - Click selects, fetches disasm, opens the panel, draws roads; clicking a known call entry selects that building and moves the camera to it
    - _Requirements: 19.2, 19.4, 19.5, 19.6, 19.7, 19.8_

- [x] 13. Checkpoint: Phase 4 complete
  - Ensure all tests pass (`cargo test`, `bun test`, and `bun run build`), ask the user if questions arise.

### Phase 5: Tier 3 Explainer and offline mode

- [x] 14. Implement the Explainer
  - [x] 14.1 Extend `config.rs` with `LlmConfig`
    - Key (redacted wrapper), `LLM_BASE_URL` default `https://openrouter.ai/api/v1`, `LLM_MODEL` default `baidu/ernie-5.5-flash-preview:free`; `llm_available()` false when key unset or empty; no HTTP client is constructed while the key is unset
    - _Requirements: 15.6, 15.7, 15.10, 15.12_
  - [x] 14.2 Implement the Explainer client in `explain.rs`
    - Build the prompt with raw name, demangled name, address, size, Section name, role, first 2000 instructions, and known call-target names; one POST to `<base>/chat/completions` via reqwest with rustls and a 60 s timeout; map transport errors, timeouts, and non-2xx to an explain error; never include the key in errors or logs
    - _Requirements: 15.1, 15.2, 15.9, 15.10, 15.11_
  - [x]* 14.3 Write Explainer unit tests in `crates/memcity-server/tests/explain_client.rs`
    - Prompt contains all required fields and at most 2000 instructions; a local loopback mock endpoint returns success, non-2xx, and a delayed response to cover the error mapping (no external network)
    - _Requirements: 15.2, 15.9_
  - [x] 14.4 Add Explain_Cache and the `POST /api/function/{addr}/explain` route
    - 503 `llm_unavailable` when no key; reuse Disasm_Cache or run the Disassembler first; 200 with text and cache store on success; cache hit skips the LLM; 502 Error_Body on failure with cache unchanged; register in `server.rs`
    - _Requirements: 15.3, 15.4, 15.5, 15.8, 15.9_
  - [x]* 14.5 Write explain route tests in `crates/memcity-server/tests/explain_route.rs`
    - 503 without key; cache hit makes no second mock request; 502 leaves the cache empty; response bodies and logs contain no key text
    - _Requirements: 15.5, 15.8, 15.9, 15.10_
  - [x] 14.6 Implement the Explain button in `src/ui/explainButton.ts` and mount it from the Side_Panel
    - Disabled with "Set LLM_API_KEY to enable Explain" when `llmAvailable` is false; POST only on click; loading state with the button disabled; show text on success; show Error_Body message and re-enable on failure
    - _Requirements: 20.1, 20.2, 20.3, 20.4, 20.5, 20.6_
  - [x]* 14.7 Write `bun test` unit tests for Explain button states in `frontend/src/ui/explainButton.test.ts`
    - _Requirements: 20.1, 20.3, 20.5_

- [x] 15. Checkpoint: Phase 5 complete
  - Ensure all tests pass (`cargo test`, `bun test`, and `bun run build`), ask the user if questions arise.

### Phase 6: Search, Minimap, Tooltip, integration test, README

- [x] 16. Polish and integration
  - [x] 16.1 Implement the hover Tooltip in `src/ui/tooltip.ts`
    - Shows function name, address, size, and Section name
    - _Requirements: 19.1_
  - [x] 16.2 Implement the Search_Box in `src/ui/search.ts`
    - Pure `searchFunctions(query, functions)` returning up to 20 case-insensitive matches on raw name, demangled name, or hex address; result list UI; choosing a result or Enter emits a select event
    - _Requirements: 21.2, 21.3_
  - [x]* 16.3 Write `bun test` unit tests for search matching in `frontend/src/ui/search.test.ts`
    - _Requirements: 21.2_
  - [x] 16.4 Implement the Minimap in `src/ui/minimap.ts`
    - 2D canvas with District rectangles, labels, and the camera marker; click maps to city X/Z and emits a move event
    - _Requirements: 21.4, 21.5_
  - [x] 16.5 Wire Tooltip, Search_Box, and Minimap into `src/main.ts`
    - Search selection moves the camera and selects the building; minimap click moves the camera; WASD ignored while the Search_Box has focus
    - _Requirements: 19.1, 21.3, 21.5, 21.6_
  - [x] 16.6 Write the API integration test in `crates/memcity-server/tests/api_integration.rs`
    - Start the Server on a fixture on an ephemeral loopback port; verify `GET /api/city` shape and hex addresses, and `GET /api/function/{addr}/disasm` for a known fixture function
    - _Requirements: 22.8, 22.9, 13.1, 14.2_
  - [x]* 16.7 Write a large-input test in `crates/memcity-server/tests/large_city.rs`
    - Synthetic Tier1Data with 20,000 functions builds City_JSON and `GET /api/city` returns 200 without panic
    - _Requirements: 7.1_
  - [x] 16.8 Write `README.md`
    - Installation with Rust and Bun, usage, architecture diagram, Tier 1/2/3 lazy evaluation, `LLM_API_KEY`/`LLM_BASE_URL`/`LLM_MODEL`, frontend commands (`bun install`, `bun run dev`, `bun run build`), and a note that the 3D assets were produced with a Blender/Codex workflow
    - _Requirements: 23.1_

- [x] 17. Final checkpoint: Phase 6 complete
  - Ensure all tests pass (`cargo test`, `bun test`, and `bun run build`), ask the user if questions arise.

## Notes

- Tasks marked with `*` are optional and can be skipped for a faster MVP. Required tests (4.4, 6.19, 16.6) stay mandatory because Requirements 22.6â€“22.8 call for them.
- Each task references requirement clauses for traceability; each property test references its design property number.
- Checkpoints close each delivery phase so work can stop after any phase with a working demo (Requirement 24.2).
- Nothing under `assets/` is generated, modified, or overwritten by any task.
- All frontend commands use Bun only.

## Task Dependency Graph

```json
{
  "waves": [
    { "id": 0, "tasks": ["1.1", "1.2", "1.3", "1.4"] },
    { "id": 1, "tasks": ["2.1", "2.3", "2.5", "2.7"] },
    { "id": 2, "tasks": ["2.2", "2.4", "2.6", "2.8", "3.1"] },
    { "id": 3, "tasks": ["3.2", "3.6", "3.7", "4.1", "4.2"] },
    { "id": 4, "tasks": ["3.3", "3.4", "3.5", "3.8", "4.3"] },
    { "id": 5, "tasks": ["3.9", "4.4", "4.5"] },
    { "id": 6, "tasks": ["5"] },
    { "id": 7, "tasks": ["6.1", "6.2"] },
    { "id": 8, "tasks": ["6.3", "6.5", "6.7", "6.10"] },
    { "id": 9, "tasks": ["6.4", "6.6", "6.8", "6.9", "6.11", "6.12"] },
    { "id": 10, "tasks": ["6.13", "6.14"] },
    { "id": 11, "tasks": ["6.15", "6.16"] },
    { "id": 12, "tasks": ["6.17", "6.18", "6.19"] },
    { "id": 13, "tasks": ["7"] },
    { "id": 14, "tasks": ["8.1", "9.1"] },
    { "id": 15, "tasks": ["8.2", "8.3", "9.2"] },
    { "id": 16, "tasks": ["8.4", "9.3", "9.5"] },
    { "id": 17, "tasks": ["8.5", "9.4", "9.6", "9.7"] },
    { "id": 18, "tasks": ["9.8"] },
    { "id": 19, "tasks": ["9.9", "9.10"] },
    { "id": 20, "tasks": ["10"] },
    { "id": 21, "tasks": ["11.1", "11.3", "12.1", "12.3"] },
    { "id": 22, "tasks": ["11.2", "11.4", "11.5", "11.6", "12.2"] },
    { "id": 23, "tasks": ["11.7", "12.4"] },
    { "id": 24, "tasks": ["13"] },
    { "id": 25, "tasks": ["14.1", "14.6"] },
    { "id": 26, "tasks": ["14.2", "14.7"] },
    { "id": 27, "tasks": ["14.3", "14.4"] },
    { "id": 28, "tasks": ["14.5"] },
    { "id": 29, "tasks": ["15"] },
    { "id": 30, "tasks": ["16.1", "16.2", "16.4", "16.6", "16.7", "16.8"] },
    { "id": 31, "tasks": ["16.3", "16.5"] },
    { "id": 32, "tasks": ["17"] }
  ]
}
```
