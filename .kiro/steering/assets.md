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

### Stacked buildings

Piece k sits at `y = k * stackStep` (k=0 `tier_base`, k=1..N `tier_mid`, k=N+1 `tier_roof`). All pieces use y-scale 1.0 and share one Lit_Fraction.

### Material contract

Every building `.glb` must contain materials named `body` and `windows`. `body` is lit by the scene lights. `windows` is emissive and driven by the window shader (`vUv.x < litFraction` means lit; `vUv.y` blends warm to cool). A missing material is a hard error shown in the error overlay with the file name and material name.

## Props manifest: `assets/props/manifest.json`

Root: `units`, `up` ("Y"), `origin` ("ground-center"), `props[]` with `name`, `file`, `role`, `nativeHeight`, `footprint [width, depth]`, `triangles`.

**Props are selected by `name`, not by file name or index.**

| name | file | role | footprint (m) | nativeHeight (m) | placement |
|---|---|---|---|---|---|
| prop_streetlamp | prop_streetlamp.glb | prop_street | 1.152 x 0.454 | 3.816 | along every avenue |
| prop_pumpkin | prop_pumpkin.glb | prop_decor | 0.666 x 0.7 | 0.664 | around clocktower and gates |
| prop_dead_tree | prop_dead_tree.glb | prop_decor | 2.52 x 2.49 | 4.5 | unused cells, district margins |
| prop_tombstone | prop_tombstone.glb | prop_freed | 0.811 x 0.35 | 1.203 | next to every ruin |
| prop_iron_fence | prop_iron_fence.glb | prop_border | 4.0 x 0.25 | 1.6 | special district perimeter |
| prop_wisp | prop_wisp.glb | prop_leak | 0.493 x 0.371 | 0.8 | next to ruins and entropy >= 7.0 buildings |

## Rendering rules

- One `InstancedMesh` per glTF primitive per archetype/prop. `body` and `windows` primitives of one archetype share instance matrices and attributes.
- No procedural geometry substitutes. Asset load failure shows the error overlay with the exact failing path.
- Assets are served at `/assets/buildings/<file>`, `/assets/buildings/manifest.json`, `/assets/props/<file>`, `/assets/props/manifest.json`.
