import { describe, expect, test } from "bun:test";
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { FLICKER_SUBSET_FRACTION, isFlickerWindow, isWindowLit, windowHash } from "./windowShader";

describe("isWindowLit", () => {
  test("lit when uvX is strictly below litFraction", () => {
    expect(isWindowLit(0.1, 0.5)).toBe(true);
    expect(isWindowLit(0.4999, 0.5)).toBe(true);
    expect(isWindowLit(0.5, 0.5)).toBe(false);
    expect(isWindowLit(0.9, 0.5)).toBe(false);
  });

  test("fraction 0 lights nothing, fraction 1 lights every window", () => {
    for (let i = 0; i < 100; i++) {
      const u = i / 100;
      expect(isWindowLit(u, 0)).toBe(false);
      expect(isWindowLit(u, 1)).toBe(true);
    }
  });

  test("the lit share of uniformly spread windows tracks litFraction", () => {
    const n = 1000;
    for (const lit of [0.15, 0.5, 0.95]) {
      let count = 0;
      for (let i = 0; i < n; i++) if (isWindowLit((i + 0.5) / n, lit)) count++;
      expect(Math.abs(count / n - lit)).toBeLessThan(0.002);
    }
  });
});

describe("flicker subset", () => {
  test("hash is in [0, 1) and a minority of windows flicker", () => {
    let flicker = 0;
    const n = 4000;
    for (let i = 0; i < n; i++) {
      const u = ((i * 7919) % n) / n;
      const v = ((i * 104729) % n) / n;
      const h = windowHash(u, v);
      expect(h).toBeGreaterThanOrEqual(0);
      expect(h).toBeLessThan(1);
      if (isFlickerWindow(u, v)) flicker++;
    }
    const share = flicker / n;
    expect(share).toBeGreaterThan(FLICKER_SUBSET_FRACTION / 3);
    expect(share).toBeLessThan(FLICKER_SUBSET_FRACTION * 3);
  });
});

interface GltfJson {
  materials: { name: string }[];
  meshes: { primitives: { material: number; attributes: Record<string, number> }[] }[];
  accessors: { bufferView: number; byteOffset?: number; count: number }[];
  bufferViews: { byteOffset?: number; byteStride?: number }[];
}

/** UVs of the `windows` primitives in the shipped (read-only) building models. */
describe("shipped windows UVs (read-only check)", () => {
  const dir = join(import.meta.dir, "..", "..", "..", "assets", "buildings");
  const files = readdirSync(dir).filter((f) => f.endsWith(".glb"));

  test("there are building models to inspect", () => {
    expect(files.length).toBeGreaterThan(0);
  });

  test("windows UVs lie in 0..1 and are constant per window quad", () => {
    for (const file of files) {
      const buf = readFileSync(join(dir, file));
      const jsonLen = buf.readUInt32LE(12);
      const json = JSON.parse(buf.subarray(20, 20 + jsonLen).toString("utf8")) as GltfJson;
      const bin = buf.subarray(20 + jsonLen + 8);
      for (const mesh of json.meshes) {
        for (const prim of mesh.primitives) {
          if (json.materials[prim.material]?.name !== "windows") continue;
          const accIndex = prim.attributes["TEXCOORD_0"];
          expect(accIndex).toBeDefined();
          if (accIndex === undefined) continue;
          const acc = json.accessors[accIndex];
          const view = acc ? json.bufferViews[acc.bufferView] : undefined;
          if (!acc || !view) throw new Error(`${file}: bad accessor`);
          const base = (view.byteOffset ?? 0) + (acc.byteOffset ?? 0);
          const stride = view.byteStride ?? 8;
          for (let i = 0; i < acc.count; i++) {
            const u = bin.readFloatLE(base + i * stride);
            const v = bin.readFloatLE(base + i * stride + 4);
            expect(u).toBeGreaterThanOrEqual(0);
            expect(u).toBeLessThanOrEqual(1);
            expect(v).toBeGreaterThanOrEqual(0);
            expect(v).toBeLessThanOrEqual(1);
            // four vertices per window quad share one UV
            const q = i - (i % 4);
            expect(u).toBe(bin.readFloatLE(base + q * stride));
          }
        }
      }
    }
  });
});
