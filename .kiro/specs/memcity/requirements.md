# Requirements Document

## Introduction

memcity is a local tool that turns a compiled x86-64 binary (PE or ELF) into a navigable 3D night city in the browser. Sections become districts, functions become lit buildings, outgoing calls of the selected function become glowing roads, and Halloween props accent streets and districts. An optional LLM explains a selected function on demand.

The tool ships as one Rust binary (`memcity <path-to-binary>`) that runs an axum server on 127.0.0.1, serves an embedded TypeScript/Vite/three.js frontend built with Bun, and embeds the existing 3D assets from `assets/buildings` and `assets/props`. Work is lazy: Tier 1 (startup) reads metadata only, Tier 2 (click) disassembles one function, Tier 3 (Explain click) calls the LLM.

Scope assumptions made for this spec:
- Supported inputs are PE32+ x86-64 and ELF64 x86-64. 32-bit, ARM, live process memory, debugging, and writing to binaries are out of scope.
- The building manifest declares `mega_tower` with an open upper bound (`sizeRangeBytes: [65536, null]`). This spec treats `mega_tower` as covering function sizes from 65536 bytes up to the Stack_Threshold (262144 bytes); larger functions become Stacked_Buildings.
- Existing `.glb`, `.blend`, `.png`, and `.py` files under `assets/` are inputs only and are never generated or modified.

## Glossary

