# memcity: assets

Everything under `assets/` is a **read-only input**. Never generate, edit, rename or delete `.glb`, `.blend`, `.png`, `.py` or `manifest.json` files there. The 3D assets were produced with a Blender/Codex workflow.

All models use glTF Y-up, meters, origin at the ground center of the footprint. The manifest `bbox` is in Blender XYZ (Z up): `width` is X, `depth` is Blender Y (glTF Z), `height` is Blender Z (glTF Y).

## Building manifest: `assets/buildings/manifest.json`

Root: `units` ("meters"), `bboxAxes` ("Blender XYZ"), `gltfUpAxis` ("Y"), `stackStep` (2.0), `assets[]`.

Asset entry fields: `id`, `role`, `file`, `bbox {min, max, width, depth, height}`, `nativeHeight`, `triangles`, `windows`, `bytes`, `modelSeed`, and `sizeRangeBytes [min, max)` for role `function` only (`mega_tower` max is `null`, treated as Stack_Threshold = 262144).

| id | role | file | footprint W x D (m) | nativeHeight (m) | sizeRangeBytes |
|---|---|---|---|---|---|
| shack | function | shack.glb | 4.0 x 4.0 | 3.0 | [0, 64) |
| house | function | house.glb | 5.0 x 5.0 | 4.5 | [64, 256) |
| shop_row | function | shop_row.glb | 7.0 x 5.0 | 3.6 | [256, 1024) |
| apartment_block | function | apartment_block.glb | 6.0 x 6.0 | 10.8 | [1024, 4096) |
| office_tower | function | office_tower.glb | 7.0 x 7.0 | 18.4 | [4096, 16384) |
| skyscraper | function | skyscraper.glb | 8.0 x 8.0 | 31.5 | [16384, 65536) |
| mega_tower | function | mega_tower.glb | 10.0 x 10.0 | 36.0 | [65536, null) |
| tier_base | stack_base | tier_base.glb | 6.0 x 6.0 | 2.0 | n/a |
| tier_mid | stack_mid | tier_mid.glb | 6.0 x 6.0 | 2.0 | n/a |
| tier_roof | stack_roof | tier_roof.glb | 6.0 x 6.0 | 1.5 | n/a |
| landmark_clocktower | entry | landmark_clocktower.glb | 7.0 x 7.0 | 17.2 | n/a |
| gate | export | gate.glb | 6.0 x 4.0 | 4.75 | n/a |
| sign | string | sign.glb | 1.2 x 0.4 | 1.5 | n/a |
| ruin_small | ruin | ruin_small.glb | 4.8 x 4.4 | 3.8 | n/a (ruin < 1024 B) |
| ruin_tall | ruin | ruin_tall.glb | 6.8 x 6.5 | 14.2 | n/a (ruin >= 1024 B) |

The engine must read these values from the manifest at runtime. Only `Stack_Threshold` (262144) and `Ruin_Size_Threshold` (1024) are constants.

The `sizeRangeBytes` buckets are informational. Regular functions pick their archetype from the binary's own size distribution (see "Dynamic skyline" below), not from fixed byte buckets.

### Dynamic skyline

Regular functions (role `function`) are ranked by byte size within the binary. The percentile `p` picks the archetype: `0.00..0.20` `shack` (< 0.10) / `house`, `0.20..0.50` `shop_row` (< 0.35) / `apartment_block`, `0.50..0.78` `office_tower`, `0.78..0.94` `skyscraper`, `0.94..1.00` `mega_tower`. Functions of `Stack_Threshold` bytes or more are stacked towers instead. Single buildings scale vertically (`yScale`) by `complexity * (0.85 + 0.30 * t)`, where `t = (ln(size) - ln(minSize)) / max(ln(maxSize) - ln(minSize), 1e-6)` and `complexity` runs from 0.75 (tiny binary) to 1.40 (huge binary).

Role limits (so ruins and gates stay accents): exactly one `landmark_clocktower` (the entry point), `ruin_*` only for zero-size / dead stubs (unnamed and <= 16 bytes, or constant fill) and at most 8% of all functions, `gate` only for exports and at most `max(16, 12%)` of all functions.

### Stacked buildings

Piece k sits at `y = k * stackStep` (k=0 `tier_base`, k=1..N `tier_mid`, k=N+1 `tier_roof`). All pieces use y-scale 1.0 and share one Lit_Fraction.

### Material contract

Every building `.glb` must contain materials named `body` and `windows`. `body` is lit by the scene lights. `windows` is emissive and driven by the window shader (`vUv.x < litFraction` means lit; `vUv.y` blends warm to cool). A missing material is a hard error shown in the error overlay with the file name and material name.

## Props manifest: `assets/props/manifest.json`

