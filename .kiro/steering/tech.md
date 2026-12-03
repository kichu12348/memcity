# memcity: tech

## Platform

Native Windows 11, stable Rust, Bun. Must also build on Linux/macOS without a C compiler (so reqwest uses rustls).

## Rust crates

| Purpose | Crate |
|---|---|
| PE/ELF parsing | `goblin` |
| Demangling | `rustc-demangle`, `cpp_demangle` |
| Disassembly (Tier 2) | `iced-x86` |
| HTTP server | `axum`, `tokio`, `tower-http` (catch-panic) |
| Embedding | `rust-embed` (frontend/dist, assets/buildings, assets/props) |
| LLM client | `reqwest` with `rustls-tls` |
| Browser launch | `open` |
| Property tests | `proptest` (>= 100 cases, tag `Feature: memcity, Property N: <text>`) |

## Frontend tooling: Bun only

Never run `npm`, `npx`, `node` or `yarn`. Use `bun install`, `bun run dev|build|lint|typecheck`, `bun test`, `bunx`.
No `package-lock.json`, `npm-shrinkwrap.json` or `yarn.lock`. `bun.lock` is committed.

- Three.js + `GLTFLoader`, Vite, strict TypeScript.
- `tsconfig.json`: `strict`, `noUncheckedIndexedAccess`, `noImplicitOverride`, `noUnusedLocals`.
- ESLint v9 flat config (`frontend/eslint.config.js`) with `typescript-eslint` type-checked rules. Forbidden: `any`, `eslint-disable`, `@ts-ignore`, non-null assertions.
- `bun run build` = `tsc --noEmit && vite build`, output `frontend/dist`.

## Commands

```
cargo test --workspace
cargo run -p memcity-fixtures          # regenerate tests/fixtures (deterministic)
bun install --cwd frontend  (or: cd frontend; bun install)
bun run lint / typecheck / build / test   (inside frontend/)
cargo build --release                  # needs frontend/dist built first
```

## Shared contract

`docs/api-contract.json` is the single source of truth for the HTTP API JSON. Rust serde models in `memcity-core` and TypeScript types in `frontend/src/api.ts` must match it.