- **Memcity_CLI**: The single Rust executable (`memcity.exe` on Windows, `memcity` elsewhere) that parses the input, starts the Server, and opens the browser.
- **Input_Binary**: The PE or ELF file whose path the user passes to the Memcity_CLI.
- **Parser**: The core Rust crate component that reads headers, sections, symbols, exception tables, exports, entry point, and strings of the Input_Binary using goblin, and produces Tier_1_Data.
- **Tier_1_Data**: The startup model of the Input_Binary: sections, Function_Records, and String_Records, produced without disassembly.
- **City_JSON**: The JSON document returned by `GET /api/city`, containing Tier_1_Data plus the Layout produced by the Layout_Engine.
- **Section**: A section of the Input_Binary as declared in its section headers.
- **Section_Type**: Classification of a Section as `code` (executable), `rodata` (read-only data, for example `.rodata` or `.rdata`), `data` (writable initialized data), or `other`.
- **Function_Record**: A discovered function with address, size, raw name, demangled name, Section, Function_Role, Entropy, and discovery source.
- **Discovery_Source**: The first source that produced a Function_Record start address, one of `symbol`, `exception_table`, `export`, `entry`.
- **Exception_Table**: The `.pdata` runtime function table in PE files or the `.eh_frame` FDE records in ELF files.
- **Fallback_Name**: The name `sub_<lowercase hex address>` assigned to a Function_Record that has no symbol or export name.
- **Ruin_Function**: A Function_Record with no symbol or export name, meaning it was discovered only through the Exception_Table or carries a Fallback_Name, and that is not the entry point.
- **Function_Role**: One of `entry`, `export`, `ruin`, `function`, assigned to each Function_Record.
- **String_Record**: A printable string extracted from a `rodata` Section, with address, Section, and text.
- **Entropy**: Shannon entropy of a byte sequence measured in bits per byte, in the range 0.0 to 8.0.
- **Lit_Fraction**: The fraction of a building's windows rendered lit, in the range 0.0 to 1.0.
- **Layout_Engine**: The Rust component that computes deterministic positions for Districts, buildings, signs, and props from Tier_1_Data and the two manifests.
- **Layout**: The output of the Layout_Engine: District rectangles, building placements, sign placements, and prop placements.
- **District**: The rectangular ground area on the X/Z plane assigned to one Section.
- **Avenue**: The open strip of ground between adjacent Districts.
- **Special_District**: A District that contains at least one building with Function_Role `entry` or `export`.
- **Building_Manifest**: The file `assets/buildings/manifest.json` (fields `units`, `bboxAxes`, `gltfUpAxis`, `stackStep`, `assets[]` with `id`, `role`, `file`, `bbox`, `nativeHeight`, `triangles`, `windows`, `bytes`, `modelSeed`, and `sizeRangeBytes` for role `function`).
- **Props_Manifest**: The file `assets/props/manifest.json` (fields `units`, `up`, `origin`, `props[]` with `name`, `file`, `role`, `nativeHeight`, `footprint`, `triangles`).
- **Archetype**: One building asset entry in the Building_Manifest, identified by its `id`.
- **Size_Bucket**: The `sizeRangeBytes` interval `[min, max)` of a role `function` Archetype: `shack` 0–64, `house` 64–256, `shop_row` 256–1024, `apartment_block` 1024–4096, `office_tower` 4096–16384, `skyscraper` 16384–65536, `mega_tower` 65536 to Stack_Threshold.
- **Stack_Threshold**: 262144 bytes; Function_Records with role `function` and size greater than or equal to this value become Stacked_Buildings.
- **Stack_Step**: The `stackStep` value of the Building_Manifest (2.0 meters).
- **Stacked_Building**: A building composed of one `tier_base`, N `tier_mid`, and one `tier_roof` piece placed at exact multiples of Stack_Step on the vertical axis.
- **Ruin_Size_Threshold**: 1024 bytes; Ruin_Functions smaller than this value use `ruin_small`, others use `ruin_tall`.
- **High_Entropy_Threshold**: 7.0 bits per byte.
- **Server**: The axum HTTP server inside the Memcity_CLI.
- **Disassembler**: The Tier 2 Rust component that reads one function's bytes from disk and decodes them with iced-x86.
- **Disasm_Cap**: 65536 bytes, the maximum number of function bytes the Disassembler decodes per request.
- **Disasm_Cache**: The in-memory map from function address to Tier 2 disassembly result.
- **Explainer**: The Tier 3 Rust component that sends disassembly and symbol metadata to an OpenAI-compatible chat completions endpoint.
- **Explain_Cache**: The in-memory map from function address to Tier 3 explanation text.
- **LLM_Config**: The values of environment variables `LLM_API_KEY`, `LLM_BASE_URL`, and `LLM_MODEL`.
- **Error_Body**: A JSON response body of the form `{"error": {"code": "<machine_code>", "message": "<human readable text>"}}`.
- **Frontend**: The TypeScript + Vite + three.js browser application served by the Server.
- **Asset_Loader**: The Frontend component that fetches both manifests and loads every referenced `.glb` with `GLTFLoader`.
- **Error_Overlay**: A full-screen Frontend message listing the exact path of each missing or broken asset file.
- **Renderer**: The Frontend component that draws the city using one `InstancedMesh` per Archetype primitive and per prop primitive.
- **Window_Shader**: The `onBeforeCompile` modification of the `windows` material that computes per-window lighting.
- **Call_Road**: A glowing line or arc drawn from the selected building to a building whose function is a direct call target of the selected function.
- **Quality_Setting**: The Frontend rendering preset, one of `High`, `Low`, `Off`.
- **Side_Panel**: The dark Frontend panel that shows details, disassembly, outgoing calls, and the Explain button for the selected building.
- **Minimap**: The interactive 2D overview map of the Layout in the Frontend.
- **Search_Box**: The Frontend text input that finds buildings by name or address.
- **Tooltip**: The Frontend hover label for a building.
- **Fixture_Generator**: The Rust program in the workspace that writes minimal valid PE and ELF x86-64 test binaries byte by byte to `tests/fixtures/`.
- **Kiro_Artifacts**: The files under `.kiro/steering/` and `.kiro/hooks/` created for this project.

## Requirements

### Requirement 1: Command-line entry and server startup

**User Story:** As a reverse engineer, I want to run `memcity <path-to-binary>` and get a browser tab with the city, so that I can start exploring with one command.

#### Acceptance Criteria

1. WHEN the Memcity_CLI is started with one path argument, THE Memcity_CLI SHALL parse the Input_Binary into Tier_1_Data before accepting HTTP requests.
2. THE Server SHALL bind exclusively to the IPv4 loopback address 127.0.0.1.
3. WHEN the Server starts listening, THE Memcity_CLI SHALL print the local URL in the form `http://127.0.0.1:<port>/` to standard output.
4. THE Server SHALL listen on port 7878 by default.
5. IF port 7878 is already in use, THEN THE Server SHALL bind to an operating-system-assigned free port on 127.0.0.1 and print that URL.
6. WHEN the URL has been printed, THE Memcity_CLI SHALL request the operating system to open the URL in the default browser.
7. IF opening the default browser fails, THEN THE Memcity_CLI SHALL print a warning containing the URL and continue serving.
8. IF the Memcity_CLI is started without a path argument, THEN THE Memcity_CLI SHALL print a usage message `memcity <path-to-binary>` to standard error and exit with code 2.
9. IF the Input_Binary cannot be read, THEN THE Memcity_CLI SHALL print an error naming the path and the operating-system reason to standard error and exit with code 1.
10. IF the Input_Binary is not a PE32+ x86-64 or ELF64 x86-64 file, THEN THE Memcity_CLI SHALL print an error naming the detected format or architecture to standard error and exit with code 1.

