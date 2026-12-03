/**
 * Typed bindings for `assets/buildings/manifest.json` and `assets/props/manifest.json`.
 * Both are read-only inputs served by the Server. Parsing is strict: any shape
 * problem is reported (with the manifest path) through the Error_Overlay.
 */

export const BUILDINGS_BASE = "/assets/buildings";
export const PROPS_BASE = "/assets/props";
export const STREETKIT_BASE = "/assets/streetkit";
export const BUILDINGS_MANIFEST_PATH = `${BUILDINGS_BASE}/manifest.json`;
export const PROPS_MANIFEST_PATH = `${PROPS_BASE}/manifest.json`;
export const STREETKIT_MANIFEST_PATH = `${STREETKIT_BASE}/manifest.json`;

export type BuildingRole =
  | "function"
  | "stack_base"
  | "stack_mid"
  | "stack_roof"
  | "entry"
  | "export"
  | "string"
  | "ruin";

export type Vec3Tuple = [number, number, number];

export interface BuildingBBox {
  /** Blender XYZ (Z up). */
  min: Vec3Tuple;
  max: Vec3Tuple;
  /** X extent. */
  width: number;
  /** Blender Y extent (glTF Z). */
  depth: number;
  /** Blender Z extent (glTF Y). */
  height: number;
}

export interface BuildingAsset {
  id: string;
  role: BuildingRole;
  file: string;
  bbox: BuildingBBox;
  nativeHeight: number;
  triangles: number;
  windows: number;
  bytes: number;
  modelSeed: number;
  sizeRangeBytes?: [number, number | null];
}

export interface BuildingManifest {
  units: string;
  bboxAxes: string;
  gltfUpAxis: string;
  stackStep: number;
  assets: BuildingAsset[];
}

export interface PropAsset {
  name: string;
  file: string;
  role: string;
  nativeHeight: number;
  /** [width, depth] in meters. */
  footprint: [number, number];
  triangles: number;
}

export interface PropsManifest {
  units: string;
  up: string;
  origin: string;
  props: PropAsset[];
}

const BUILDING_ROLES: readonly string[] = [
  "function",
  "stack_base",
  "stack_mid",
  "stack_roof",
  "entry",
  "export",
  "string",
  "ruin",
];

const FILE_RE = /^[A-Za-z0-9_.-]+\.glb$/;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function fail(what: string): never {
  throw new Error(`invalid manifest: ${what}`);
}

function num(rec: Record<string, unknown>, key: string, ctx: string): number {
  const v = rec[key];
  if (typeof v !== "number" || !Number.isFinite(v)) fail(`${ctx}.${key} must be a finite number`);
  return v;
}

function str(rec: Record<string, unknown>, key: string, ctx: string): string {
  const v = rec[key];
  if (typeof v !== "string") fail(`${ctx}.${key} must be a string`);
  return v;
}

function glbFile(rec: Record<string, unknown>, ctx: string): string {
  const file = str(rec, "file", ctx);
  if (!FILE_RE.test(file)) fail(`${ctx}.file must be a plain .glb file name, got "${file}"`);
  return file;
}

function vec3(value: unknown, ctx: string): Vec3Tuple {
  if (!Array.isArray(value) || value.length !== 3) fail(`${ctx} must be a 3-number array`);
  const [x, y, z] = value as unknown[];
  if (typeof x !== "number" || typeof y !== "number" || typeof z !== "number") {
    fail(`${ctx} must contain numbers`);
  }
  return [x, y, z];
}

function parseBuildingAsset(value: unknown, index: number): BuildingAsset {
  const ctx = `assets[${String(index)}]`;
  if (!isRecord(value)) fail(`${ctx} must be an object`);
  const role = str(value, "role", ctx);
  if (!BUILDING_ROLES.includes(role)) fail(`${ctx}.role "${role}" is not a known role`);
  const bbox = value["bbox"];
  if (!isRecord(bbox)) fail(`${ctx}.bbox must be an object`);
  const asset: BuildingAsset = {
    id: str(value, "id", ctx),
    role: role as BuildingRole,
    file: glbFile(value, ctx),
    bbox: {
      min: vec3(bbox["min"], `${ctx}.bbox.min`),
      max: vec3(bbox["max"], `${ctx}.bbox.max`),
      width: num(bbox, "width", `${ctx}.bbox`),
      depth: num(bbox, "depth", `${ctx}.bbox`),
      height: num(bbox, "height", `${ctx}.bbox`),
    },
    nativeHeight: num(value, "nativeHeight", ctx),
    triangles: num(value, "triangles", ctx),
    windows: num(value, "windows", ctx),
    bytes: num(value, "bytes", ctx),
    modelSeed: num(value, "modelSeed", ctx),
  };
  const range = value["sizeRangeBytes"];
  if (range !== undefined) {
    if (!Array.isArray(range) || range.length !== 2) fail(`${ctx}.sizeRangeBytes must be a pair`);
    const [lo, hi] = range as unknown[];
    if (typeof lo !== "number" || (hi !== null && typeof hi !== "number")) {
      fail(`${ctx}.sizeRangeBytes must be [number, number|null]`);
    }
    asset.sizeRangeBytes = [lo, hi];
  }
  return asset;
}

