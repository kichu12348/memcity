/** Where the default camera looks and where the car starts. Pure helpers. */
import type { RoadTile } from "../api";
import type { Tallest } from "./autoCruise";

export interface SpawnPoint {
  x: number;
  z: number;
  yaw: number;
}

function median(values: number[]): number {
  const s = [...values].sort((a, b) => a - b);
  const mid = s.length >> 1;
  const hi = s[mid] ?? 0;
  return s.length % 2 === 1 ? hi : ((s[mid - 1] ?? hi) + hi) / 2;
}

/**
 * The downtown: the median position of the tallest 2% of buildings (at least 5), with their median
 * height. Outlier towers at the edge of the city do not drag the default view away from the skyline.
 */
export function downtown(anchors: Iterable<Tallest>): Tallest | undefined {
  const all = [...anchors].sort((a, b) => b.topY - a.topY);
  if (all.length === 0) return undefined;
  const top = all.slice(0, Math.min(all.length, Math.max(5, Math.ceil(all.length * 0.02))));
  return { x: median(top.map((a) => a.x)), z: median(top.map((a) => a.z)), topY: median(top.map((a) => a.topY)) };
}

/**
 * Start of the car: the straight road tile nearest to `near`, facing along the road. Without any
 * road, just south of the city.
 */
export function pickSpawn(
  roads: readonly RoadTile[],
  near: { x: number; z: number },
  fallback: { x: number; z: number },
): SpawnPoint {
  let best: RoadTile | undefined;
  let bestD = Infinity;
  for (const r of roads) {
    if (r.kind !== "straight") continue;
    const d = (r.pos.x - near.x) ** 2 + (r.pos.z - near.z) ** 2;
    if (d < bestD) {
      bestD = d;
      best = r;
    }
  }
  if (!best) return { x: fallback.x, z: fallback.z, yaw: 0 };
  // rotY 0 runs along X (face +X: yaw -pi/2); a quarter turn runs along Z (face +Z: yaw pi).
  const alongZ = Math.abs(best.rotY) > 0.1;
  return { x: best.pos.x, z: best.pos.z, yaw: alongZ ? Math.PI : -Math.PI / 2 };
}