### Requirement 2: Single self-contained binary and build tooling

**User Story:** As a user, I want one executable that contains the frontend and 3D assets, so that I can run memcity without installing anything else.

#### Acceptance Criteria

1. THE Memcity_CLI SHALL embed the built Frontend from `frontend/dist` and all files under `assets/buildings` and `assets/props` using rust-embed.
2. WHILE running as a release build, THE Server SHALL serve the Frontend, both manifests, and every `.glb` file from embedded data without reading `frontend/dist` or `assets/` from disk.
3. THE Frontend project SHALL use Bun as its only package manager and script runner, with a committed `bun.lock` file and `package.json` scripts `dev` and `build` invoked through `bun install`, `bun run dev`, `bun run build`, and `bunx`.
4. THE Frontend project SHALL contain no `package-lock.json`, `npm-shrinkwrap.json`, or `yarn.lock` file.
5. THE Memcity_CLI source SHALL build with stable Rust on Windows, Linux, and macOS without C compiler dependencies or platform-specific API calls outside cross-platform crates.
6. THE build process SHALL leave every existing `.glb`, `.blend`, `.png`, and `.py` file under `assets/` byte-identical.

### Requirement 3: Tier 1 binary parsing

**User Story:** As a reverse engineer, I want sections, functions, and strings read at startup without disassembly, so that the city appears quickly even for large binaries.

#### Acceptance Criteria

1. WHEN the Parser processes the Input_Binary, THE Parser SHALL record for each Section its name, virtual address, virtual size, file offset, file size, Section_Type, and permission flags.
2. THE Parser SHALL produce Tier_1_Data without invoking the Disassembler.
3. THE Parser SHALL discover function start addresses from these sources in priority order: (1) the symbol table, (2) the Exception_Table, (3) exports and the entry point, (4) Fallback_Name assignment for unnamed starts.
4. WHEN two or more sources report the same start address, THE Parser SHALL emit one Function_Record for that address with the name from the highest-priority named source and the Discovery_Source of the highest-priority source.
5. THE Parser SHALL set each Function_Record size from the symbol size when non-zero, otherwise from the Exception_Table range, otherwise from the distance to the next function start address in the same Section.
6. THE Parser SHALL limit each Function_Record size so that the function ends at or before the end of its containing Section.
7. IF a discovered start address lies outside every executable Section, THEN THE Parser SHALL exclude that address from the Function_Records.
8. WHEN a Function_Record has no symbol or export name, THE Parser SHALL assign the Fallback_Name `sub_<lowercase hex address>`.
9. THE Parser SHALL emit Function_Records sorted by ascending address.
10. THE Parser SHALL compute the Entropy of each Function_Record from the function's file-backed bytes, rounded to 3 decimal places.
11. IF a Function_Record has zero file-backed bytes, THEN THE Parser SHALL set the Function_Record Entropy to 0.0.
12. IF a symbol, export, or Exception_Table entry is malformed, THEN THE Parser SHALL skip that entry, increment a warning counter included in Tier_1_Data, and continue parsing.
13. IF the Input_Binary has no symbol table, THEN THE Parser SHALL produce Function_Records from the remaining discovery sources.

### Requirement 4: Function roles

**User Story:** As a reverse engineer, I want entry points, exports, and unnamed functions to look different, so that I can spot them at a glance.

#### Acceptance Criteria

1. WHEN a Function_Record start address equals the entry point address, THE Parser SHALL assign Function_Role `entry`.
2. WHEN a Function_Record is not the entry point and its start address is an exported address, THE Parser SHALL assign Function_Role `export`.
3. WHEN a Function_Record is neither the entry point nor an export and has no symbol name, THE Parser SHALL assign Function_Role `ruin`.
4. WHEN a Function_Record matches none of the `entry`, `export`, or `ruin` conditions, THE Parser SHALL assign Function_Role `function`.

### Requirement 5: Name demangling

**User Story:** As a reverse engineer, I want readable Rust and C++ names, so that I can understand what each building is.

#### Acceptance Criteria

