import { describe, expect, test } from "bun:test";
import type { CarInput, CarState } from "./carDynamics";
import {
  AIRBORNE_Y,
  GROUND_Y,
  IDLE_INPUT,
  MAX_SPEED,
  forwardOf,
  isAirborne,
  isExerting,
  newCarState,
  stepCar,
  wingStateFor,
} from "./carDynamics";

const input = (patch: Partial<CarInput>): CarInput => ({ ...IDLE_INPUT, ...patch });

function run(s: CarState, i: CarInput, mode: "drive" | "fly", seconds: number): void {
  for (let t = 0; t < seconds; t += 1 / 60) stepCar(s, i, mode, 1 / 60);
}

describe("forward vector", () => {
  test("yaw 0 faces -Z, yaw pi/2 faces -X", () => {
    expect(forwardOf(0).z).toBeCloseTo(-1);
    expect(forwardOf(Math.PI / 2).x).toBeCloseTo(-1);
  });
});

describe("driving", () => {
  test("W accelerates forward and the car stays on the ground", () => {
    const s = newCarState(0, 0, 0);
    run(s, input({ throttle: 1 }), "drive", 2);
    expect(s.speed).toBeGreaterThan(20);
    expect(s.z).toBeLessThan(-10);
    expect(s.y).toBe(GROUND_Y);
    expect(s.speed).toBeLessThanOrEqual(MAX_SPEED);
  });

  test("S brakes and then reverses, more slowly than forward", () => {
    const s = newCarState(0, 0, 0);
    run(s, input({ throttle: -1 }), "drive", 4);
    expect(s.speed).toBeLessThan(0);
    expect(s.speed).toBeGreaterThanOrEqual(-12);
  });

  test("steering needs motion", () => {
    const parked = newCarState(0, 0, 0);
    run(parked, input({ steer: 1 }), "drive", 1);
    expect(parked.yaw).toBe(0);
  });

  test("A turns left, D turns right, and the car banks into the turn", () => {
    const left = newCarState(0, 0, 0);
    left.speed = 25;
    run(left, input({ steer: 1, throttle: 1 }), "drive", 1);
    expect(left.yaw).toBeGreaterThan(0.5);
    expect(left.roll).toBeGreaterThan(0.1); // right side up = leaning left

    const right = newCarState(0, 0, 0);
    right.speed = 25;
    run(right, input({ steer: -1, throttle: 1 }), "drive", 1);
    expect(right.yaw).toBeLessThan(-0.5);
    expect(right.roll).toBeLessThan(-0.1);
  });

  test("releasing the throttle slows the car down", () => {
    const s = newCarState(0, 0, 0);
    s.speed = 30;
    run(s, IDLE_INPUT, "drive", 3);
    expect(s.speed).toBeLessThan(5);
  });

  test("boost raises the top speed", () => {
    const a = newCarState(0, 0, 0);
    const b = newCarState(0, 0, 0);
    run(a, input({ throttle: 1 }), "drive", 6);
    run(b, input({ throttle: 1, boost: true }), "drive", 6);
    expect(b.speed).toBeGreaterThan(a.speed + 10);
  });
});

describe("flying", () => {
  test("ascend and descend", () => {
    const s = newCarState(0, 0, 0);
    run(s, input({ climb: 1 }), "fly", 2);
    expect(s.y).toBeGreaterThan(15);
    expect(isAirborne(s)).toBe(true);
    expect(s.pitch).toBeGreaterThan(0);
    const peak = s.y;
    run(s, input({ climb: -1 }), "fly", 2);
    expect(s.y).toBeLessThan(peak);
    run(s, input({ climb: -1 }), "fly", 6);
    expect(s.y).toBe(GROUND_Y);
  });

  test("the ceiling and the world bounds are respected", () => {
    const s = newCarState(0, 0, 0);
    const limits = { minX: -10, maxX: 10, minZ: -10, maxZ: 10, ceiling: 30 };
    for (let t = 0; t < 10; t += 1 / 60) stepCar(s, input({ climb: 1, throttle: 1 }), "fly", 1 / 60, limits);
    expect(s.y).toBeLessThanOrEqual(30);
    expect(s.z).toBeGreaterThanOrEqual(-10);
  });

  test("switching to drive sinks the car back to the street", () => {
    const s = newCarState(0, 0, 0);
    s.y = 40;
    run(s, IDLE_INPUT, "drive", 8);
    expect(s.y).toBe(GROUND_Y);
    expect(s.vy).toBe(0);
  });
});

describe("wing state", () => {
  const at = (y: number): Pick<CarState, "y"> => ({ y });
  test("folded on the ground when driving", () => {
    expect(wingStateFor("drive", at(GROUND_Y), false)).toBe("fold");
  });
  test("choosing Fly spreads the wings at once, even before lift-off", () => {
    expect(wingStateFor("fly", at(GROUND_Y), false, false)).toBe("flap");
    expect(wingStateFor("fly", at(AIRBORNE_Y + 1), false, false)).toBe("flap");
  });
  test("after landing in fly mode the wings fold, and ascending above street level flaps again", () => {
    expect(wingStateFor("fly", at(GROUND_Y), false, true)).toBe("fold");
    expect(wingStateFor("fly", at(AIRBORNE_Y + 1), false, true)).toBe("flap");
  });
  test("keeps flapping while landing in drive mode, folds once grounded", () => {
    expect(wingStateFor("drive", at(AIRBORNE_Y + 3), false)).toBe("flap");
    expect(wingStateFor("drive", at(GROUND_Y), false)).toBe("fold");
  });
  test("auto-cruise always flaps", () => {
    expect(wingStateFor("fly", at(GROUND_Y), true, true)).toBe("flap");
  });  test("climbing and boosting count as exertion", () => {
    expect(isExerting(input({ boost: true }), { vy: 0 })).toBe(true);
    expect(isExerting(input({ climb: 1 }), { vy: 0 })).toBe(true);
    expect(isExerting(IDLE_INPUT, { vy: 5 })).toBe(true);
    expect(isExerting(IDLE_INPUT, { vy: 0 })).toBe(false);
  });
});
