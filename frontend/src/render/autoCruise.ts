/**
 * Auto-cruise: the car flies, wings flapping, along the avenue ring around the district that holds
 * the tallest building, looping forever. The ring follows the 6 m corridor around the district
 * (the rectangle grown by half the corridor width) and rises and dips gently between corners.
 */
import { CatmullRomCurve3, Vector3 } from "three";
import type { District } from "../api";
import type { CarState } from "./carDynamics";
import { approach } from "./carDynamics";

/** Half the width of the corridor around a district (m). */
export const CORRIDOR_HALF = 3;
export const CRUISE_SPEED = 24;

export interface Tallest {
  x: number;
  z: number;
  topY: number;
}

/** The tallest anchor, or `undefined` when there are none. */
export function findTallest(anchors: Iterable<Tallest>): Tallest | undefined {
  let best: Tallest | undefined;
  for (const a of anchors) if (!best || a.topY > best.topY) best = a;
  return best;
}

/** District containing the point, else the one whose center is nearest. */
export function districtAt(districts: readonly District[], x: number, z: number): District | undefined {
  let best: District | undefined;
  let bestDist = Infinity;
  for (const d of districts) {
    const { x: rx, z: rz, width, depth } = d.rect;
    if (x >= rx && x <= rx + width && z >= rz && z <= rz + depth) return d;
    const dist = Math.hypot(x - (rx + width / 2), z - (rz + depth / 2));
    if (dist < bestDist) {
      bestDist = dist;
      best = d;
    }
  }
  return best;
}

/** Cruising altitude for a skyline whose tallest building is `topY` meters high. */
export function cruiseAltitude(topY: number): number {
  return Math.min(Math.max(topY * 0.55, 14), 45);
}

/** Closed route around the district of the tallest building, or `undefined` without districts. */
export function cruiseRoute(districts: readonly District[], tallest: Tallest): CatmullRomCurve3 | undefined {
  const d = districtAt(districts, tallest.x, tallest.z);
  if (!d) return undefined;
  const x0 = d.rect.x - CORRIDOR_HALF;
  const x1 = d.rect.x + d.rect.width + CORRIDOR_HALF;
  const z0 = d.rect.z - CORRIDOR_HALF;
  const z1 = d.rect.z + d.rect.depth + CORRIDOR_HALF;
  const xm = (x0 + x1) / 2;
  const zm = (z0 + z1) / 2;
  const h = cruiseAltitude(tallest.topY);
  // Corners and edge midpoints, clockwise; heights alternate so the car swoops along the avenues.
  const ring: [number, number][] = [
    [x0, z0],
    [xm, z0],
    [x1, z0],
    [x1, zm],
    [x1, z1],
    [xm, z1],
    [x0, z1],
    [x0, zm],
  ];
  const points = ring.map(([x, z], i) => new Vector3(x, h * (i % 2 === 0 ? 0.85 : 1.2), z));
  return new CatmullRomCurve3(points, true, "centripetal");
}

const wrapAngle = (a: number): number => {
  let r = a;
  while (r > Math.PI) r -= 2 * Math.PI;
  while (r < -Math.PI) r += 2 * Math.PI;
  return r;
};

/** Moves a car along a closed route. */
export class CruiseDriver {
  readonly length: number;
  private u = 0;
  private readonly pos = new Vector3();
  private readonly tan = new Vector3();

  constructor(
    private readonly curve: CatmullRomCurve3,
    private readonly speed: number = CRUISE_SPEED,
  ) {
    this.length = curve.getLength();
  }

  get progress(): number {
    return this.u;
  }

  /** Joins the route at the point nearest to the car. */
  begin(car: Pick<CarState, "x" | "y" | "z">): void {
    const samples = 256;
    let bestU = 0;
    let bestD = Infinity;
    for (let i = 0; i < samples; i++) {
      const u = i / samples;
      this.curve.getPointAt(u, this.pos);
      const d = Math.hypot(this.pos.x - car.x, this.pos.z - car.z) + Math.abs(this.pos.y - car.y) * 0.25;
      if (d < bestD) {
        bestD = d;
        bestU = u;
      }
    }
    this.u = bestU;
  }

  /** Eases the car onto the route and along it. Mutates `s`. */
  step(s: CarState, dt: number): void {
    const h = Math.min(Math.max(dt, 0), 0.1);
    if (h === 0 || this.length === 0) return;
    // Look ahead so the car aims where it is going.
    this.u = (this.u + (this.speed * h) / this.length) % 1;
    this.curve.getPointAt(this.u, this.pos);
    this.curve.getTangentAt(this.u, this.tan);

    const px = s.x;
    const py = s.y;
    const pz = s.z;
    s.x = approach(s.x, this.pos.x, 2.4, h);
    s.y = approach(s.y, this.pos.y, 2.4, h);
    s.z = approach(s.z, this.pos.z, 2.4, h);
    s.vy = (s.y - py) / h;

    // forward = (-sin yaw, -cos yaw)  =>  yaw = atan2(-fx, -fz)
    const wantYaw = Math.atan2(-this.tan.x, -this.tan.z);
    const delta = wrapAngle(wantYaw - s.yaw);
    const yawBefore = s.yaw;
    s.yaw = wrapAngle(s.yaw + delta * (1 - Math.exp(-3 * h)));
    const yawRate = wrapAngle(s.yaw - yawBefore) / h;

    s.speed = approach(s.speed, Math.hypot(s.x - px, s.z - pz) / h, 4, h);
    s.roll = approach(s.roll, Math.min(Math.max(yawRate * 0.45, -0.6), 0.6), 4, h);
    s.pitch = approach(s.pitch, Math.min(Math.max(Math.atan2(s.vy, Math.max(s.speed, 8)), -0.4), 0.4), 4, h);
  }
}