1. WHEN a Function_Record raw name is a valid Rust mangled name (legacy or v0), THE Parser SHALL set the demangled name to the rustc-demangle output without the trailing hash.
2. WHEN a Function_Record raw name is a valid Itanium C++ mangled name and not a valid Rust mangled name, THE Parser SHALL set the demangled name to the cpp_demangle output.
3. IF demangling a raw name fails, THEN THE Parser SHALL set the demangled name equal to the raw name.
4. THE Parser SHALL keep both the raw name and the demangled name in each Function_Record.

### Requirement 6: String extraction

**User Story:** As a reverse engineer, I want strings from read-only data shown as signs, so that I can see the text a binary carries.

#### Acceptance Criteria

1. THE Parser SHALL extract String_Records as runs of at least 4 consecutive printable ASCII bytes (0x20–0x7E) from file-backed bytes of Sections with Section_Type `rodata`.
2. THE Parser SHALL truncate each String_Record text to at most 256 characters and mark truncated String_Records with a `truncated` flag.
3. THE Parser SHALL include at most 5000 String_Records in Tier_1_Data, selected in ascending address order, and report the total number found.
4. THE Parser SHALL emit String_Records sorted by ascending address.

### Requirement 7: Large and malformed binaries

**User Story:** As a user analyzing large or stripped binaries, I want memcity to stay responsive and not crash, so that I can explore any supported file.

#### Acceptance Criteria

1. WHEN the Input_Binary contains 20,000 Function_Records, THE Memcity_CLI SHALL produce City_JSON and serve the Frontend without panicking.
2. IF the Parser encounters a section, table, or offset that points outside the Input_Binary file bounds, THEN THE Parser SHALL skip the affected item and record a warning in Tier_1_Data.
3. IF any request handler panics, THEN THE Server SHALL return HTTP status 500 with an Error_Body and continue serving other requests.

### Requirement 8: Deterministic district layout

**User Story:** As a reverse engineer, I want each section shown as a district with a stable position, so that the same binary always produces the same city.

#### Acceptance Criteria

1. THE Layout_Engine SHALL create one District per Section that contains at least one Function_Record or at least one String_Record.
2. THE Layout_Engine SHALL compute each District base side length from log2 of the Section byte size, and SHALL enlarge the District when the base size cannot contain all of the District's building and sign cells.
3. THE Layout_Engine SHALL order Districts by ascending Section virtual address and place them on the X/Z ground plane separated by Avenues of a fixed width.
4. THE Layout_Engine SHALL place Districts so that no two District rectangles overlap.
5. THE Layout_Engine SHALL attach to each District a label containing the Section name.
6. THE Layout_Engine SHALL assign each District a color tint determined by its Section_Type, with a distinct tint for each of `code`, `rodata`, `data`, and `other`.
7. THE Layout_Engine SHALL quantize every output coordinate and dimension to 0.001 meters.
8. WHEN the Layout_Engine processes the same Input_Binary bytes and the same manifests, THE Layout_Engine SHALL produce byte-identical serialized Layout output on Windows, Linux, and macOS.

### Requirement 9: Building placement and archetype mapping

**User Story:** As a reverse engineer, I want functions packed as buildings whose model reflects their role and size, so that big and special functions stand out.

#### Acceptance Criteria

1. THE Layout_Engine SHALL place the buildings of each District on a row-major grid in ascending function address order.
2. THE Layout_Engine SHALL size each grid cell so that the footprint (bbox width and depth from the Building_Manifest) of every building placed in that District fits inside its cell.
3. THE Layout_Engine SHALL place every building footprint entirely inside its District rectangle, with no two building footprints overlapping.
4. WHEN a Function_Record has Function_Role `entry`, THE Layout_Engine SHALL assign Archetype `landmark_clocktower`.
5. WHEN a Function_Record has Function_Role `export`, THE Layout_Engine SHALL assign Archetype `gate`.
6. WHEN a Function_Record has Function_Role `ruin` and size less than Ruin_Size_Threshold, THE Layout_Engine SHALL assign Archetype `ruin_small`.
7. WHEN a Function_Record has Function_Role `ruin` and size greater than or equal to Ruin_Size_Threshold, THE Layout_Engine SHALL assign Archetype `ruin_tall`.
8. WHEN a Function_Record has Function_Role `function` and size less than Stack_Threshold, THE Layout_Engine SHALL assign the role `function` Archetype whose Size_Bucket contains the function size.
9. THE Layout_Engine SHALL read Size_Bucket boundaries, footprints, native heights, and Stack_Step from the Building_Manifest rather than from hard-coded values, with the exception of Stack_Threshold and Ruin_Size_Threshold.
10. WHERE a building is not a Stacked_Building, THE Layout_Engine SHALL use a vertical scale of 1.0 so that the building height equals the Archetype nativeHeight.
11. THE Layout_Engine SHALL place one `sign` building per String_Record on the grid of the String_Record's `rodata` District in ascending string address order.

