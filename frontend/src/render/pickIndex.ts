/**
 * Spatial index for picking. Ray picking runs against the *layout data* (oriented
 * footprint boxes in a uniform XZ grid) instead of raycasting InstancedMesh geometry,
 * so a pick costs O(cells crossed by the ray), independent of the number of buildings.
 */

/** Oriented box of one building (or whole stack): footprint in local XZ, vertical extent in Y. */
export interface PickBox {
  /** Selection id: the function index. */
  id: number;
  /** World X of the footprint center (instance origin). */
  cx: number;
  /** World Z of the footprint center (instance origin). */
  cz: number;
  /** Rotation about Y (three.js `makeRotationY` convention). */
  rotY: number;
  /** Local footprint extents relative to the instance origin. */
  x0: number;
  x1: number;
  z0: number;
  z1: number;
  /** World Y extent. */
  y0: number;
  y1: number;
}

export interface Ray3 {
  ox: number;
  oy: number;
  oz: number;
  dx: number;
  dy: number;
  dz: number;
}

export interface PickHit {
  id: number;
  distance: number;
}

/** Slab test of a ray against an oriented box. Returns the entry distance or `undefined`. */
export function intersectBox(box: PickBox, ray: Ray3, maxDistance: number = Infinity): number | undefined {
  const c = Math.cos(box.rotY);
  const s = Math.sin(box.rotY);
  // world -> local (inverse of makeRotationY): lx = wx*c - wz*s ; lz = wx*s + wz*c
  const px = ray.ox - box.cx;
  const pz = ray.oz - box.cz;
  const lox = px * c - pz * s;
  const loz = px * s + pz * c;
  const ldx = ray.dx * c - ray.dz * s;
  const ldz = ray.dx * s + ray.dz * c;

  let tMin = 0;
  let tMax = maxDistance;

  const axes: [number, number, number, number][] = [
    [lox, ldx, box.x0, box.x1],
    [ray.oy, ray.dy, box.y0, box.y1],
    [loz, ldz, box.z0, box.z1],
  ];
  for (const [o, d, lo, hi] of axes) {
    if (Math.abs(d) < 1e-12) {
      if (o < lo || o > hi) return undefined;
      continue;
    }
    let t0 = (lo - o) / d;
    let t1 = (hi - o) / d;
    if (t0 > t1) [t0, t1] = [t1, t0];
    if (t0 > tMin) tMin = t0;
    if (t1 < tMax) tMax = t1;
    if (tMin > tMax) return undefined;
  }
  return tMin;
}

export class PickIndex {
  private readonly cell: number;
  private readonly cells = new Map<number, number[]>();
  private readonly boxes: PickBox[];
  private stamp = 0;
  private readonly seen: Uint32Array;
  private readonly maxY: number;

  constructor(boxes: readonly PickBox[], cellSize: number = 32) {
    this.cell = cellSize;
    this.boxes = [...boxes];
    this.seen = new Uint32Array(this.boxes.length);
    this.maxY = this.boxes.reduce((m, b) => Math.max(m, b.y1), 0);
    this.boxes.forEach((box, i) => {
      const { minX, maxX, minZ, maxZ } = worldFootprintAabb(box);
      const cx0 = Math.floor(minX / cellSize);
      const cx1 = Math.floor(maxX / cellSize);
      const cz0 = Math.floor(minZ / cellSize);
      const cz1 = Math.floor(maxZ / cellSize);
      for (let gx = cx0; gx <= cx1; gx++) {
        for (let gz = cz0; gz <= cz1; gz++) {
          const key = this.key(gx, gz);
          const list = this.cells.get(key);
          if (list) list.push(i);
          else this.cells.set(key, [i]);
        }
      }
    });
  }

  get size(): number {
    return this.boxes.length;
  }

  private key(gx: number, gz: number): number {
    // Cantor-free packing: grids are small enough for 2^16 offsets.
    return (gx + 32768) * 65536 + (gz + 32768);
  }

  /** Nearest hit along the ray within `maxDistance`, or `undefined`. */
  pick(ray: Ray3, maxDistance: number = 4000): PickHit | undefined {
    this.stamp = (this.stamp + 1) >>> 0;
    if (this.stamp === 0) {
      this.seen.fill(0);
      this.stamp = 1;
    }
    let best: PickHit | undefined;

    // 2D DDA over the XZ projection of the ray (Amanatides & Woo).
    let gx = Math.floor(ray.ox / this.cell);
    let gz = Math.floor(ray.oz / this.cell);
    const stepX = ray.dx > 0 ? 1 : -1;
    const stepZ = ray.dz > 0 ? 1 : -1;
    const tDeltaX = Math.abs(ray.dx) < 1e-12 ? Infinity : this.cell / Math.abs(ray.dx);
    const tDeltaZ = Math.abs(ray.dz) < 1e-12 ? Infinity : this.cell / Math.abs(ray.dz);
    const nextX = (stepX > 0 ? gx + 1 : gx) * this.cell;
    const nextZ = (stepZ > 0 ? gz + 1 : gz) * this.cell;
    let tMaxX = Math.abs(ray.dx) < 1e-12 ? Infinity : (nextX - ray.ox) / ray.dx;
    let tMaxZ = Math.abs(ray.dz) < 1e-12 ? Infinity : (nextZ - ray.oz) / ray.dz;
    const horizontal = Math.hypot(ray.dx, ray.dz);
    // A ray with a steep dive reaches the ground quickly; bound traversal by distance.
    let limit = horizontal < 1e-9 ? 0 : maxDistance;
    if (ray.dy < 0) limit = Math.min(limit, -ray.oy / ray.dy);
    else if (ray.oy > this.maxY) return undefined;

    for (let iter = 0; iter < 4096; iter++) {
      const list = this.cells.get(this.key(gx, gz));
      if (list) {
        for (const i of list) {
          if (this.seen[i] === this.stamp) continue;
          this.seen[i] = this.stamp;
          const box = this.boxes[i];
          if (!box) continue;
          const d = intersectBox(box, ray, maxDistance);
          if (d !== undefined && (best === undefined || d < best.distance)) {
            best = { id: box.id, distance: d };
          }
        }
      }
      // Once the nearest hit is behind the start of the next cell, nothing can beat it.
      const tNext = Math.min(tMaxX, tMaxZ);
      if (best !== undefined && best.distance <= tNext) break;
      if (tNext > limit || !Number.isFinite(tNext)) break;
      if (tMaxX < tMaxZ) {
        gx += stepX;
        tMaxX += tDeltaX;
      } else {
        gz += stepZ;
        tMaxZ += tDeltaZ;
      }
    }
    return best;
  }
}

export function worldFootprintAabb(box: PickBox): { minX: number; maxX: number; minZ: number; maxZ: number } {
  const c = Math.cos(box.rotY);
  const s = Math.sin(box.rotY);
  let minX = Infinity;
  let maxX = -Infinity;
  let minZ = Infinity;
  let maxZ = -Infinity;
  for (const lx of [box.x0, box.x1]) {
    for (const lz of [box.z0, box.z1]) {
      // local -> world (makeRotationY): wx = lx*c + lz*s ; wz = -lx*s + lz*c
      const wx = box.cx + lx * c + lz * s;
      const wz = box.cz - lx * s + lz * c;
      minX = Math.min(minX, wx);
      maxX = Math.max(maxX, wx);
      minZ = Math.min(minZ, wz);
      maxZ = Math.max(maxZ, wz);
    }
  }
  return { minX, maxX, minZ, maxZ };
}