export function parseBuildingManifest(value: unknown): BuildingManifest {
  if (!isRecord(value)) fail("root must be an object");
  const assets = value["assets"];
  if (!Array.isArray(assets)) fail("assets must be an array");
  const manifest: BuildingManifest = {
    units: str(value, "units", "root"),
    bboxAxes: str(value, "bboxAxes", "root"),
    gltfUpAxis: str(value, "gltfUpAxis", "root"),
    stackStep: num(value, "stackStep", "root"),
    assets: assets.map((a, i) => parseBuildingAsset(a, i)),
  };
  if (manifest.stackStep <= 0) fail("stackStep must be positive");
  return manifest;
}

function parsePropAsset(value: unknown, index: number): PropAsset {
  const ctx = `props[${String(index)}]`;
  if (!isRecord(value)) fail(`${ctx} must be an object`);
  const fp = value["footprint"];
  if (!Array.isArray(fp) || fp.length !== 2) fail(`${ctx}.footprint must be [width, depth]`);
  const [w, d] = fp as unknown[];
  if (typeof w !== "number" || typeof d !== "number") fail(`${ctx}.footprint must contain numbers`);
  return {
    name: str(value, "name", ctx),
    file: glbFile(value, ctx),
    role: str(value, "role", ctx),
    nativeHeight: num(value, "nativeHeight", ctx),
    footprint: [w, d],
    triangles: num(value, "triangles", ctx),
  };
}

export function parsePropsManifest(value: unknown): PropsManifest {
  if (!isRecord(value)) fail("root must be an object");
  const props = value["props"];
  if (!Array.isArray(props)) fail("props must be an array");
  return {
    units: str(value, "units", "root"),
    up: str(value, "up", "root"),
    origin: str(value, "origin", "root"),
    props: props.map((p, i) => parsePropAsset(p, i)),
  };
}

export function buildingPath(asset: Pick<BuildingAsset, "file">): string {
  return `${BUILDINGS_BASE}/${asset.file}`;
}

export function propPath(prop: Pick<PropAsset, "file">): string {
  return `${PROPS_BASE}/${prop.file}`;
}

// ---------------------------------------------------------------------------------------------
// Street kit: `assets/streetkit/manifest.json`

/** Wing animation clips every vehicle must export (matched case-insensitively). */
export const WING_FOLD_CLIP = "WingFold";
export const WING_FLAP_CLIP = "WingFlap";

export interface VehicleAsset {
  /** Always `"vehicle"`. */
  role: "vehicle";
  file: string;
  /** Names of the exported glTF animation clips. */
  animations: string[];
  triangles: number;
  /** Blender XYZ (Z up); `length` is Blender Y (glTF Z, the car faces glTF -Z). */
  bbox: { width: number; length: number; height: number };
}

/** The street kit ships the vehicle. Roads are drawn into the ground texture, not loaded. */
export interface StreetkitManifest {
  vehicle: VehicleAsset;
}

function parseVehicle(value: unknown): VehicleAsset {
  if (!isRecord(value)) fail("vehicle must be an object");
  const role = value["role"];
  if (role !== undefined && role !== "vehicle") fail(`vehicle.role must be "vehicle"`);
  const bbox = value["bbox"];
  if (!isRecord(bbox)) fail("vehicle.bbox must be an object");
  const animations = value["animations"];
  if (!Array.isArray(animations) || !animations.every((a): a is string => typeof a === "string")) {
    fail("vehicle.animations must be an array of clip names");
  }
  return {
    role: "vehicle",
    file: glbFile(value, "vehicle"),
    animations,
    triangles: num(value, "triangles", "vehicle"),
    bbox: {
      width: num(bbox, "width", "vehicle.bbox"),
      length: num(bbox, "length", "vehicle.bbox"),
      height: num(bbox, "height", "vehicle.bbox"),
    },
  };
}

export function parseStreetkitManifest(value: unknown): StreetkitManifest {
  if (!isRecord(value)) fail("root must be an object");
  return { vehicle: parseVehicle(value["vehicle"]) };
}
export function streetkitPath(asset: Pick<{ file: string }, "file">): string {
  return `${STREETKIT_BASE}/${asset.file}`;
}