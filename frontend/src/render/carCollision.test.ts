import { describe, expect, test } from "bun:test";
import { CAR_RADIUS, BuildingCollider } from "./carCollision";
import { newCarState } from "./carDynamics";
import type { PickBox } from "./pickIndex";

const box = (cx: number, cz: number, h = 20): PickBox => ({
  id: 1,
  cx,
  cz,
  rotY: 0,
  x0: -3,
  x1: 3,
  z0: -3,
  z1: 3,
  y0: 0,
  y1: h,
});

describe("BuildingCollider", () => {
  const c = new BuildingCollider([box(0, 0), box(100, 0, 5)]);

  test("pushes the car out of a building and scrapes off speed", () => {
    const s = newCarState(-3.5, 0, 0);
    s.speed = 20;
    expect(c.resolve(s)).toBe(true);
    expect(s.x).toBeCloseTo(-3 - CAR_RADIUS, 5);
    expect(s.speed).toBeLessThan(20);
  });

  test("open street is free", () => {
    const s = newCarState(-10, 0, 0);
    s.speed = 20;
    expect(c.resolve(s)).toBe(false);
    expect([s.x, s.speed]).toEqual([-10, 20]);
  });

  test("a car whose center ended up inside leaves through the nearest face", () => {
    const s = newCarState(2.5, 0, 0);
    expect(c.resolve(s)).toBe(true);
    expect(s.x).toBeCloseTo(3 + CAR_RADIUS, 5);
  });

  test("flying above the roof is free, below it is not", () => {
    const high = newCarState(0, 0, 0);
    high.y = 25;
    expect(c.resolve(high)).toBe(false);
    const low = newCarState(0, 0, 0);
    low.y = 10;
    expect(c.resolve(low)).toBe(true);
    const lowRoof = newCarState(100, 0, 0);
    lowRoof.y = 6;
    expect(c.resolve(lowRoof)).toBe(false); // above the 5 m roof
  });
});