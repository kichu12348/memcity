/**
 * Keeps the car on the streets: while it is below the roof of a building it cannot drive through
 * it. Circle-vs-box push-out in the XZ plane (buildings are axis-aligned in the layout) with a
 * scrape that sheds speed. Flying above the roofs is free. Built from the same footprint boxes
 * the picker uses.
 */
import type { CarState } from "./carDynamics";
import type { PickBox } from "./pickIndex";

/** Car radius for collisions (m): half of the folded body width plus a little. */
export const CAR_RADIUS = 1.5;
/** Fraction of speed kept after pushing against a wall. */
export const SCRAPE_KEEP = 0.6;
const CELL = 32;

interface Box {
  x0: number;
  x1: number;
  z0: number;
  z1: number;
  top: number;
}

const key = (cx: number, cz: number): number => (cx + 262_144) * 524_288 + (cz + 262_144);

export class BuildingCollider {
  private readonly cells = new Map<number, Box[]>();

  constructor(boxes: readonly PickBox[]) {
    for (const b of boxes) {
      const box: Box = { x0: b.cx + b.x0, x1: b.cx + b.x1, z0: b.cz + b.z0, z1: b.cz + b.z1, top: b.y1 };
      for (let cz = Math.floor(box.z0 / CELL); cz <= Math.floor(box.z1 / CELL); cz++) {
        for (let cx = Math.floor(box.x0 / CELL); cx <= Math.floor(box.x1 / CELL); cx++) {
          const k = key(cx, cz);
          const list = this.cells.get(k);
          if (list) list.push(box);
          else this.cells.set(k, [box]);
        }
      }
    }
  }

  /** Pushes `s` out of any building it overlaps. Returns true when it touched one. */
  resolve(s: CarState): boolean {
    let hit = false;
    const cx = Math.floor(s.x / CELL);
    const cz = Math.floor(s.z / CELL);
    for (let dz = -1; dz <= 1; dz++) {
      for (let dx = -1; dx <= 1; dx++) {
        for (const b of this.cells.get(key(cx + dx, cz + dz)) ?? []) {
          if (s.y > b.top + 0.3) continue;
          const nx = Math.min(Math.max(s.x, b.x0), b.x1);
          const nz = Math.min(Math.max(s.z, b.z0), b.z1);
          const ox = s.x - nx;
          const oz = s.z - nz;
          const d = Math.hypot(ox, oz);
          if (d >= CAR_RADIUS) continue;
          hit = true;
          if (d > 1e-6) {
            s.x = nx + (ox / d) * CAR_RADIUS;
            s.z = nz + (oz / d) * CAR_RADIUS;
          } else {
            // Center inside the box: leave through the nearest face.
            const gaps = [s.x - b.x0, b.x1 - s.x, s.z - b.z0, b.z1 - s.z];
            const m = Math.min(...gaps);
            if (m === gaps[0]) s.x = b.x0 - CAR_RADIUS;
            else if (m === gaps[1]) s.x = b.x1 + CAR_RADIUS;
            else if (m === gaps[2]) s.z = b.z0 - CAR_RADIUS;
            else s.z = b.z1 + CAR_RADIUS;
          }
        }
      }
    }
    if (hit) s.speed *= SCRAPE_KEEP;
    return hit;
  }
}