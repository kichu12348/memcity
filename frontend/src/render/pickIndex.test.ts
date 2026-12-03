import { describe, expect, test } from "bun:test";
import type { PickBox, Ray3 } from "./pickIndex";
import { PickIndex, intersectBox } from "./pickIndex";

function box(id: number, cx: number, cz: number, w: number, d: number, h: number, rotY = 0): PickBox {
  return { id, cx, cz, rotY, x0: -w / 2, x1: w / 2, z0: -d / 2, z1: d / 2, y0: 0, y1: h };
}

function ray(o: [number, number, number], to: [number, number, number]): Ray3 {
  const d = [to[0] - o[0], to[1] - o[1], to[2] - o[2]] as const;
  const len = Math.hypot(...d);
  return { ox: o[0], oy: o[1], oz: o[2], dx: d[0] / len, dy: d[1] / len, dz: d[2] / len };
}

describe("intersectBox", () => {
  test("hits the front face of an axis-aligned box", () => {
    const t = intersectBox(box(0, 0, 0, 4, 4, 10), ray([0, 5, 20], [0, 5, 0]));
    expect(t).toBeCloseTo(18, 5);
  });

  test("misses outside the footprint and above the roof", () => {
    expect(intersectBox(box(0, 0, 0, 4, 4, 10), ray([10, 5, 20], [10, 5, 0]))).toBeUndefined();
    expect(intersectBox(box(0, 0, 0, 4, 4, 10), ray([0, 12, 20], [0, 12, 0]))).toBeUndefined();
  });

  test("respects rotation about Y", () => {
    const long = box(0, 0, 0, 10, 2, 5, Math.PI / 2); // long axis now along world Z (or -Z)
    expect(intersectBox(long, ray([0, 2, 20], [0, 2, 0]))).toBeCloseTo(15, 5);
    expect(intersectBox(long, ray([20, 2, 0], [0, 2, 0]))).toBeCloseTo(19, 5);
  });
});

describe("PickIndex", () => {
  test("picks the nearest building along the ray", () => {
    const idx = new PickIndex([box(1, 0, 0, 6, 6, 20), box(2, 0, -40, 6, 6, 20)]);
    const hit = idx.pick(ray([0, 5, 60], [0, 5, -100]));
    expect(hit?.id).toBe(1);
    const far = idx.pick(ray([0, 5, -100], [0, 5, 60]));
    expect(far?.id).toBe(2);
  });

  test("a downward ray from the camera hits the building below the cursor", () => {
    const idx = new PickIndex([box(7, 100, 100, 8, 8, 30)]);
    const hit = idx.pick(ray([60, 80, 140], [100, 15, 100]));
    expect(hit?.id).toBe(7);
  });

  test("returns undefined for empty sky and ground", () => {
    const idx = new PickIndex([box(1, 0, 0, 6, 6, 20)]);
    expect(idx.pick(ray([0, 50, 100], [0, 80, 0]))).toBeUndefined();
    expect(idx.pick(ray([30, 50, 100], [30, 0, 0]))).toBeUndefined();
  });

  test("handles 20,000 buildings and many picks quickly", () => {
    const boxes: PickBox[] = [];
    for (let i = 0; i < 20000; i++) {
      boxes.push(box(i, (i % 200) * 14, Math.floor(i / 200) * 14, 8, 8, 10 + (i % 17)));
    }
    const idx = new PickIndex(boxes);
    expect(idx.size).toBe(20000);
    const start = performance.now();
    let hits = 0;
    for (let k = 0; k < 500; k++) {
      const x = (k * 37) % 2800;
      const z = (k * 53) % 1400;
      if (idx.pick(ray([x - 60, 120, z + 90], [x, 5, z]))) hits++;
    }
    const ms = performance.now() - start;
    expect(hits).toBeGreaterThan(0);
    // 500 picks must be far below one frame each (loose bound to avoid CI flakiness).
    expect(ms).toBeLessThan(1500);
  });
});