### Requirement 10: Stacked tall buildings

**User Story:** As a reverse engineer, I want very large functions to keep growing taller, so that the biggest functions dominate the skyline.

#### Acceptance Criteria

1. WHEN a Function_Record has Function_Role `function` and size greater than or equal to Stack_Threshold, THE Layout_Engine SHALL produce a Stacked_Building of one `tier_base`, N `tier_mid` pieces, and one `tier_roof`.
2. THE Layout_Engine SHALL place stack piece number k (k = 0 for `tier_base`, k = 1..N for `tier_mid`, k = N + 1 for `tier_roof`) at vertical offset k × Stack_Step meters above ground.
3. THE Layout_Engine SHALL use a vertical scale of 1.0 for every `tier_base`, `tier_mid`, and `tier_roof` piece.
4. THE Layout_Engine SHALL choose N so that the total Stacked_Building height exceeds the `mega_tower` nativeHeight.
5. THE Layout_Engine SHALL compute N as a non-decreasing function of function size that increases by at least 1 for each doubling of function size above Stack_Threshold.

### Requirement 11: Window lit fraction

**User Story:** As a reverse engineer, I want window lighting to reflect code entropy, so that packed or encrypted code glows differently.

#### Acceptance Criteria

1. WHEN a building has Function_Role `entry`, `export`, or `function`, THE Layout_Engine SHALL set Lit_Fraction to 0.15 + (Entropy / 8.0) × 0.80, clamped to the range 0.15 to 0.95.
2. WHEN a building has Function_Role `ruin`, THE Layout_Engine SHALL set Lit_Fraction to a value less than or equal to 0.10 regardless of Entropy.
3. THE Layout_Engine SHALL set the same Lit_Fraction for every piece of one Stacked_Building.

### Requirement 12: Prop placement

**User Story:** As a viewer, I want Halloween night-city props placed with meaning, so that the city looks atmospheric and highlights special code.

#### Acceptance Criteria

1. THE Layout_Engine SHALL select each prop from the Props_Manifest by its `name` field.
2. THE Layout_Engine SHALL place `prop_streetlamp` instances along every Avenue at a fixed spacing.
3. THE Layout_Engine SHALL place `prop_iron_fence` instances along the perimeter of every Special_District, spaced by the `prop_iron_fence` footprint width.
4. THE Layout_Engine SHALL place `prop_pumpkin` instances around every `landmark_clocktower` and every `gate` building.
5. THE Layout_Engine SHALL place `prop_dead_tree` instances in unused grid cells and District margins.
6. THE Layout_Engine SHALL place at least one `prop_tombstone` instance adjacent to every `ruin_small` and `ruin_tall` building.
7. THE Layout_Engine SHALL place at least one `prop_wisp` instance adjacent to every `ruin_small` and `ruin_tall` building and to every building whose Entropy is greater than or equal to High_Entropy_Threshold.
8. THE Layout_Engine SHALL place prop footprints so that no prop footprint overlaps a building footprint.
9. THE Layout_Engine SHALL derive any pseudo-random prop variation (rotation, offset) from a fixed seed and the Layout content, so that prop placement satisfies the determinism criterion of Requirement 8.

### Requirement 13: City API

**User Story:** As a frontend developer, I want a JSON endpoint for the whole city, so that the Frontend can render without computing layout itself.

#### Acceptance Criteria

1. WHEN the Server receives `GET /api/city`, THE Server SHALL return HTTP 200 with City_JSON containing Sections, Function_Records, String_Records, warnings, the Layout, and a boolean `llmAvailable`.
2. THE Server SHALL compute City_JSON once at startup and return the same bytes for every `GET /api/city` request during one process lifetime.
3. THE Server SHALL serialize every address in City_JSON and in all API responses as a lowercase hexadecimal string with a `0x` prefix.
4. IF a request targets an unknown `/api/` route, THEN THE Server SHALL return HTTP 404 with an Error_Body.

### Requirement 14: Tier 2 disassembly on demand

**User Story:** As a reverse engineer, I want the disassembly of a function only when I click it, so that startup stays cheap.

#### Acceptance Criteria

