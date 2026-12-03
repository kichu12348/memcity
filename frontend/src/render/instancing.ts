/**
 * Instanced rendering of the Layout. One `InstancedMesh` per glTF primitive of each
 * archetype and each prop, so draw calls are independent of the number of buildings.
 * The `body` and `windows` primitives of an archetype share ONE instance-matrix
 * attribute and the per-instance attributes `instanceLitFraction` / `instanceSelected`.
 *
 * Only geometry loaded from the shipped `.glb` files is drawn. There is no
 * procedural fallback: any missing archetype/prop/primitive raises a
 * `RenderAssetError` that the Error_Overlay lists with the exact path.
 */
import type { BufferGeometry, Material, Object3D } from "three";
import {
  DynamicDrawUsage,
  Euler,
  Group,
  InstancedBufferAttribute,
  InstancedMesh,
  Matrix4,
  MeshStandardMaterial,
  Quaternion,
  StaticDrawUsage,
  Vector3,
} from "three";
import type { Layout } from "../api";
import type { AssetFailure, LoadedAssets, LoadedModel } from "../assets/loader";
import type { BuildingAsset } from "../assets/manifest";
import { BUILDINGS_MANIFEST_PATH, PROPS_MANIFEST_PATH } from "../assets/manifest";
import { isMesh } from "./meshGuard";
import type { PickBox } from "./pickIndex";
import type { TimeUniform } from "./windowShader";
import { applyBodyHighlight, applyWindowShader } from "./windowShader";

/** HDR emissive intensity for prop accents (lamps, pumpkin glow, wisps) so bloom picks them up. */
export const PROP_EMISSIVE_INTENSITY = 3.0;
/** In-memory albedo multiplier for building `body` materials (shipped albedo is ~0.04). */
export const BODY_ALBEDO_BOOST = 4.0;
/** In-memory albedo multiplier for non-emissive prop materials (iron, stone, wood). */
export const PROP_ALBEDO_BOOST = 3.0;

export class RenderAssetError extends Error {
  readonly failures: AssetFailure[];

  constructor(failures: AssetFailure[]) {
    super(failures.map((f) => (f.kind === "material" ? `${f.path}: ${f.material}` : `${f.path}: ${f.reason}`)).join("; "));
    this.name = "RenderAssetError";
    this.failures = failures;
  }
}

export interface ArchetypeGroup {
  id: string;
  count: number;
  /** `body` + `windows` (+ any other) primitives; all share the same instance attributes. */
  meshes: InstancedMesh[];
  instanceLitFraction: InstancedBufferAttribute;
  instanceSelected: InstancedBufferAttribute;
}

export interface InstanceRef {
  group: ArchetypeGroup;
  index: number;
}

/** Roof-center anchor of a function's building (Call_Road endpoints, camera focus). */
export interface BuildingAnchor {
  x: number;
  z: number;
  topY: number;
  /** Largest footprint dimension, used to choose the camera distance. */
  size: number;
}

export interface CityModel {
  root: Group;
  archetypes: ArchetypeGroup[];
  propMeshes: InstancedMesh[];
  /** funcIndex -> anchor (functions only; signs have no funcIndex). */
  anchors: Map<number, BuildingAnchor>;
  pickBoxes: PickBox[];
  /** Total building piece instances (stack pieces count individually). */
  buildingInstances: number;
  propInstances: number;
  /** Number of InstancedMesh objects (= draw calls); independent of instance counts. */
  meshCount: number;
  setSelected(funcIndex: number | null): void;
  readonly selected: number | null;
}

interface Pending {
  x: number;
  y: number;
  z: number;
  rotY: number;
  yScale: number;
  lit: number;
  funcIndex: number | null;
}

interface PropPending {
  x: number;
  y: number;
  z: number;
  rotY: number;
}

export interface Primitive {
  materialName: string;
  geometry: BufferGeometry;
  material: Material;
}

