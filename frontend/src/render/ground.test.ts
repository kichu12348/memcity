import { describe, expect, test } from "bun:test";
import type { District } from "../api";
import { AVENUE_COLOR, DISTRICT_LIFT, GROUND_MARGIN, buildGroundGeometry, groundQuads } from "./ground";

const districts: District[] = [
  {
    sectionIndex: 0,
    rect: { x: 0, z: 0, width: 40, depth: 30 },
    label: ".text",
    sectionType: "code",
    tint: [0.2, 0.4, 0.8],
    special: true,
  },
  {
    sectionIndex: 1,
    rect: { x: 52, z: 0, width: 20, depth: 20 },
    label: ".rdata",
    sectionType: "rodata",
    tint: [0.8, 0.4, 0.2],
    special: false,
  },
];
const bounds = { minX: 0, maxX: 72, minZ: 0, maxZ: 30 };

describe("ground", () => {
  test("one avenue slab around the city plus one quad per district", () => {
    const quads = groundQuads(districts, bounds);
    expect(quads.length).toBe(3);
    const slab = quads[0];
    expect(slab?.x0).toBe(-GROUND_MARGIN);
    expect(slab?.x1).toBe(72 + GROUND_MARGIN);
    expect(slab?.color).toEqual(AVENUE_COLOR);
    expect(quads[1]?.y).toBe(DISTRICT_LIFT);
    expect(quads[1]?.x1).toBe(40);
  });

  test("geometry is one draw call of 6 vertices per quad, facing up", () => {
    const g = buildGroundGeometry(groundQuads(districts, bounds));
    expect(g.getAttribute("position").count).toBe(18);
    const normal = g.getAttribute("normal");
    expect(normal.getY(0)).toBe(1);
    // Counter-clockwise seen from +Y: cross product of the first triangle points up.
    const p = g.getAttribute("position");
    const ax = p.getX(1) - p.getX(0);
    const az = p.getZ(1) - p.getZ(0);
    const bx = p.getX(2) - p.getX(0);
    const bz = p.getZ(2) - p.getZ(0);
    expect(az * bx - ax * bz).toBeGreaterThan(0);
  });
});