1. WHEN the Server receives `GET /api/function/{addr}/disasm` for the start address of a known Function_Record, THE Disassembler SHALL read only that function's file-backed bytes from the Input_Binary on disk.
2. THE Disassembler SHALL decode the bytes as 64-bit x86 with iced-x86 and return for each instruction its address, raw bytes as hex, and Intel-syntax text.
3. THE Disassembler SHALL return the list of distinct direct call target addresses of the function, each with a flag indicating whether the target equals the start address of a known Function_Record and with that Function_Record's name when known.
4. IF the function size exceeds Disasm_Cap, THEN THE Disassembler SHALL decode only the first 65536 bytes and set `truncated` to true in the response.
5. WHEN a disassembly result for an address is produced, THE Disassembler SHALL store the result in the Disasm_Cache.
6. WHEN the Disasm_Cache already holds a result for the requested address, THE Server SHALL return the cached result without reading the Input_Binary.
7. IF `{addr}` is not a valid hexadecimal address with optional `0x` prefix, THEN THE Server SHALL return HTTP 400 with an Error_Body.
8. IF `{addr}` is not the start address of a known Function_Record, THEN THE Server SHALL return HTTP 404 with an Error_Body.
9. IF the function has zero file-backed bytes, THEN THE Server SHALL return HTTP 422 with an Error_Body stating that the function has no bytes on disk.
10. IF the decoder encounters an invalid instruction, THEN THE Disassembler SHALL emit that instruction as `(bad)` with its byte and continue decoding at the next byte.

### Requirement 15: Tier 3 LLM explanation

**User Story:** As a reverse engineer, I want a plain-English explanation of a function on request, so that I can understand unfamiliar code faster.

#### Acceptance Criteria

1. WHEN the Server receives `POST /api/function/{addr}/explain` for a known Function_Record and `LLM_API_KEY` is set, THE Explainer SHALL send one chat completions request to `<LLM_BASE_URL>/chat/completions` using model `LLM_MODEL`.
2. THE Explainer SHALL include in the request the function's raw name, demangled name, address, size, Section name, Function_Role, the Tier 2 disassembly (at most the first 2000 instructions), and the names of known direct call targets.
3. WHEN the Tier 2 result for the requested address is absent from the Disasm_Cache, THE Explainer SHALL obtain the result through the Disassembler before sending the request.
4. WHEN the LLM returns a successful response, THE Server SHALL return HTTP 200 with the plain-English explanation text and store the text in the Explain_Cache.
5. WHEN the Explain_Cache already holds an explanation for the requested address, THE Server SHALL return the cached explanation without contacting the LLM.
6. WHERE `LLM_BASE_URL` is unset, THE Explainer SHALL use `https://openrouter.ai/api/v1`.
7. WHERE `LLM_MODEL` is unset, THE Explainer SHALL use `baidu/ernie-5.5-flash-preview:free`.
8. IF `LLM_API_KEY` is unset or empty, THEN THE Server SHALL return HTTP 503 with an Error_Body whose code is `llm_unavailable` for every explain request.
9. IF the LLM request fails, times out after 60 seconds, or returns a non-success status, THEN THE Server SHALL return HTTP 502 with an Error_Body describing the failure and leave the Explain_Cache unchanged for that address.
10. THE Memcity_CLI SHALL keep the `LLM_API_KEY` value out of every log line, standard output, standard error, API response, and Frontend asset.
11. THE Explainer SHALL contact the LLM only in response to `POST /api/function/{addr}/explain` requests.
12. WHILE `LLM_API_KEY` is unset, THE Memcity_CLI SHALL make no outbound network requests.

### Requirement 16: Strict asset loading

**User Story:** As a viewer, I want the city drawn only from the shipped 3D models, so that the look is consistent and broken assets are obvious.

#### Acceptance Criteria

1. WHEN the Frontend starts, THE Asset_Loader SHALL fetch the Building_Manifest and Props_Manifest from the Server and load every referenced `.glb` file with `GLTFLoader`.
2. WHEN a building `.glb` loads, THE Asset_Loader SHALL verify that the model contains a material named `body` and a material named `windows`.
3. IF a manifest or `.glb` file fails to fetch or parse, THEN THE Frontend SHALL display the Error_Overlay listing the exact path of each failing file.
4. IF a building `.glb` lacks the `body` or `windows` material, THEN THE Frontend SHALL display the Error_Overlay naming the file and the missing material name.
5. THE Renderer SHALL draw buildings and props exclusively from geometry loaded from the embedded `.glb` files, with no procedurally generated box or mesh substitutes at any distance.

