import { describe, expect, test } from "bun:test";
import type { RoadTile } from "../api";
import { forwardOf } from "./carDynamics";
import { downtown, pickSpawn } from "./spawn";

const tile = (x: number, z: number, kind: RoadTile["kind"], rotY: number): RoadTile => ({ kind, pos: { x, y: 0, z }, rotY });

describe("downtown", () => {
  test("is the median of the tallest buildings, not an outlier", () => {
    const anchors = Array.from({ length: 200 }, (_, i) => ({ x: 500 + (i % 7), z: 500 + (i % 5), topY: 10 + i * 0.1 }));
    anchors.push({ x: 10, z: 9000, topY: 500 }); // lone tower far away
    const d = downtown(anchors);
    expect(d).toBeDefined();
    expect(d?.x).toBeGreaterThan(400);
    expect(d?.z).toBeLessThan(600);
  });
  test("no buildings, no downtown", () => {
    expect(downtown([])).toBeUndefined();
  });
});

describe("spawn", () => {
  const roads = [
    tile(3, 3, "cross", 0),
    tile(9, 3, "straight", 0),
    tile(3, 100, "straight", Math.PI / 2),
  ];
  test("picks the nearest straight tile and faces along it", () => {
    const along = pickSpawn(roads, { x: 12, z: 0 }, { x: 0, z: 0 });
    expect(along).toEqual({ x: 9, z: 3, yaw: -Math.PI / 2 });
    expect(forwardOf(along.yaw).x).toBeCloseTo(1);
    const z = pickSpawn(roads, { x: 3, z: 90 }, { x: 0, z: 0 });
    expect(z.z).toBe(100);
    expect(forwardOf(z.yaw).z).toBeCloseTo(1);
  });
  test("without roads it falls back", () => {
    expect(pickSpawn([], { x: 1, z: 1 }, { x: 5, z: 6 })).toEqual({ x: 5, z: 6, yaw: 0 });
  });
});