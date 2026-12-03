/**
 * City ground: one flat, vertex-colored surface (a single draw call) made of
 * a large dark "avenue" slab and one tinted quad per District rectangle.
 *
 * This is terrain only. It is never a stand-in for a building or prop: all
 * buildings and props are drawn exclusively from the loaded `.glb` models.
 */
import { BufferGeometry, Float32BufferAttribute, Mesh, MeshStandardMaterial } from "three";
import type { District, RoadTile } from "../api";
import type { Bounds } from "./bounds";
import { applyRoadShader, buildRoadMask, createRoadTexture } from "./groundRoads";

/** Extra ground around the outermost districts so the city does not float in the void. */
export const GROUND_MARGIN = 160;
/** Avenue / outer ground color (linear RGB). */
export const AVENUE_COLOR: readonly [number, number, number] = [0.006, 0.008, 0.014];
/** District ground = tint scaled by this factor so districts stay moody but readable. */
export const DISTRICT_TINT_SCALE = 0.028;
/** Wet asphalt: low enough roughness that lamp and headlight pools show up on the ground. */
export const GROUND_ROUGHNESS = 0.6;
/** District quads sit slightly above the avenue slab to avoid z-fighting. */
export const DISTRICT_LIFT = 0.03;

export interface GroundQuad {
  x0: number;
  z0: number;
  x1: number;
  z1: number;
  y: number;
  color: readonly [number, number, number];
}

/** Quads (avenue slab first, then districts in layout order). Pure, for tests. */
export function groundQuads(districts: readonly District[], bounds: Bounds): GroundQuad[] {
  const quads: GroundQuad[] = [
    {
      x0: bounds.minX - GROUND_MARGIN,
      z0: bounds.minZ - GROUND_MARGIN,
      x1: bounds.maxX + GROUND_MARGIN,
      z1: bounds.maxZ + GROUND_MARGIN,
      y: 0,
      color: AVENUE_COLOR,
    },
  ];
  for (const d of districts) {
    quads.push({
      x0: d.rect.x,
      z0: d.rect.z,
      x1: d.rect.x + d.rect.width,
      z1: d.rect.z + d.rect.depth,
      y: DISTRICT_LIFT,
      color: [
        d.tint[0] * DISTRICT_TINT_SCALE,
        d.tint[1] * DISTRICT_TINT_SCALE,
        d.tint[2] * DISTRICT_TINT_SCALE,
      ],
    });
  }
  return quads;
}

export function buildGroundGeometry(quads: readonly GroundQuad[]): BufferGeometry {
  const positions: number[] = [];
  const normals: number[] = [];
  const colors: number[] = [];
  for (const q of quads) {
    // Counter-clockwise seen from +Y so the up-facing side is the front face.
    const corners: [number, number][] = [
      [q.x0, q.z0],
      [q.x0, q.z1],
      [q.x1, q.z1],
      [q.x1, q.z0],
    ];
    const order = [0, 1, 2, 0, 2, 3];
    for (const i of order) {
      const c = corners[i];
      if (!c) continue;
      positions.push(c[0], q.y, c[1]);
      normals.push(0, 1, 0);
      colors.push(q.color[0], q.color[1], q.color[2]);
    }
  }
  const geometry = new BufferGeometry();
  geometry.setAttribute("position", new Float32BufferAttribute(positions, 3));
  geometry.setAttribute("normal", new Float32BufferAttribute(normals, 3));
  geometry.setAttribute("color", new Float32BufferAttribute(colors, 3));
  geometry.computeBoundingSphere();
  return geometry;
}

/** The ground: terrain quads with the road network painted into the material (see groundRoads.ts). */
export function createGround(districts: readonly District[], bounds: Bounds, roads: readonly RoadTile[] = []): Mesh {
  const geometry = buildGroundGeometry(groundQuads(districts, bounds));
  const material = new MeshStandardMaterial({ vertexColors: true, roughness: GROUND_ROUGHNESS, metalness: 0 });
  if (roads.length > 0) {
    const mask = buildRoadMask(roads);
    applyRoadShader(material, createRoadTexture(mask), mask);
  }
  const mesh = new Mesh(geometry, material);
  mesh.name = "ground";
  mesh.receiveShadow = true;
  return mesh;
}