### Requirement 17: Instanced rendering

**User Story:** As a user with a large binary, I want the city to stay smooth with 20,000 buildings, so that I can navigate without lag.

#### Acceptance Criteria

1. THE Renderer SHALL create one `InstancedMesh` per primitive of each Archetype and per primitive of each prop, with the `body` and `windows` primitives of an Archetype sharing the same instance matrices and per-instance attributes.
2. THE Renderer SHALL keep the number of building and prop draw calls independent of the number of buildings and props.
3. THE Renderer SHALL apply each instance transform from the Layout using glTF Y-up coordinates in meters.
4. THE Renderer SHALL apply frustum culling and exponential distance fog to the city.
5. WHEN rendering a Layout of 20,000 buildings, THE Renderer SHALL render without falling back to non-glb geometry.

### Requirement 18: Night look and window shader

**User Story:** As a viewer, I want a moody night city with glowing windows, so that the visualization is pleasant and readable.

#### Acceptance Criteria

1. THE Renderer SHALL use a deep midnight-navy background, exponential fog, one dim cool-blue directional light, and an ambient light with intensity at most 0.15.
2. THE Renderer SHALL light the `body` material with the scene lights and render the `windows` material and emissive prop accents as emissive.
3. THE Window_Shader SHALL render a window lit when the window `vUv.x` is less than the instance Lit_Fraction.
4. THE Window_Shader SHALL blend lit window color from warm tungsten to cool tone according to `vUv.y`.
5. THE Window_Shader SHALL apply slow time-based flicker to a subset of lit windows selected from the window UV.
6. WHILE a building is selected, THE Window_Shader SHALL pulse all windows of that building to full brightness.
7. WHILE a building uses a ruin Archetype, THE Window_Shader SHALL keep windows mostly dark with irregular flicker.
8. WHERE the Quality_Setting is `High`, THE Renderer SHALL enable `UnrealBloomPass` with a luminance threshold that limits bloom to windows, lamps, wisps, the selected building, and Call_Roads, and SHALL enable shadows.
9. WHERE the Quality_Setting is `Low`, THE Renderer SHALL enable bloom and disable shadows.
10. WHERE the Quality_Setting is `Off`, THE Renderer SHALL disable bloom and shadows.
11. WHEN the user changes the Quality_Setting, THE Frontend SHALL apply the setting without reloading the page and store the setting in browser local storage.

### Requirement 19: Selection, side panel, and call roads

**User Story:** As a reverse engineer, I want to click a building and see its code and calls, so that I can follow control flow through the city.

#### Acceptance Criteria

1. WHEN the user hovers a building, THE Frontend SHALL show the Tooltip with the function name, address, size, and Section name.
2. WHEN the user clicks a building, THE Frontend SHALL select the building, request its Tier 2 disassembly, and open the Side_Panel.
3. WHILE the Tier 2 request is pending, THE Side_Panel SHALL show a loading indicator.
4. WHEN the Tier 2 response arrives, THE Side_Panel SHALL display the instruction list and the outgoing call targets as clickable entries.
5. WHEN the Tier 2 response arrives, THE Renderer SHALL draw one Call_Road from the selected building to each building whose function is a known direct call target, excluding the selected function itself.
6. THE Renderer SHALL draw Call_Roads only for the currently selected building.
7. WHEN the user clicks an outgoing call entry for a known function, THE Frontend SHALL select that function's building and move the camera to that building.
8. WHEN the user closes the Side_Panel or presses Escape, THE Frontend SHALL deselect the building and remove all Call_Roads.
9. IF the Tier 2 request fails, THEN THE Side_Panel SHALL display the Error_Body message.

### Requirement 20: Explain button states

**User Story:** As a reverse engineer, I want a clear Explain button that tells me when it is unavailable, so that I know whether an LLM is configured.

#### Acceptance Criteria

1. WHILE City_JSON reports `llmAvailable` false, THE Side_Panel SHALL show the Explain button disabled with the message "Set LLM_API_KEY to enable Explain".
2. WHEN the user clicks the enabled Explain button, THE Frontend SHALL send `POST /api/function/{addr}/explain` for the selected function.
3. WHILE the explain request is pending, THE Side_Panel SHALL show a loading state and disable the Explain button.
4. WHEN the explain response arrives, THE Side_Panel SHALL display the explanation text.
5. IF the explain request fails, THEN THE Side_Panel SHALL display the Error_Body message and re-enable the Explain button.
6. THE Frontend SHALL send explain requests only in response to user clicks on the Explain button.