/** Missing archetype / prop references of the layout, as failures against the manifests. */
export function validateLayoutAssets(layout: Layout, assets: LoadedAssets): AssetFailure[] {
  const failures: AssetFailure[] = [];
  const bIds = new Set(assets.buildingManifest.assets.map((a) => a.id));
  const pNames = new Set(assets.propsManifest.props.map((p) => p.name));
  const missingB = new Set<string>();
  for (const b of layout.buildings) if (!bIds.has(b.archetype)) missingB.add(b.archetype);
  if (layout.stacks.length > 0) {
    for (const id of ["tier_base", "tier_mid", "tier_roof"]) if (!bIds.has(id)) missingB.add(id);
  }
  for (const id of [...missingB].sort()) {
    failures.push({
      kind: "load",
      path: BUILDINGS_MANIFEST_PATH,
      reason: `layout references archetype "${id}" which is not listed in the manifest`,
    });
  }
  const missingP = new Set<string>();
  for (const p of layout.props) if (!pNames.has(p.name)) missingP.add(p.name);
  for (const name of [...missingP].sort()) {
    failures.push({
      kind: "load",
      path: PROPS_MANIFEST_PATH,
      reason: `layout references prop "${name}" which is not listed in the manifest`,
    });
  }
  return failures;
}

export function extractPrimitives(model: LoadedModel): Primitive[] {
  model.root.updateMatrixWorld(true);
  const out: Primitive[] = [];
  const problems: AssetFailure[] = [];
  model.root.traverse((obj: Object3D) => {
    if (!isMesh(obj)) return;
    if (Array.isArray(obj.material)) {
      problems.push({ kind: "load", path: model.path, reason: "mesh with multiple materials is not supported" });
      return;
    }
    const geometry = obj.geometry.clone();
    geometry.applyMatrix4(obj.matrixWorld);
    out.push({ materialName: obj.material.name, geometry, material: obj.material });
  });
  if (problems.length > 0) throw new RenderAssetError(problems);
  if (out.length === 0) {
    throw new RenderAssetError([{ kind: "load", path: model.path, reason: "model contains no mesh primitives" }]);
  }
  return out;
}

const tmpPos = new Vector3();
const tmpScale = new Vector3();
const tmpQuat = new Quaternion();
const tmpEuler = new Euler();
const tmpMat = new Matrix4();

export function composeInto(
  target: Float32Array,
  index: number,
  x: number,
  y: number,
  z: number,
  rotY: number,
  yScale: number,
): void {
  tmpPos.set(x, y, z);
  tmpScale.set(1, yScale, 1);
  tmpQuat.setFromEuler(tmpEuler.set(0, rotY, 0));
  tmpMat.compose(tmpPos, tmpQuat, tmpScale);
  tmpMat.toArray(target, index * 16);
}

function requireStandard(path: string, p: Primitive): MeshStandardMaterial {
  if (!(p.material instanceof MeshStandardMaterial)) {
    throw new RenderAssetError([
      { kind: "load", path, reason: `material "${p.materialName}" is not a standard PBR material` },
    ]);
  }
  return p.material;
}

function buildArchetype(
  id: string,
  asset: BuildingAsset,
  model: LoadedModel,
  pending: readonly Pending[],
  time: TimeUniform,
): ArchetypeGroup {
  const count = pending.length;
  const prims = extractPrimitives(model);
  const instanceLitFraction = new InstancedBufferAttribute(new Float32Array(count), 1);
  const instanceSelected = new InstancedBufferAttribute(new Float32Array(count), 1);
  instanceLitFraction.setUsage(StaticDrawUsage);
  instanceSelected.setUsage(DynamicDrawUsage);
  pending.forEach((p, i) => {
    instanceLitFraction.array[i] = p.lit;
  });

  let matrices: InstancedBufferAttribute | undefined;
  const meshes: InstancedMesh[] = [];
  for (const prim of prims) {
    const material = requireStandard(model.path, prim);
    if (prim.materialName === "windows") {
      if (!("uv" in prim.geometry.attributes)) {
        throw new RenderAssetError([{ kind: "load", path: model.path, reason: 'material "windows" primitive has no UV set' }]);
      }
      applyWindowShader(material, { ruin: asset.role === "ruin", time });
    } else {
      // The shipped body albedo (~0.04) is near black under a dim night light. Lift it in
      // memory (the .glb files are never modified) so silhouettes and facades stay readable.
      material.color.multiplyScalar(BODY_ALBEDO_BOOST);
      applyBodyHighlight(material, time);
    }
    prim.geometry.setAttribute("instanceLitFraction", instanceLitFraction);
    prim.geometry.setAttribute("instanceSelected", instanceSelected);

    const mesh = new InstancedMesh(prim.geometry, material, count);
    if (matrices === undefined) {
      pending.forEach((p, i) => {
        composeInto(mesh.instanceMatrix.array as Float32Array, i, p.x, p.y, p.z, p.rotY, p.yScale);
      });
      mesh.instanceMatrix.setUsage(StaticDrawUsage);
      mesh.instanceMatrix.needsUpdate = true;
      matrices = mesh.instanceMatrix;
    } else {
      // body and windows share the same instance matrices.
      mesh.instanceMatrix = matrices;
    }
    mesh.name = `${id}:${prim.materialName}`;
    mesh.matrixAutoUpdate = false;
    mesh.frustumCulled = true;
    mesh.castShadow = prim.materialName !== "windows";
    mesh.receiveShadow = true;
    // Frustum culling uses the bounding sphere: compute it from the final instance matrices.
    mesh.computeBoundingBox();
    mesh.computeBoundingSphere();
    meshes.push(mesh);
  }
  return { id, count, meshes, instanceLitFraction, instanceSelected };
}

