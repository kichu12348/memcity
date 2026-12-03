import { describe, expect, test } from "bun:test";
import { Scene } from "three";
import type { PropInstance } from "../api";
import { LAMP_LIGHT_COUNT, LampIndex, StreetLightPool, lampSpots } from "./streetLights";

const lamp = (x: number, z: number, rotY = 0): PropInstance => ({ name: "prop_streetlamp", pos: { x, y: 0, z }, rotY });

describe("lampSpots", () => {
  test("places the light at the lantern, 0.69 m along the arm", () => {
    const spots = lampSpots([lamp(10, 20, 0), lamp(10, 20, Math.PI / 2), { name: "prop_pumpkin", pos: { x: 0, y: 0, z: 0 }, rotY: 0 }], "prop_streetlamp", 3.8);
    expect(spots.length).toBe(2);
    expect(spots[0]?.x).toBeCloseTo(10.69);
    expect(spots[0]?.z).toBeCloseTo(20);
    expect(spots[0]?.y).toBeCloseTo(3.8 * 0.76);
    // Rotated a quarter turn, the arm points to -Z.
    expect(spots[1]?.x).toBeCloseTo(10);
    expect(spots[1]?.z).toBeCloseTo(20 - 0.69);
  });
});

describe("LampIndex", () => {
  const props: PropInstance[] = [];
  for (let i = 0; i < 200; i++) props.push(lamp(i * 18, 3), lamp(i * 18, 63, Math.PI));
  const index = new LampIndex(lampSpots(props, "prop_streetlamp", 3.8));

  test("returns the nearest lamps first, within the radius", () => {
    const near = index.nearest(900, 3, 4);
    expect(near.length).toBe(4);
    const spots = index.spots;
    const dist = (i: number): number => Math.hypot((spots[i]?.x ?? 0) - 900, (spots[i]?.z ?? 0) - 3);
    const d = near.map(dist);
    expect([...d].sort((a, b) => a - b)).toEqual(d);
    expect(d[0]).toBeLessThan(10);
    expect(index.nearest(900, 3, 500, 30).every((i) => dist(i) <= 30 + 1)).toBe(true);
    expect(index.nearest(-5000, -5000, 8)).toEqual([]);
  });

  test("matches a brute-force search", () => {
    const spots = index.spots;
    for (const [x, z] of [[100, 10], [1234, 40], [3000, 3]] as const) {
      const brute = spots
        .map((s, i) => ({ i, d: (s.x - x) ** 2 + (s.z - z) ** 2 }))
        .filter((e) => e.d <= 80 * 80)
        .sort((a, b) => a.d - b.d || a.i - b.i)
        .slice(0, 8)
        .map((e) => e.i);
      expect(index.nearest(x, z, 8)).toEqual(brute);
    }
  });
});

describe("StreetLightPool", () => {
  const props: PropInstance[] = [];
  for (let i = 0; i < 300; i++) props.push(lamp(i * 18, 3));
  const make = (): { pool: StreetLightPool; scene: Scene } => {
    const scene = new Scene();
    return { pool: new StreetLightPool(scene, new LampIndex(lampSpots(props, "prop_streetlamp", 3.8))), scene };
  };

  test("uses 6 to 8 lights and puts them on the nearest lamps", () => {
    const { pool, scene } = make();
    expect(pool.lights.length).toBe(LAMP_LIGHT_COUNT);
    expect(LAMP_LIGHT_COUNT).toBeGreaterThanOrEqual(6);
    expect(LAMP_LIGHT_COUNT).toBeLessThanOrEqual(8);
    expect(scene.children.length).toBe(LAMP_LIGHT_COUNT);
    pool.update(900, 3);
    const lit = pool.lights.filter((l) => l.intensity > 0);
    expect(lit.length).toBe(LAMP_LIGHT_COUNT);
    for (const l of lit) expect(Math.abs(l.position.x - 900)).toBeLessThan(80);
  });

  test("lights follow the focus and lamps that stay in range keep their light", () => {
    const { pool } = make();
    pool.update(900, 3);
    const before = [...pool.lit];
    pool.update(918, 3); // one lamp further along
    const after = [...pool.lit];
    const same = before.filter((lamp, slot) => lamp !== undefined && after[slot] === lamp).length;
    expect(same).toBeGreaterThanOrEqual(LAMP_LIGHT_COUNT - 2);
    pool.update(3000, 3);
    expect(pool.lights.some((l) => Math.abs(l.position.x - 3000) < 80 && l.intensity > 0)).toBe(true);
  });

  test("lights far from every lamp go dark instead of disappearing", () => {
    const { pool } = make();
    pool.update(900, 3);
    pool.update(900, 5000);
    expect(pool.lights.length).toBe(LAMP_LIGHT_COUNT);
    expect(pool.lights.every((l) => l.intensity === 0)).toBe(true);
  });

  test("Quality Off hides every light", () => {
    const { pool } = make();
    pool.update(900, 3);
    const before = [...pool.lit];
    pool.setEnabled(false);
    expect(pool.lights.every((l) => !l.visible)).toBe(true);
    pool.update(2000, 3);
    expect([...pool.lit]).toEqual(before);
    pool.setEnabled(true);
    expect(pool.lights.every((l) => l.visible)).toBe(true);
    pool.update(2000, 3);
    expect(pool.lights.some((l) => Math.abs(l.position.x - 2000) < 80 && l.intensity > 0)).toBe(true);
  });
});