### Requirement 21: Navigation, search, and minimap

**User Story:** As a user, I want to fly around, search, and jump via a minimap, so that I can find functions in a large city.

#### Acceptance Criteria

1. THE Frontend SHALL provide an orbit camera controlled by mouse and a fly mode controlled by the W, A, S, and D keys.
2. WHEN the user types in the Search_Box, THE Frontend SHALL list up to 20 Function_Records whose raw name, demangled name, or hex address contains the query, compared case-insensitively.
3. WHEN the user chooses a Search_Box result or presses Enter, THE Frontend SHALL move the camera to the chosen building and select the building.
4. THE Minimap SHALL show all District rectangles, District labels, and the current camera position.
5. WHEN the user clicks a point on the Minimap, THE Frontend SHALL move the camera to the corresponding city position.
6. WHILE keyboard focus is in the Search_Box, THE Frontend SHALL ignore W, A, S, and D fly controls.

### Requirement 22: Test fixtures and automated tests

**User Story:** As a developer, I want small committed fixture binaries and tests, so that parsing and layout are verified on every platform without toolchains.

#### Acceptance Criteria

1. THE Fixture_Generator SHALL write one minimal valid PE32+ x86-64 file and one minimal valid ELF64 x86-64 file byte by byte into `tests/fixtures/`, without a C compiler or cross toolchain.
2. THE Fixture_Generator SHALL include in each fixture at least one named function symbol, one Rust mangled name, one Itanium C++ mangled name, one function present only in the Exception_Table, an entry point, at least one direct call between two functions, and at least two rodata strings of 4 or more characters.
3. THE Fixture_Generator SHALL include at least one export in the PE fixture.
4. WHEN the Fixture_Generator runs twice, THE Fixture_Generator SHALL produce byte-identical fixture files.
5. THE repository SHALL commit both the Fixture_Generator source and the generated files under `tests/fixtures/`.
6. THE Parser test suite SHALL verify, for each fixture, the expected Function_Record addresses, sizes, names, demangled names, Function_Roles, Discovery_Sources, and String_Records.
7. THE Layout_Engine test suite SHALL verify determinism, absence of District overlap, absence of building footprint overlap, archetype mapping for every Size_Bucket boundary, Stacked_Building vertical offsets, and Lit_Fraction mapping.
8. THE repository SHALL include one API integration test that starts the Server on a fixture and verifies `GET /api/city` and `GET /api/function/{addr}/disasm` responses.
9. WHEN `cargo test` runs on Windows, Linux, or macOS, THE test suites SHALL pass without network access.

### Requirement 23: Documentation and Kiro artifacts

**User Story:** As a contributor, I want a README and Kiro steering and hook files, so that I can understand, build, and extend the project.

#### Acceptance Criteria

1. THE repository SHALL include a README covering installation with Rust and Bun, usage, an architecture diagram, an explanation of Tier 1, Tier 2, and Tier 3 lazy evaluation, the LLM_Config environment variables, and a note disclosing that the 3D assets were produced with a Blender/Codex workflow.
2. THE repository SHALL include `.kiro/steering/product.md`, `.kiro/steering/tech.md`, `.kiro/steering/structure.md`, and `.kiro/steering/assets.md`.
3. THE `.kiro/steering/assets.md` file SHALL document both the Building_Manifest schema and the Props_Manifest schema, including file names, roles, dimensions, `stackStep`, the `body` and `windows` material contract, and the rule that props are selected by `name`.
4. THE repository SHALL include a `.kiro/hooks/` rule that runs `cargo test` when a Rust source file (`*.rs`) changes.

### Requirement 24: Delivery phases

**User Story:** As the project owner, I want the work delivered in ordered phases, so that I can stop after any phase with a working demo.

#### Acceptance Criteria

1. THE implementation plan SHALL order work as: (1) Cargo workspace and Parser with fixture tests, (2) Layout_Engine with tests, (3) Server, rust-embed, and Frontend rendering with Window_Shader, bloom, and Quality_Setting, (4) Tier 2 disassembly, Disasm_Cache, Side_Panel, and Call_Roads, (5) Tier 3 Explainer with Explain_Cache and offline mode, (6) Search_Box, Minimap, Tooltip, API integration test, and README.
2. WHEN each phase is complete, THE repository SHALL build and pass `cargo test` and, from phase 3 onward, `bun run build`.
