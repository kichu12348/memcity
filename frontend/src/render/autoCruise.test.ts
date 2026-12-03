import { describe, expect, test } from "bun:test";
import type { District } from "../api";
import { CORRIDOR_HALF, CruiseDriver, cruiseAltitude, cruiseRoute, districtAt, findTallest } from "./autoCruise";
import { forwardOf, newCarState } from "./carDynamics";

const district = (x: number, z: number, width: number, depth: number): District => ({
  sectionIndex: 0,
  rect: { x, z, width, depth },
  label: ".text",
  sectionType: "code",
  tint: [1, 1, 1],
  special: false,
});

describe("route", () => {
  const districts = [district(0, 0, 100, 100), district(106, 0, 200, 100)];

  test("finds the tallest anchor and its district", () => {
    const t = findTallest([
      { x: 10, z: 10, topY: 20 },
      { x: 150, z: 40, topY: 80 },
      { x: 12, z: 90, topY: 30 },
    ]);
    expect(t?.topY).toBe(80);
    expect(findTallest([])).toBeUndefined();
    expect(districtAt(districts, 150, 40)).toBe(districts[1]);
    expect(districtAt(districts, 500, 40)).toBe(districts[1]);
  });

  test("the ring runs through the corridors around the tallest district", () => {
    const route = cruiseRoute(districts, { x: 150, z: 40, topY: 60 });
    expect(route).toBeDefined();
    if (!route) return;
    expect(route.closed).toBe(true);
    const pts = route.getSpacedPoints(200);
    const xs = pts.map((p) => p.x);
    const zs = pts.map((p) => p.z);
    // Stays near the corridor rectangle (within a corner overshoot).
    expect(Math.min(...xs)).toBeGreaterThan(106 - CORRIDOR_HALF - 30);
    expect(Math.max(...xs)).toBeLessThan(306 + CORRIDOR_HALF + 30);
    expect(Math.min(...zs)).toBeGreaterThan(-CORRIDOR_HALF - 30);
    expect(Math.max(...zs)).toBeLessThan(100 + CORRIDOR_HALF + 30);
    const alt = cruiseAltitude(60);
    expect(Math.min(...pts.map((p) => p.y))).toBeGreaterThan(alt * 0.6);
    expect(Math.max(...pts.map((p) => p.y))).toBeLessThan(alt * 1.5);
  });

  test("no districts, no route", () => {
    expect(cruiseRoute([], { x: 0, z: 0, topY: 10 })).toBeUndefined();
  });

  test("altitude is clamped", () => {
    expect(cruiseAltitude(5)).toBe(14);
    expect(cruiseAltitude(1000)).toBe(45);
  });
});

describe("driver", () => {
  const route = cruiseRoute([district(0, 0, 100, 100)], { x: 50, z: 50, topY: 40 });

  test("joins the loop, follows it and heads along the tangent", () => {
    expect(route).toBeDefined();
    if (!route) return;
    const driver = new CruiseDriver(route, 24);
    const car = newCarState(50, 0, 0);
    driver.begin(car);
    let travelled = 0;
    let lastX = car.x;
    let lastZ = car.z;
    for (let t = 0; t < 30; t += 1 / 60) {
      driver.step(car, 1 / 60);
      travelled += Math.hypot(car.x - lastX, car.z - lastZ);
      lastX = car.x;
      lastZ = car.z;
    }
    expect(travelled).toBeGreaterThan(24 * 30 * 0.7);
    // Airborne at cruising altitude and flying forward along its heading.
    expect(car.y).toBeGreaterThan(14);
    const f = forwardOf(car.yaw);
    const step = { x: car.x, z: car.z };
    driver.step(car, 1 / 60);
    expect((car.x - step.x) * f.x + (car.z - step.z) * f.z).toBeGreaterThan(0);
  });

  test("loops: progress wraps and the car stays near the route", () => {
    if (!route) return;
    const driver = new CruiseDriver(route, 60);
    const car = newCarState(-3, 0, 0);
    driver.begin(car);
    let wrapped = false;
    let last = driver.progress;
    for (let t = 0; t < 120; t += 1 / 60) {
      driver.step(car, 1 / 60);
      if (driver.progress < last) wrapped = true;
      last = driver.progress;
    }
    expect(wrapped).toBe(true);
    expect(car.x).toBeGreaterThan(-60);
    expect(car.x).toBeLessThan(160);
  });
});