# memcity: structure

```
memcity/
  Cargo.toml                  workspace
  crates/
    memcity-core/             Parser, Layout_Engine, models, entropy, demangle, strings, manifest bindings. No I/O, no network.
    memcity-server/           axum Server, rust-embed, Disassembler, Explainer; bin `memcity`
    memcity-fixtures/         Fixture_Generator bin: writes tests/fixtures/sample.exe + sample.elf
  frontend/                   Bun + Vite + strict TypeScript + three.js (src/, eslint.config.js, bun.lock)
  frontend/dist/              build output, embedded into the release binary (gitignored)
  assets/buildings/           READ-ONLY .glb + manifest.json (embedded)
  assets/props/               READ-ONLY .glb + manifest.json (embedded)
  tests/fixtures/             committed generated PE/ELF fixtures
  docs/api-contract.json      shared HTTP/JSON contract
  .kiro/steering/             product.md, tech.md, structure.md, assets.md
  .kiro/hooks/                cargo test on *.rs save, bun lint on frontend *.ts save
  README.md
```

## Ownership boundaries

- `memcity-core` owns all deterministic logic. `memcity-server` owns all I/O (disk reads, HTTP, LLM).
- Each property test lives in its own file under `crates/<crate>/tests/`.
- Nothing under `assets/` is ever created, modified or deleted by the build or by tasks.

## Conventions

- Addresses and sizes in JSON are lowercase `0x` hex strings. Layout coordinates are plain numbers (meters, quantized to 0.001).
- Names in JSON are camelCase; enum values lowercase.
- PE addresses are full virtual addresses (ImageBase + RVA).
