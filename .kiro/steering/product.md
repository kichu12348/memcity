# memcity: product

memcity turns a compiled x86-64 binary (PE32+ or ELF64) into a navigable 3D night city in the browser.

- Sections become **districts**. Functions become **buildings**. Rodata strings become **signs**.
- Window lighting reflects code entropy (more entropy, more lit windows).
- Outgoing calls of the selected function become glowing **call roads**.
- Halloween props (streetlamps, pumpkins, dead trees, tombstones, wisps, iron fences) mark avenues, special code and ruins.
- Entry point = `landmark_clocktower` (one per city). Exports = `gate` (capped). Dead stubs (zero-size, tiny unnamed, constant fill) = `ruin_small` / `ruin_tall` (at most 8%). Every other function is a regular building whose archetype and height come from its percentile in the binary's own size distribution.
- A planned city: 6 m corridors between districts, blocks of 4 x 4 lots inside each district separated by streets (every third an arterial), downtown (biggest buildings, landmark) at the center, small buildings and ruins outward. Roads are painted into the ground texture; streetlamps stand on the curbs and a warm point-light pool follows the nearest lamps. The car drives on the streets and cannot pass through buildings.
- A flyable Frankenstein hot rod (Orbit / Drive / Fly / Auto-Cruise) with animated bat wings.
- At most 25,000 functions are drawn (the largest by size); the HUD says "Showing top 25,000 of N functions". At most 1,200 meaningful, deduplicated rodata strings become signs.
- Functions of 262144 bytes or more become stacked towers (`tier_base` + N x `tier_mid` + `tier_roof`).

## Usage

`memcity <path-to-binary>` starts a loopback-only server (127.0.0.1, port 7878 or a free port) and opens the browser.

## Lazy three-tier model

1. **Tier 1 (startup):** goblin parses headers, sections, symbols, exception tables, exports, entry point and rodata strings. No disassembly. The layout is computed once and cached as City_JSON.
2. **Tier 2 (click a building):** `GET /api/function/{addr}/disasm` reads only that function's bytes from disk and decodes them with iced-x86 (cap 65536 bytes). Cached by address.
3. **Tier 3 (click Explain):** `POST /api/function/{addr}/explain` calls an OpenAI-compatible endpoint. Only when `LLM_API_KEY` is set. Cached by address. Without a key there are no outbound network requests at all.

## Non-goals

32-bit, ARM, live process memory, debugging, writing to binaries, generating or editing 3D assets.

## Hard rules

- Only the shipped `.glb` files are rendered. No procedural Three.js box/mesh fallbacks, ever. A failed manifest or `.glb` load shows an error overlay with the exact failing path.
- `LLM_API_KEY` never appears in logs, stdout/stderr, API responses or assets.
- Output of the layout engine is deterministic and byte-identical across platforms.
