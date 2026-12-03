/**
 * Roads, drawn into the ground texture.
 *
 * The layout places 6 m road tiles on a lattice. They become a tiny one-byte-per-tile mask
 * (1 = road along X, 2 = along Z, 3 = intersection) that the ground material samples. The ground
 * fragment shader paints, per pixel, from that mask: asphalt, a raised sidewalk and curb wherever
 * the next tile is not road, rounded corner blocks at junctions, dashed center lines on streets
 * and a solid double line down the seam of 12 m arterials. No geometry is created: a city of
 * 20,000 road tiles costs one small texture.
 */
import type { Material } from "three";
import { DataTexture, NearestFilter, RedFormat, UnsignedByteType, Vector4 } from "three";
import type { RoadTile } from "../api";

/** Side of a road tile in meters (the layout's road lattice). */
export const TILE = 6;
/** Mask values. */
export const ALONG_X = 1;
export const ALONG_Z = 2;
export const CROSS = 3;

export interface RoadMask {
  data: Uint8Array;
  /** Tiles across / down. */
  width: number;
  height: number;
  /** Lattice index of the first column / row (tile ix covers x in [ix * 6, ix * 6 + 6)). */
  originX: number;
  originZ: number;
}

/** Mask value of a layout tile. */
export function maskValue(t: Pick<RoadTile, "kind" | "rotY">): number {
  if (t.kind === "cross") return CROSS;
  return Math.abs(t.rotY) > 0.1 ? ALONG_Z : ALONG_X;
}

/** One byte per lattice tile, with a one-tile border so neighbor lookups never leave the mask. */
export function buildRoadMask(tiles: readonly RoadTile[]): RoadMask {
  if (tiles.length === 0) return { data: new Uint8Array(1), width: 1, height: 1, originX: 0, originZ: 0 };
  const idx = tiles.map((t) => [Math.round((t.pos.x - TILE / 2) / TILE), Math.round((t.pos.z - TILE / 2) / TILE)] as const);
  let minX = Infinity;
  let maxX = -Infinity;
  let minZ = Infinity;
  let maxZ = -Infinity;
  for (const [ix, iz] of idx) {
    minX = Math.min(minX, ix);
    maxX = Math.max(maxX, ix);
    minZ = Math.min(minZ, iz);
    maxZ = Math.max(maxZ, iz);
  }
  const originX = minX - 1;
  const originZ = minZ - 1;
  const width = maxX - originX + 2;
  const height = maxZ - originZ + 2;
  const data = new Uint8Array(width * height);
  tiles.forEach((t, i) => {
    const cell = idx[i];
    if (cell) data[(cell[1] - originZ) * width + (cell[0] - originX)] = maskValue(t);
  });
  return { data, width, height, originX, originZ };
}

export function createRoadTexture(mask: RoadMask): DataTexture {
  const tex = new DataTexture(mask.data, mask.width, mask.height, RedFormat, UnsignedByteType);
  tex.magFilter = NearestFilter;
  tex.minFilter = NearestFilter;
  tex.generateMipmaps = false;
  tex.unpackAlignment = 1;
  tex.needsUpdate = true;
  return tex;
}

/** Sidewalk width (m) and curb line width (m). */
export const SIDEWALK = 1.0;
export const CURB = 0.12;

const f = (n: number): string => n.toFixed(4);

export const GROUND_VERT_DECL = /* glsl */ `varying vec3 vGroundPos;`;

export const GROUND_FRAG_DECL = /* glsl */ `
uniform sampler2D uRoadMap;
uniform vec4 uRoadInfo; // originX, originZ, width, height (tiles)
varying vec3 vGroundPos;
float roadAt(vec2 t) {
  vec2 q = t - uRoadInfo.xy;
  if (q.x < 0.0 || q.y < 0.0 || q.x >= uRoadInfo.z || q.y >= uRoadInfo.w) return 0.0;
  return floor(texture2D(uRoadMap, (q + 0.5) / uRoadInfo.zw).r * 255.0 + 0.5);
}
bool hasX(float v) { return v > 0.5 && mod(v, 2.0) > 0.5; }
bool hasZ(float v) { return v > 1.5; }
`;