Root: `units`, `up` ("Y"), `origin` ("ground-center"), `props[]` with `name`, `file`, `role`, `nativeHeight`, `footprint [width, depth]`, `triangles`.

**Props are selected by `name`, not by file name or index.**

| name | file | role | footprint (m) | nativeHeight (m) | placement |
|---|---|---|---|---|---|
| prop_streetlamp | prop_streetlamp.glb | prop_street | 1.152 x 0.454 | 3.816 | both curbs of every straight road tile, every 18 m, arm (local +X) pointing at the street |
| prop_pumpkin | prop_pumpkin.glb | prop_decor | 0.666 x 0.7 | 0.664 | around clocktower and gates |
| prop_dead_tree | prop_dead_tree.glb | prop_decor | 2.52 x 2.49 | 4.5 | unused cells, district margins |
| prop_tombstone | prop_tombstone.glb | prop_freed | 0.811 x 0.35 | 1.203 | next to every ruin |
| prop_iron_fence | prop_iron_fence.glb | prop_border | 4.0 x 0.25 | 1.6 | special district perimeter |
| prop_wisp | prop_wisp.glb | prop_leak | 0.493 x 0.371 | 0.8 | next to ruins and entropy >= 7.0 buildings |

`prop_neon_bollard` is placed on the same curbs (on the tiles between lamps) when the props manifest lists it. It is not shipped yet, so bollards are skipped and the HUD says so.

## Street kit manifest: `assets/streetkit/manifest.json`

Root: `vehicle` (required). Served at `/assets/streetkit/manifest.json` and `/assets/streetkit/<file>` (only `*.glb` and `manifest.json`; `.png`, `.py` are never served).

`vehicle`: `file` (`vehicle_frankenrod.glb`), `animations` (`["WingFold", "WingFlap"]`), `triangles`, `bytes`, `bbox {min, max, width, length, height}` (Blender XYZ meters, wings spread, pose `WingFlap` frame 1), `foldedBbox`, `bodyBbox`. The vehicle is the entry with `role === "vehicle"`; the manifest has no explicit role field, so the `vehicle` key implies it. In glTF the car faces -Z (Blender +Y), is 4.2 m long, 2.3 m wide folded and 5.4 m wide with spread wings.

**Animation contract.** The glTF must export exactly two clips: `WingFold` and `WingFlap` (names matched case-insensitively; a missing clip is a hard error naming the file and clip). They animate the two wing nodes (`wing_left`, `wing_right`) of `frankenrod_body`.

- `WingFold` plays once and stays clamped on its last frame: the folded, gothic-tailfin pose. Its first frame equals `WingFlap` frame 1, so cross-fades are seamless.
- `WingFlap` loops.
- Grounded / driving: `WingFold`. Fly (button or `F`), ascending above street level, or Auto-Cruise: `crossFadeTo` `WingFlap` over 0.35 s (`timeScale` 1.0, 1.7 while ascending or boosting). Landing or switching back to Drive: `crossFadeTo` `WingFold` over 0.35 s.
- `AnimationMixer.update(delta)` runs every frame.

**Roads are not assets.** The street kit ships only the vehicle. Roads are drawn into the ground texture: the layout emits `layout.roads[]` (`kind` `straight` | `cross`, `pos`, `rotY` 0 or pi/2) on a 6 m lattice, the frontend packs it into a one-byte-per-tile mask, and the ground fragment shader paints asphalt, sidewalks, curbs, dashed center lines and a double line on arterials from it (`frontend/src/render/groundRoads.ts`). No road geometry or road `.glb` exists.

**City plan (layout engine).** Districts are separated by exactly 6 m corridors. Inside a district, lots form blocks of 4 x 4 lots with a street after every block: 6 m local streets, and every third street is a 12 m arterial (two adjacent straight tiles). Every lot has a 3 m setback on each side (6 m between neighboring buildings). Lots are zoned by rank: the landmark and the biggest buildings take the lots nearest the district center (downtown); gates, ruins, signs and small buildings go outward; unused outskirts get dead trees. Streetlamps stand on both curbs of every straight tile, every 18 m, never on the inner side of an arterial or at a side-street mouth.

## Rendering rules

- One `InstancedMesh` per glTF primitive per archetype/prop. `body` and `windows` primitives of one archetype share instance matrices and attributes.
- No procedural geometry substitutes. Asset load failure shows the error overlay with the exact failing path.
- Assets are served at `/assets/buildings/<file>`, `/assets/buildings/manifest.json`, `/assets/props/<file>`, `/assets/props/manifest.json`, `/assets/streetkit/<file>`, `/assets/streetkit/manifest.json`.
- The vehicle is the loaded scene itself. There is no procedural building or vehicle geometry; roads are shader-painted ground (above).