function buildProp(name: string, model: LoadedModel, pending: readonly PropPending[]): InstancedMesh[] {
  const count = pending.length;
  const prims = extractPrimitives(model);
  let matrices: InstancedBufferAttribute | undefined;
  const meshes: InstancedMesh[] = [];
  for (const prim of prims) {
    const material = prim.material;
    if (material instanceof MeshStandardMaterial) {
      const e = material.emissive;
      if (e.r + e.g + e.b > 0.05) material.emissiveIntensity = PROP_EMISSIVE_INTENSITY;
      else material.color.multiplyScalar(PROP_ALBEDO_BOOST);
    }
    const mesh = new InstancedMesh(prim.geometry, material, count);
    if (matrices === undefined) {
      pending.forEach((p, i) => {
        composeInto(mesh.instanceMatrix.array as Float32Array, i, p.x, p.y, p.z, p.rotY, 1);
      });
      mesh.instanceMatrix.setUsage(StaticDrawUsage);
      mesh.instanceMatrix.needsUpdate = true;
      matrices = mesh.instanceMatrix;
    } else {
      mesh.instanceMatrix = matrices;
    }
    mesh.name = `${name}:${prim.materialName}`;
    mesh.matrixAutoUpdate = false;
    mesh.frustumCulled = true;
    mesh.castShadow = false;
    mesh.receiveShadow = true;
    mesh.computeBoundingBox();
    mesh.computeBoundingSphere();
    meshes.push(mesh);
  }
  return meshes;
}

function pushTo<K, V>(map: Map<K, V[]>, key: K, value: V): void {
  const list = map.get(key);
  if (list) list.push(value);
  else map.set(key, [value]);
}

function footprintBox(
  id: number,
  asset: BuildingAsset,
  x: number,
  y: number,
  z: number,
  rotY: number,
  yScale: number,
  heightOverride?: number,
): PickBox {
  const { min, max } = asset.bbox;
  // Blender (x, y, z) -> glTF (x, z, -y)
  return {
    id,
    cx: x,
    cz: z,
    rotY,
    x0: min[0],
    x1: max[0],
    z0: -max[1],
    z1: -min[1],
    y0: y,
    y1: y + (heightOverride ?? max[2] * yScale),
  };
}