/** Paints the road surface into `diffuseColor` and sets `roadWet` (1 on asphalt). */
export const GROUND_FRAG_COLOR = /* glsl */ `
float roadWet = 0.0;
{
  vec2 gp = vGroundPos.xz / ${f(TILE)};
  vec2 t = floor(gp);
  vec2 l = (gp - t) * ${f(TILE)};
  float m = roadAt(t);
  if (m > 0.5) {
    float vL = roadAt(t + vec2(-1.0, 0.0));
    float vR = roadAt(t + vec2(1.0, 0.0));
    float vU = roadAt(t + vec2(0.0, -1.0));
    float vD = roadAt(t + vec2(0.0, 1.0));
    float dist = 99.0;
    if (vL < 0.5) dist = min(dist, l.x);
    if (vR < 0.5) dist = min(dist, ${f(TILE)} - l.x);
    if (vU < 0.5) dist = min(dist, l.y);
    if (vD < 0.5) dist = min(dist, ${f(TILE)} - l.y);
    // Concave junction corners get a rounded-off sidewalk block.
    if (vL > 0.5 && vU > 0.5 && roadAt(t + vec2(-1.0, -1.0)) < 0.5) dist = min(dist, max(l.x, l.y));
    if (vR > 0.5 && vU > 0.5 && roadAt(t + vec2(1.0, -1.0)) < 0.5) dist = min(dist, max(${f(TILE)} - l.x, l.y));
    if (vL > 0.5 && vD > 0.5 && roadAt(t + vec2(-1.0, 1.0)) < 0.5) dist = min(dist, max(l.x, ${f(TILE)} - l.y));
    if (vR > 0.5 && vD > 0.5 && roadAt(t + vec2(1.0, 1.0)) < 0.5) dist = min(dist, max(${f(TILE)} - l.x, ${f(TILE)} - l.y));

    vec3 asphalt = vec3(0.030, 0.032, 0.040);
    float grain = fract(sin(dot(floor(vGroundPos.xz * 6.0), vec2(12.9898, 78.233))) * 43758.5453);
    asphalt *= 0.85 + 0.3 * grain;
    vec3 col = asphalt;
    if (dist < ${f(SIDEWALK)}) {
      col = vec3(0.115, 0.118, 0.135) * (0.9 + 0.2 * grain);
      if (dist > ${f(SIDEWALK - CURB)}) col = vec3(0.22, 0.225, 0.25);
      // Paving joints every 1.5 m.
      vec2 j = abs(fract(vGroundPos.xz / 1.5) - 0.5);
      if (max(j.x, j.y) > 0.485) col *= 0.7;
    } else {
      roadWet = 1.0;
      // Center line: dashed on streets, solid double on the seam of a 12 m arterial.
      float c = -1.0;
      float seam = 0.0;
      float along = 0.0;
      float across = 0.0;
      if (m < 1.5) { // along X
        along = vGroundPos.x; across = l.y;
        bool up = hasX(vU);
        bool down = hasX(vD);
        if (!up && !down) c = 3.0;
        else if (up && !down) { c = 0.0; seam = 1.0; }
        else if (down && !up) { c = ${f(TILE)}; seam = 1.0; }
      } else if (m < 2.5) { // along Z
        along = vGroundPos.z; across = l.x;
        bool left = hasZ(vL);
        bool right = hasZ(vR);
        if (!left && !right) c = 3.0;
        else if (left && !right) { c = 0.0; seam = 1.0; }
        else if (right && !left) { c = ${f(TILE)}; seam = 1.0; }
      }
      if (c >= 0.0) {
        float d = abs(across - c);
        float dash = step(fract(along / 4.0), 0.5);
        float line = 0.0;
        if (seam > 0.5) line = max(step(abs(d - 0.14), 0.06), 0.0);
        else line = step(d, 0.07) * dash;
        col = mix(col, vec3(0.42, 0.34, 0.07), line);
      }
    }
    diffuseColor.rgb = col;
  }
}
`;

export const GROUND_FRAG_ROUGHNESS = /* glsl */ `roughnessFactor = mix(roughnessFactor, 0.3, roadWet);`;

/** Patches a standard material so it paints roads from `texture` (see the file comment). */
type CompileParams = Parameters<Material["onBeforeCompile"]>[0];

export function applyRoadShader(material: Material, texture: DataTexture, mask: RoadMask): void {
  const info = new Vector4(mask.originX, mask.originZ, mask.width, mask.height);
  material.onBeforeCompile = (shader: CompileParams): void => {
    shader.uniforms["uRoadMap"] = { value: texture };
    shader.uniforms["uRoadInfo"] = { value: info };
    shader.vertexShader = shader.vertexShader
      .replace("#include <common>", `#include <common>\n${GROUND_VERT_DECL}`)
      .replace("#include <begin_vertex>", "#include <begin_vertex>\nvGroundPos = position;");
    shader.fragmentShader = shader.fragmentShader
      .replace("#include <common>", `#include <common>\n${GROUND_FRAG_DECL}`)
      .replace("#include <color_fragment>", `#include <color_fragment>\n${GROUND_FRAG_COLOR}`)
      .replace("#include <roughnessmap_fragment>", `#include <roughnessmap_fragment>\n${GROUND_FRAG_ROUGHNESS}`);
  };
  material.customProgramCacheKey = (): string => "memcity-ground-roads";
}