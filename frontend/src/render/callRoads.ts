/**
 * Call_Roads: glowing emissive arcs from the selected building to every building whose
 * function is a known direct call target (excluding the selected function itself).
 * Roads exist only for the current selection. The arcs are thin tubes (not building
 * or prop substitutes) merged into a single draw call.
 */
import type { BufferGeometry, Object3D } from "three";
import { Color, Mesh, MeshBasicMaterial, QuadraticBezierCurve3, TubeGeometry, Vector3 } from "three";
import { mergeGeometries } from "three/addons/utils/BufferGeometryUtils.js";
import type { CallTarget } from "../api";
import type { BuildingAnchor } from "./instancing";

export const ROAD_RADIUS = 0.35;
export const ROAD_SEGMENTS = 36;

/**
 * Function indices that deserve a road: known direct call targets present in the
 * layout, distinct, excluding the selected function.
 */
export function callRoadTargets(
  selectedFuncIndex: number,
  targets: readonly CallTarget[],
  addrToFuncIndex: ReadonlyMap<string, number>,
  hasBuilding: (funcIndex: number) => boolean,
): number[] {
  const seen = new Set<number>();
  const out: number[] = [];
  for (const t of targets) {
    if (!t.isKnownFunction) continue;
    const idx = addrToFuncIndex.get(t.addr);
    if (idx === undefined || idx === selectedFuncIndex || seen.has(idx)) continue;
    if (!hasBuilding(idx)) continue;
    seen.add(idx);
    out.push(idx);
  }
  return out;
}

/** Control points of an arc between two roof anchors. */
export function arcControlPoints(a: BuildingAnchor, b: BuildingAnchor): [Vector3, Vector3, Vector3] {
  const start = new Vector3(a.x, a.topY, a.z);
  const end = new Vector3(b.x, b.topY, b.z);
  const dist = Math.hypot(b.x - a.x, b.z - a.z);
  const apexY = Math.max(a.topY, b.topY) + 6 + dist * 0.18;
  const mid = new Vector3((a.x + b.x) / 2, 0, (a.z + b.z) / 2);
  // Bezier midpoint y = 0.25*y0 + 0.5*yc + 0.25*y2, solved for the apex height.
  mid.y = 2 * apexY - 0.5 * (a.topY + b.topY);
  return [start, mid, end];
}

export class CallRoads {
  private mesh: Mesh | undefined;
  private readonly material = new MeshBasicMaterial({ color: new Color(2.4, 1.2, 0.3), fog: false });

  constructor(private readonly parent: Object3D) {}

  get active(): boolean {
    return this.mesh !== undefined;
  }

  /** Replaces any existing roads with arcs from `from` to each of `to`. */
  show(from: BuildingAnchor, to: readonly BuildingAnchor[]): void {
    this.clear();
    if (to.length === 0) return;
    const parts: BufferGeometry[] = to.map((target) => {
      const [p0, p1, p2] = arcControlPoints(from, target);
      return new TubeGeometry(new QuadraticBezierCurve3(p0, p1, p2), ROAD_SEGMENTS, ROAD_RADIUS, 6, false);
    });
    const merged = mergeGeometries(parts);
    for (const p of parts) p.dispose();
    const mesh = new Mesh(merged, this.material);
    mesh.name = "call-roads";
    mesh.frustumCulled = false;
    this.mesh = mesh;
    this.parent.add(mesh);
  }

  clear(): void {
    if (!this.mesh) return;
    this.parent.remove(this.mesh);
    this.mesh.geometry.dispose();
    this.mesh = undefined;
  }

  /** Slow glow pulse; HDR color so the bloom threshold picks the roads up. */
  update(timeSeconds: number): void {
    if (!this.mesh) return;
    const k = 1.0 + 0.3 * Math.sin(timeSeconds * 3.0);
    this.material.color.setRGB(2.4 * k, 1.2 * k, 0.3 * k);
  }
}
