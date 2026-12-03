# memcity

memcity turns a compiled x86-64 binary (PE32+ or ELF64) into a navigable 3D night city in your browser.

- Sections become **districts**. Functions become **buildings**. Rodata strings become **signs**.
- Window lighting follows code entropy: more entropy, more lit windows.
- The outgoing calls of the selected function become glowing **call roads**.
- Halloween props (streetlamps, pumpkins, dead trees, tombstones, wisps, iron fences) mark avenues, special code and ruins.
- The entry point is the clock tower. Exports are gates. Dead stubs are ruins. Every other function is a building whose height comes from its size compared with the rest of the binary: the biggest ones tower downtown, small ones sit in the outskirts. Functions of 262144 bytes or more become stacked towers.
- Streets are painted into the ground, with streetlamps on the curbs. You can drive, fly or auto-cruise a Frankenstein hot rod through the city.

Not supported: 32-bit and ARM binaries, live process memory, debugging, and writing to binaries.

## Quick start (try it in two minutes)

memcity needs a program to look at. The easiest test file is **memcity itself**: run the memcity executable and give it the memcity executable as the file to explore. That is a real program with about 16,000 functions, so you get a full city.

### Option A: download the release (no tools needed)

1. Open the **Releases** page of this repository and download the file for your system:

   | System | File |
   |---|---|
   | Windows | `memcity-windows-x86_64.exe` |
   | Linux | `memcity-linux-x86_64` |
   | macOS (Apple Silicon) | `memcity-macos-arm64` |

2. Run it and pass **itself** as the file to explore.

   Windows (PowerShell, in the folder you downloaded it to):
   ```powershell
   .\memcity-windows-x86_64.exe .\memcity-windows-x86_64.exe
   ```
   If Windows SmartScreen warns about the file, choose **More info**, then **Run anyway**.

   Linux / macOS (terminal):
   ```bash
   chmod +x ./memcity-linux-x86_64          # use memcity-macos-arm64 on a Mac
   ./memcity-linux-x86_64 ./memcity-linux-x86_64
   ```
   On a Mac you may first need to allow the file: run `xattr -d com.apple.quarantine ./memcity-macos-arm64`.

3. Your browser opens at `http://127.0.0.1:7878/`. If no tab opens, paste that address (it is printed in the terminal) into a browser. Press Ctrl+C in the terminal to stop.

Any other 64-bit Windows `.exe`/`.dll` or Linux ELF works the same way: `memcity <file>`. To try a small one, use the bundled `tests/fixtures/sample.exe` or `tests/fixtures/sample.elf` from this repository.

### Option B: clone, build and run

