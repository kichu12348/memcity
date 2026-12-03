/**
 * Asset_Loader: fetches both manifests, loads every referenced `.glb` with
 * GLTFLoader, verifies the `body` and `windows` materials on building models and
 * collects EVERY failure (exact path / material name). It never substitutes
 * procedural geometry for a failed asset.
 */
import type { Group, Material, Object3D } from "three";
import { GLTFLoader } from "three/addons/loaders/GLTFLoader.js";
import { errorMessage } from "../api";
import type { TypedMesh } from "../render/meshGuard";
import { isMesh } from "../render/meshGuard";
import type { BuildingAsset, BuildingManifest, PropAsset, PropsManifest } from "./manifest";
import {
  BUILDINGS_MANIFEST_PATH,
  PROPS_MANIFEST_PATH,
  buildingPath,
  parseBuildingManifest,
  parsePropsManifest,
  propPath,
} from "./manifest";

export const REQUIRED_BUILDING_MATERIALS = ["body", "windows"] as const;

/** A file that failed to fetch or parse, or a manifest/layout inconsistency tied to a path. */
export interface LoadFailure {
  kind: "load";
  /** Exact request path, e.g. `/assets/buildings/gate.glb`. */
  path: string;
  reason: string;
}

/** A building `.glb` without a required material. */
export interface MaterialFailure {
  kind: "material";
  path: string;
  material: string;
}

export type AssetFailure = LoadFailure | MaterialFailure;

export interface LoadedModel {
  path: string;
  root: Group;
}

export interface LoadedAssets {
  buildingManifest: BuildingManifest;
  propsManifest: PropsManifest;
  /** Keyed by building manifest `id`. */
  buildings: Map<string, LoadedModel>;
  /** Keyed by props manifest `name` (props are selected by name only). */
  props: Map<string, LoadedModel>;
}

export type AssetLoadResult =
  | { ok: true; assets: LoadedAssets }
  | { ok: false; failures: AssetFailure[] };

export interface LoaderDeps {
  fetchJson(path: string): Promise<unknown>;
  loadModel(path: string): Promise<Group>;
}

export function createDefaultDeps(): LoaderDeps {
  const gltf = new GLTFLoader();
  return {
    async fetchJson(path: string): Promise<unknown> {
      const res = await fetch(path);
      if (!res.ok) throw new Error(`HTTP ${String(res.status)} ${res.statusText}`.trim());
      return (await res.json()) as unknown;
    },
    async loadModel(path: string): Promise<Group> {
      const result = await gltf.loadAsync(path);
      return result.scene;
    },
  };
}

function materialsOf(mesh: TypedMesh): Material[] {
  return Array.isArray(mesh.material) ? mesh.material : [mesh.material];
}

/** Names of every material used by any mesh below `root`. */
export function collectMaterialNames(root: Object3D): Set<string> {
  const names = new Set<string>();
  root.traverse((obj) => {
    if (isMesh(obj)) {
      for (const m of materialsOf(obj)) names.add(m.name);
    }
  });
  return names;
}

/** Required materials absent from `names`, as failures naming file and material. */
export function findMissingMaterials(path: string, names: ReadonlySet<string>): MaterialFailure[] {
  const missing: MaterialFailure[] = [];
  for (const material of REQUIRED_BUILDING_MATERIALS) {
    if (!names.has(material)) missing.push({ kind: "material", path, material });
  }
  return missing;
}

/** Material check for a loaded building model. */
export function checkBuildingModel(path: string, root: Object3D): MaterialFailure[] {
  return findMissingMaterials(path, collectMaterialNames(root));
}

type Settled<T> = { ok: true; value: T } | { ok: false; reason: string };

async function settle<T>(p: Promise<T>): Promise<Settled<T>> {
  try {
    return { ok: true, value: await p };
  } catch (err) {
    return { ok: false, reason: errorMessage(err) };
  }
}

async function loadManifest<T>(
  path: string,
  deps: LoaderDeps,
  parse: (v: unknown) => T,
): Promise<Settled<T>> {
  const raw = await settle(deps.fetchJson(path));
  if (!raw.ok) return raw;
  try {
    return { ok: true, value: parse(raw.value) };
  } catch (err) {
    return { ok: false, reason: errorMessage(err) };
  }
}

export async function loadAssets(deps: LoaderDeps = createDefaultDeps()): Promise<AssetLoadResult> {
  const [bm, pm] = await Promise.all([
    loadManifest(BUILDINGS_MANIFEST_PATH, deps, parseBuildingManifest),
    loadManifest(PROPS_MANIFEST_PATH, deps, parsePropsManifest),
  ]);

  const failures: AssetFailure[] = [];
  if (!bm.ok) failures.push({ kind: "load", path: BUILDINGS_MANIFEST_PATH, reason: bm.reason });
  if (!pm.ok) failures.push({ kind: "load", path: PROPS_MANIFEST_PATH, reason: pm.reason });

  const buildingAssets: BuildingAsset[] = bm.ok ? bm.value.assets : [];
  const propAssets: PropAsset[] = pm.ok ? pm.value.props : [];

  const buildings = new Map<string, LoadedModel>();
  const props = new Map<string, LoadedModel>();

  await Promise.all([
    ...buildingAssets.map(async (asset) => {
      const path = buildingPath(asset);
      const r = await settle(deps.loadModel(path));
      if (!r.ok) {
        failures.push({ kind: "load", path, reason: r.reason });
        return;
      }
      const missing = checkBuildingModel(path, r.value);
      if (missing.length > 0) {
        failures.push(...missing);
        return;
      }
      buildings.set(asset.id, { path, root: r.value });
    }),
    ...propAssets.map(async (prop) => {
      const path = propPath(prop);
      const r = await settle(deps.loadModel(path));
      if (!r.ok) {
        failures.push({ kind: "load", path, reason: r.reason });
        return;
      }
      props.set(prop.name, { path, root: r.value });
    }),
  ]);

  if (failures.length > 0 || !bm.ok || !pm.ok) {
    return { ok: false, failures: sortFailures(failures) };
  }
  return {
    ok: true,
    assets: { buildingManifest: bm.value, propsManifest: pm.value, buildings, props },
  };
}

/** Deterministic order (concurrent loads complete in arbitrary order). */
export function sortFailures(failures: readonly AssetFailure[]): AssetFailure[] {
  return [...failures].sort((a, b) => {
    if (a.path !== b.path) return a.path < b.path ? -1 : 1;
    const am = a.kind === "material" ? a.material : "";
    const bm = b.kind === "material" ? b.material : "";
    return am < bm ? -1 : am > bm ? 1 : 0;
  });
}
