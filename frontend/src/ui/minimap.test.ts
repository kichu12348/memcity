import { describe, expect, test } from "bun:test";
import { createMinimapTransform } from "./minimap";

describe("minimap transform", () => {
  const bounds = { minX: -100, maxX: 300, minZ: 0, maxZ: 200 };

  test("fits the bounds uniformly inside the canvas", () => {
    const t = createMinimapTransform(bounds, 220, 220, 10);
    const a = t.worldToMap(bounds.minX, bounds.minZ);
    const b = t.worldToMap(bounds.maxX, bounds.maxZ);
    expect(a.px).toBeCloseTo(10, 6);
    expect(b.px).toBeCloseTo(210, 6);
    expect(b.py - a.py).toBeCloseTo(100, 6); // 200 m deep at 0.5 px/m
    // vertically centered
    expect((a.py + b.py) / 2).toBeCloseTo(110, 6);
  });

  test("mapToWorld inverts worldToMap", () => {
    const t = createMinimapTransform(bounds, 220, 220);
    for (const [x, z] of [
      [0, 0],
      [250, 150],
      [-80, 190],
    ] as const) {
      const p = t.worldToMap(x, z);
      const w = t.mapToWorld(p.px, p.py);
      expect(w.x).toBeCloseTo(x, 6);
      expect(w.z).toBeCloseTo(z, 6);
    }
  });
});