You need [Rust](https://rustup.rs/) (stable) and [Bun](https://bun.sh/). Nothing else (no C compiler, no Node).

```bash
git clone <this-repository-url>
cd memcity
cd frontend
bun install
bun run build
cd ..
cargo build --release
```

Then run the program you just built, on itself:

Windows (PowerShell):
```powershell
.\target\release\memcity.exe .\target\release\memcity.exe
```

Linux / macOS:
```bash
./target/release/memcity ./target/release/memcity
```

### What to try first

- Look around: drag to orbit, scroll to zoom. The start view looks across the skyline at street level.
- Click the **Drive** button, then use **W/S** to accelerate and **A/D** to steer. Press **F** to fly (the wings spread and flap) and **C** for Auto-Cruise.
- Click any building to see its disassembly and the functions it calls. Use the search box to jump to a function.
- The **Explain** button needs an LLM key. If the release was built with a key, Explain already works; otherwise see [LLM explanations](#llm-explanations-tier-3). Everything else works without it.
## Installation

You need:

- [Rust](https://rustup.rs/) (stable). No C compiler is required, on Windows, Linux or macOS. TLS for the optional LLM call uses rustls with a pure-Rust crypto provider.
- [Bun](https://bun.sh/) for the frontend. Bun is the only JavaScript tool used. Do not run `npm`, `npx`, `node` or `yarn`.

## Build

The release binary embeds the built frontend and the 3D assets, so build the frontend first:

```
cd frontend
bun install
bun run build
cd ..
cargo build --release
```

The binary is `target/release/memcity` (`memcity.exe` on Windows). It needs no other files at run time.

## Run after building

Run the built binary with the path of the file you want to explore. From the repository root on Windows (PowerShell):

```powershell
# Explore one of the bundled test fixtures
.\target\release\memcity.exe tests\fixtures\sample.exe

# Explore any x86-64 PE or ELF file
.\target\release\memcity.exe C:\path\to\some.exe

# Explore memcity itself (a bigger city, about 16,000 functions)
.\target\release\memcity.exe .\target\release\memcity.exe
```

On Linux or macOS use `./target/release/memcity path/to/binary`.

1. memcity prints `http://127.0.0.1:<port>/` and opens it in your default browser. If no tab opens, copy the URL into a browser.
2. Leave the terminal open while you use the city. Press Ctrl+C in the terminal to stop the server.
3. To use the Explain button, set the key before starting (see [LLM explanations](#llm-explanations-tier-3)):

   ```powershell
   $env:LLM_API_KEY = "sk-or-..."  # an OpenRouter key
   .\target\release\memcity.exe tests\fixtures\sample.exe
   ```

Because the exe embeds everything, you can copy `memcity.exe` to any folder, or add it to your `PATH`, and run it as `memcity <path-to-binary>`.

If you change the frontend, rerun `bun run build` in `frontend/` and then `cargo build --release`, otherwise the exe keeps the old frontend.

### Controls

- **Orbit** (default): drag with the mouse to orbit, scroll to zoom. W, A, S, D fly the camera, Shift speeds up, Q and E move down and up.
- **Drive**: W/S throttle, A/D steer (the car banks into turns), Shift boosts, drag to look around. The car cannot pass through buildings.
- **Fly** (button or F): the wings flap. Space or E climb, Ctrl or Q descend. Press F again to land.
- **Auto-Cruise** (button or C): the car flies a loop around the district with the tallest skyscraper. Press C to stop.
- Keyboard controls are ignored while the search box has focus.
- Hover a building for its name, address, size and section. Click it to open the side panel with the disassembly and outgoing calls. Click a call entry to jump to that function.
- Press Escape or close the panel to deselect.
- Use the search box (name or hex address) to fly to a function, and click the minimap to move the camera.
- The Quality buttons (High, Low, Off) switch bloom and shadows without a reload.

## Usage

```
memcity <path-to-binary>
```

memcity parses the binary, starts a server on `127.0.0.1` only, prints the URL and opens your default browser.

- The server listens on port 7878. If that port is busy it uses a free port chosen by the OS. The printed URL is always `http://127.0.0.1:<port>/`.
- If the browser cannot be opened, memcity prints a warning with the URL and keeps serving.
- Press Ctrl+C to stop.
- Exit codes: `2` for missing or extra arguments (usage goes to stderr), `1` for an unreadable file or an unsupported format (PE32+ x86-64 and ELF64 x86-64 only).

| Environment variable | Meaning |
|---|---|
| `MEMCITY_NO_BROWSER` | When set to a non-empty value, memcity does not open a browser. Use it for headless runs and smoke tests. |
| `LLM_API_KEY` | Enables the Explain button. See [LLM explanations](#llm-explanations-tier-3). |
| `LLM_BASE_URL` | OpenAI-compatible base URL. Default `https://openrouter.ai/api/v1`. |
| `LLM_MODEL` | Model name. Default `baidu/ernie-5.5-flash-preview:free`. |

## How it works

```
 memcity <binary>
      |
      v
 +-------------------+   Tier 1 (startup, no disassembly)
 | memcity-core      |   goblin: headers, sections, symbols, exception tables,
 |  parse + layout   |   exports, entry point, rodata strings -> Tier1Data
 +---------+---------+   layout engine: deterministic districts / buildings / props
           |
           v   City_JSON built once and cached
 +-------------------------------------------------------------+
 | memcity-server (axum, 127.0.0.1 only)                       |
 |                                                             |
 |  GET  /api/city                       cached City_JSON      |
 |  GET  /api/function/{addr}/disasm     Tier 2: iced-x86      |
 |  POST /api/function/{addr}/explain    Tier 3: LLM           |
 |  GET  /, /assets/buildings/*, /assets/props/*               |
 |                                       rust-embed (release)  |
 +----------------------------+--------------------------------+
                              |
                              v
              Browser: three.js frontend
              InstancedMesh per .glb primitive, window shader,
              bloom, side panel, call roads, search, minimap
```

Crates:

| Path | Role |
|---|---|
| `crates/memcity-core` | Parser, layout engine, models, entropy, demangling, string extraction. No I/O, no network. |
| `crates/memcity-server` | axum server, embedded assets, disassembler, LLM client, the `memcity` binary. |
| `crates/memcity-fixtures` | Writes the deterministic PE and ELF test fixtures into `tests/fixtures/`. |
| `frontend/` | Bun + Vite + strict TypeScript + three.js. |
| `assets/` | Read-only `.glb` models and manifests. |
| `docs/api-contract.json` | Shared HTTP/JSON contract. |

### Lazy evaluation in three tiers

1. **Tier 1, at startup.** goblin reads headers, sections, symbols, exception tables, exports, the entry point and rodata strings. Nothing is disassembled. The layout is computed once and cached as City_JSON, so `GET /api/city` returns the same bytes for the whole run.
2. **Tier 2, when you click a building.** `GET /api/function/{addr}/disasm` reads only that function's bytes from the input file (at most 65536) and decodes them with iced-x86. The result is cached by address. A cached result is returned without touching the file again.
3. **Tier 3, when you click Explain.** `POST /api/function/{addr}/explain` sends the function's metadata, its disassembly (at most the first 2000 instructions) and the names of known call targets to an OpenAI-compatible endpoint. The result is cached by address.

Addresses and sizes in all JSON are lowercase `0x` hex strings. PE addresses are full virtual addresses (ImageBase + RVA).

### LLM explanations (Tier 3)

Explain is off unless `LLM_API_KEY` is set and non-empty. While it is unset:

- `POST /api/function/{addr}/explain` returns 503 with error code `llm_unavailable`.
- memcity makes no outbound network requests at all. No HTTP client is even created.
- The Explain button is disabled and says "Set LLM_API_KEY to enable Explain".

With a key, memcity sends one `POST <LLM_BASE_URL>/chat/completions` per function that has not been explained yet, with a 60 second timeout. A failure, a timeout or a non-2xx reply gives a 502 `llm_failed` error and nothing is cached. The key is read once at startup, is never logged or printed, and never appears in any response.

PowerShell:

```
$env:LLM_API_KEY = "sk-or-..."  # an OpenRouter key
$env:LLM_MODEL = "baidu/ernie-5.5-flash-preview:free"  # optional
$env:LLM_BASE_URL = "https://openrouter.ai/api/v1"  # optional, any OpenAI-compatible server
memcity C:\path\to\program.exe
```

bash:

```
LLM_API_KEY=sk-or-... memcity ./program
```

### HTTP API

`docs/api-contract.json` is the single source of truth. Errors always have the shape `{"error":{"code":"...","message":"..."}}`.

| Status | Code | When |
|---|---|---|
| 400 | `bad_address` | `{addr}` is not hex with an optional `0x` prefix |
| 404 | `not_found` | unknown `/api/` route |
| 404 | `unknown_function` | `{addr}` is not the start of a known function |
| 422 | `no_bytes` | the function has no bytes in the file (for example `.bss`) |
| 500 | `internal` | a handler panicked or the input file could not be read; the server keeps serving |
| 502 | `llm_failed` | the LLM request failed, timed out or returned a non-2xx status |
| 503 | `llm_unavailable` | `LLM_API_KEY` is unset or empty |

## Frontend development

Run these inside `frontend/`:

```
bun install          # install dependencies (bun.lock is committed)
bun run dev          # Vite dev server
bun run build        # tsc --noEmit && vite build, output in frontend/dist
bun run lint         # ESLint v9 with typescript-eslint type-checked rules
bun run typecheck    # tsc --noEmit
bun test             # unit tests
```

Only the shipped `.glb` files are rendered. There are no procedural fallbacks: if a manifest or model fails to load, the page shows an error overlay with the exact failing path.

## Tests

```
cargo test --workspace                 # Rust unit, property and integration tests (offline)
cargo run -p memcity-fixtures          # regenerate tests/fixtures/sample.exe and sample.elf (deterministic)
cd frontend; bun test                  # frontend tests
```

All tests run without network access. The server tests start the real router on an ephemeral loopback port, use a loopback mock for the LLM endpoint, and exercise the generated PE and ELF fixtures.

## 3D assets

The models under `assets/buildings` and `assets/props` were produced with a Blender/Codex workflow. They are read-only inputs: the build and the tests never create, modify or delete anything under `assets/`. The server exposes only `*.glb` files and `manifest.json` from those folders.