/** Builds all instanced meshes once. Throws `RenderAssetError` on any asset problem. */
export function buildCity(layout: Layout, assets: LoadedAssets, time: TimeUniform): CityModel {
  const invalid = validateLayoutAssets(layout, assets);
  if (invalid.length > 0) throw new RenderAssetError(invalid);

  const manifest = assets.buildingManifest;
  const byId = new Map(manifest.assets.map((a) => [a.id, a] as const));
  const need = (id: string): BuildingAsset => {
    const a = byId.get(id);
    if (!a) throw new RenderAssetError([{ kind: "load", path: BUILDINGS_MANIFEST_PATH, reason: `archetype "${id}" missing` }]);
    return a;
  };

  const perArchetype = new Map<string, Pending[]>();
  const anchors = new Map<number, BuildingAnchor>();
  const pickBoxes: PickBox[] = [];

  for (const b of layout.buildings) {
    const asset = need(b.archetype);
    pushTo(perArchetype, b.archetype, {
      x: b.pos.x,
      y: b.pos.y,
      z: b.pos.z,
      rotY: b.rotY,
      yScale: b.yScale,
      lit: b.litFraction,
      funcIndex: b.funcIndex,
    });
    if (b.funcIndex !== null) {
      const box = footprintBox(b.funcIndex, asset, b.pos.x, b.pos.y, b.pos.z, b.rotY, b.yScale);
      pickBoxes.push(box);
      anchors.set(b.funcIndex, {
        x: b.pos.x,
        z: b.pos.z,
        topY: box.y1,
        size: Math.max(asset.bbox.width, asset.bbox.depth),
      });
    }
  }

  if (layout.stacks.length > 0) {
    const baseAsset = need("tier_base");
    const roofAsset = need("tier_roof");
    const step = manifest.stackStep;
    for (const s of layout.stacks) {
      const piece = (id: string, k: number): void => {
        pushTo(perArchetype, id, {
          x: s.base.x,
          y: s.base.y + k * step,
          z: s.base.z,
          rotY: 0,
          yScale: 1,
          lit: s.litFraction,
          funcIndex: s.funcIndex,
        });
      };
      piece("tier_base", 0);
      for (let k = 1; k <= s.nMid; k++) piece("tier_mid", k);
      piece("tier_roof", s.nMid + 1);
      const totalHeight = (s.nMid + 1) * step + roofAsset.bbox.max[2];
      const box = footprintBox(s.funcIndex, baseAsset, s.base.x, s.base.y, s.base.z, 0, 1, totalHeight);
      pickBoxes.push(box);
      anchors.set(s.funcIndex, {
        x: s.base.x,
        z: s.base.z,
        topY: box.y1,
        size: Math.max(baseAsset.bbox.width, baseAsset.bbox.depth),
      });
    }
  }

  const root = new Group();
  root.name = "city";
  const archetypes: ArchetypeGroup[] = [];
  const selectables = new Map<number, InstanceRef[]>();
  let buildingInstances = 0;

  for (const id of [...perArchetype.keys()].sort()) {
    const pending = perArchetype.get(id);
    const model = assets.buildings.get(id);
    if (!pending || pending.length === 0) continue;
    if (!model) {
      throw new RenderAssetError([{ kind: "load", path: BUILDINGS_MANIFEST_PATH, reason: `no model loaded for "${id}"` }]);
    }
    const group = buildArchetype(id, need(id), model, pending, time);
    archetypes.push(group);
    buildingInstances += pending.length;
    for (const m of group.meshes) root.add(m);
    pending.forEach((p, index) => {
      if (p.funcIndex !== null) pushTo(selectables, p.funcIndex, { group, index });
    });
  }

  const perProp = new Map<string, PropPending[]>();
  for (const p of layout.props) pushTo(perProp, p.name, { x: p.pos.x, y: p.pos.y, z: p.pos.z, rotY: p.rotY });
  const propMeshes: InstancedMesh[] = [];
  let propInstances = 0;
  for (const name of [...perProp.keys()].sort()) {
    const pending = perProp.get(name);
    const model = assets.props.get(name);
    if (!pending || pending.length === 0) continue;
    if (!model) {
      throw new RenderAssetError([{ kind: "load", path: PROPS_MANIFEST_PATH, reason: `no model loaded for prop "${name}"` }]);
    }
    for (const m of buildProp(name, model, pending)) {
      propMeshes.push(m);
      root.add(m);
    }
    propInstances += pending.length;
  }

  let selected: number | null = null;
  const write = (funcIndex: number | null, value: number): Set<ArchetypeGroup> => {
    const touched = new Set<ArchetypeGroup>();
    if (funcIndex === null) return touched;
    for (const ref of selectables.get(funcIndex) ?? []) {
      ref.group.instanceSelected.array[ref.index] = value;
      touched.add(ref.group);
    }
    return touched;
  };

  return {
    root,
    archetypes,
    propMeshes,
    anchors,
    pickBoxes,
    buildingInstances,
    propInstances,
    meshCount: archetypes.reduce((n, g) => n + g.meshes.length, 0) + propMeshes.length,
    get selected(): number | null {
      return selected;
    },
    setSelected(funcIndex: number | null): void {
      const touched = write(selected, 0);
      for (const g of write(funcIndex, 1)) touched.add(g);
      selected = funcIndex;
      for (const g of touched) g.instanceSelected.needsUpdate = true;
    },
  };
}
