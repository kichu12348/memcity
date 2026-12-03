import type { District } from "../api";

/** Axis-aligned XZ bounds of the city in meters. */
export interface Bounds {
  minX: number;
  maxX: number;
  minZ: number;
  maxZ: number;
}

export function boundsWidth(b: Bounds): number {
  return b.maxX - b.minX;
}

export function boundsDepth(b: Bounds): number {
  return b.maxZ - b.minZ;
}

export function boundsCenter(b: Bounds): { x: number; z: number } {
  return { x: (b.minX + b.maxX) / 2, z: (b.minZ + b.maxZ) / 2 };
}

/** Largest horizontal extent. */
export function boundsExtent(b: Bounds): number {
  return Math.max(boundsWidth(b), boundsDepth(b));
}

/** Bounds of all district rectangles; a 100 m square at the origin when there are none. */
export function districtBounds(districts: readonly District[]): Bounds {
  if (districts.length === 0) return { minX: -50, maxX: 50, minZ: -50, maxZ: 50 };
  let minX = Infinity;
  let maxX = -Infinity;
  let minZ = Infinity;
  let maxZ = -Infinity;
  for (const d of districts) {
    minX = Math.min(minX, d.rect.x);
    maxX = Math.max(maxX, d.rect.x + d.rect.width);
    minZ = Math.min(minZ, d.rect.z);
    maxZ = Math.max(maxZ, d.rect.z + d.rect.depth);
  }
  return { minX, maxX, minZ, maxZ };
}
