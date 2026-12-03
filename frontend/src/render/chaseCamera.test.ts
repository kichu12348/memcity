import { describe, expect, test } from "bun:test";
import { Vector3 } from "three";
import { forwardOf, newCarState } from "./carDynamics";
import { CHASE_DISTANCE, chasePosition } from "./chaseCamera";

describe("chase camera placement", () => {
  test("sits behind and above the car, whatever its heading", () => {
    for (const yaw of [0, 1, -2, Math.PI]) {
      const car = newCarState(100, 50, yaw);
      const cam = chasePosition(car, { yaw: 0, pitch: 0 }, new Vector3());
      const f = forwardOf(yaw);
      const dx = cam.x - car.x;
      const dz = cam.z - car.z;
      // Behind: opposite to forward.
      expect(dx * f.x + dz * f.z).toBeLessThan(-CHASE_DISTANCE * 0.8);
      // Above, but not looking straight down.
      expect(cam.y - car.y).toBeGreaterThan(2);
      expect(cam.y - car.y).toBeLessThan(CHASE_DISTANCE * 0.6);
    }
  });

  test("dragging swings the camera around the car", () => {
    const car = newCarState(0, 0, 0);
    const behind = chasePosition(car, { yaw: 0, pitch: 0 }, new Vector3());
    const side = chasePosition(car, { yaw: Math.PI / 2, pitch: 0 }, new Vector3());
    expect(behind.z).toBeGreaterThan(10);
    expect(Math.abs(side.x)).toBeGreaterThan(10);
    const high = chasePosition(car, { yaw: 0, pitch: 0.6 }, new Vector3());
    expect(high.y).toBeGreaterThan(behind.y);
  });

  test("backs off a little at speed", () => {
    const slow = newCarState(0, 0, 0);
    const fast = { ...slow, speed: 40 };
    const a = chasePosition(slow, { yaw: 0, pitch: 0 }, new Vector3());
    const b = chasePosition(fast, { yaw: 0, pitch: 0 }, new Vector3());
    expect(b.z).toBeGreaterThan(a.z);
  });
});