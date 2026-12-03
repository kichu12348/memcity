/**
 * HTTP/JSON types and client. Mirrors `docs/api-contract.json` exactly:
 * camelCase keys, addresses and sizes as lowercase `0x` hex strings,
 * layout coordinates as plain numbers (meters, glTF Y-up).
 */

/** Lowercase `0x`-prefixed hex string (u64 on the Rust side). */
export type Hex = string;

export type SectionType = "code" | "rodata" | "data" | "other";
export type FunctionRole = "entry" | "export" | "ruin" | "function";
export type FunctionSource = "symbol" | "exception_table" | "export" | "entry";

export interface Section {
  name: string;
  vaddr: Hex;
  vsize: Hex;
  fileOffset: Hex;
  fileSize: Hex;
  sectionType: SectionType;
  flags: { r: boolean; w: boolean; x: boolean };
}

export interface FunctionRecord {
  addr: Hex;
  size: Hex;
  rawName: string;
  demangledName: string;
  sectionIndex: number;
  role: FunctionRole;
  entropy: number;
  source: FunctionSource;
}

export interface StringRecord {
  addr: Hex;
  sectionIndex: number;
  text: string;
  truncated: boolean;
}

export interface Vec3 {
  x: number;
  y: number;
  z: number;
}

export interface Rect {
  /** Min corner X. */
  x: number;
  /** Min corner Z. */
  z: number;
  /** Extent along X. */
  width: number;
  /** Extent along Z. */
  depth: number;
}

export interface District {
  sectionIndex: number;
  rect: Rect;
  label: string;
  sectionType: SectionType;
  tint: [number, number, number];
  special: boolean;
}

export interface Building {
  funcIndex: number | null;
  stringIndex: number | null;
  archetype: string;
  pos: Vec3;
  rotY: number;
  yScale: number;
  litFraction: number;
}

export interface StackedBuilding {
  funcIndex: number;
  base: Vec3;
  nMid: number;
  litFraction: number;
}

export interface PropInstance {
  name: string;
  pos: Vec3;
  rotY: number;
}

/** `road_straight` (runs along X at rotY 0, along Z at rotY pi/2) or `road_cross` (intersection). */
export type RoadKind = "straight" | "cross";

/** One 6 m x 6 m road tile, centered on `pos` (y = 0), snapped to the 6 m lattice. */
export interface RoadTile {
  kind: RoadKind;
  pos: Vec3;
  rotY: number;
}

export interface Layout {
  districts: District[];
  buildings: Building[];
  stacks: StackedBuilding[];
  props: PropInstance[];
  roads: RoadTile[];
}

export interface CityJson {
  sections: Section[];
  functions: FunctionRecord[];
  /** Functions found in the binary. Larger than `functions.length` when only the largest are shown. */
  functionsTotal: number;
  strings: StringRecord[];
  stringsTotal: number;
  warnings: number;
  entryAddr: Hex | null;
  layout: Layout;
  llmAvailable: boolean;
}

export interface Instruction {
  addr: Hex;
  /** Lowercase hex, no spaces. */
  bytes: string;
  text: string;
}

export interface CallTarget {
  addr: Hex;
  isKnownFunction: boolean;
  name: string | null;
}

export interface DisasmResponse {
  addr: Hex;
  size: Hex;
  truncated: boolean;
  decodedBytes: number;
  instructions: Instruction[];
  callTargets: CallTarget[];
}

export interface ExplainResponse {
  addr: Hex;
  text: string;
  cached: boolean;
}

export interface ErrorBody {
  error: { code: string; message: string };
}

/** Thrown by the API client; carries the server's Error_Body message when present. */
export class ApiError extends Error {
  readonly status: number;
  readonly code: string;
  readonly path: string;

  constructor(path: string, status: number, code: string, message: string) {
    super(message);
    this.name = "ApiError";
    this.path = path;
    this.status = status;
    this.code = code;
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function isErrorBody(value: unknown): value is ErrorBody {
  if (!isRecord(value)) return false;
  const err = value["error"];
  if (!isRecord(err)) return false;
  return typeof err["code"] === "string" && typeof err["message"] === "string";
}

/** Message of an Error_Body, or `undefined` when the value is not one. */
export function errorBodyMessage(value: unknown): string | undefined {
  return isErrorBody(value) ? value.error.message : undefined;
}

/** Human readable message for any thrown value (prefers the Error_Body message). */
export function errorMessage(err: unknown): string {
  if (err instanceof Error) return err.message;
  if (typeof err === "string") return err;
  return "Unknown error";
}

const HEX_RE = /^0x[0-9a-f]+$/;

export function isHexAddr(value: string): boolean {
  return HEX_RE.test(value);
}

/** Parses a lowercase `0x` hex string into a bigint. Throws on malformed input. */
export function parseHex(value: string): bigint {
  if (!isHexAddr(value)) {
    throw new Error(`Invalid hex value: ${value}`);
  }
  return BigInt(value);
}

/** Formats a non-negative bigint as a lowercase `0x` hex string. */
export function formatHex(value: bigint): Hex {
  return `0x${value.toString(16)}`;
}

/** Size in bytes (display / sorting only); `NaN`-free: returns 0 for malformed input. */
export function sizeBytes(size: Hex): number {
  return isHexAddr(size) ? Number(BigInt(size)) : 0;
}

export function formatSize(size: Hex): string {
  const n = sizeBytes(size);
  if (n >= 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(2)} MiB (${size})`;
  if (n >= 1024) return `${(n / 1024).toFixed(1)} KiB (${size})`;
  return `${String(n)} B (${size})`;
}

export type FetchLike = (input: string, init?: RequestInit) => Promise<Response>;

async function readJson(res: Response): Promise<unknown> {
  const text = await res.text();
  if (text.length === 0) return undefined;
  try {
    return JSON.parse(text) as unknown;
  } catch {
    return undefined;
  }
}

async function requestJson(
  path: string,
  init: RequestInit | undefined,
  fetchImpl: FetchLike,
): Promise<unknown> {
  let res: Response;
  try {
    res = await fetchImpl(path, init);
  } catch (err) {
    throw new ApiError(path, 0, "network", `Request to ${path} failed: ${errorMessage(err)}`);
  }
  const body = await readJson(res);
  if (!res.ok) {
    if (isErrorBody(body)) {
      throw new ApiError(path, res.status, body.error.code, body.error.message);
    }
    throw new ApiError(path, res.status, "http_error", `${path} returned HTTP ${String(res.status)}`);
  }
  if (body === undefined) {
    throw new ApiError(path, res.status, "bad_json", `${path} returned an empty or invalid JSON body`);
  }
  return body;
}

function isCityJson(value: unknown): value is CityJson {
  if (!isRecord(value)) return false;
  const layout = value["layout"];
  return (
    Array.isArray(value["sections"]) &&
    Array.isArray(value["functions"]) &&
    Array.isArray(value["strings"]) &&
    typeof value["llmAvailable"] === "boolean" &&
    isRecord(layout) &&
    Array.isArray(layout["districts"]) &&
    Array.isArray(layout["buildings"]) &&
    Array.isArray(layout["stacks"]) &&
    Array.isArray(layout["props"]) &&
    Array.isArray(layout["roads"]) &&
    typeof value["functionsTotal"] === "number"
  );
}

function isDisasm(value: unknown): value is DisasmResponse {
  return (
    isRecord(value) &&
    typeof value["addr"] === "string" &&
    Array.isArray(value["instructions"]) &&
    Array.isArray(value["callTargets"])
  );
}

function isExplain(value: unknown): value is ExplainResponse {
  return isRecord(value) && typeof value["addr"] === "string" && typeof value["text"] === "string";
}

export const CITY_PATH = "/api/city";

export async function fetchCity(fetchImpl: FetchLike = globalThis.fetch.bind(globalThis)): Promise<CityJson> {
  const body = await requestJson(CITY_PATH, undefined, fetchImpl);
  if (!isCityJson(body)) {
    throw new ApiError(CITY_PATH, 200, "bad_shape", `${CITY_PATH} returned an unexpected JSON shape`);
  }
  return body;
}

export function disasmPath(addr: Hex): string {
  return `/api/function/${encodeURIComponent(addr)}/disasm`;
}

export function explainPath(addr: Hex): string {
  return `/api/function/${encodeURIComponent(addr)}/explain`;
}

export async function fetchDisasm(
  addr: Hex,
  fetchImpl: FetchLike = globalThis.fetch.bind(globalThis),
): Promise<DisasmResponse> {
  const path = disasmPath(addr);
  const body = await requestJson(path, undefined, fetchImpl);
  if (!isDisasm(body)) {
    throw new ApiError(path, 200, "bad_shape", `${path} returned an unexpected JSON shape`);
  }
  return body;
}

/** Sends `POST /api/function/{addr}/explain`. Call only from a user click on the Explain button. */
export async function postExplain(
  addr: Hex,
  fetchImpl: FetchLike = globalThis.fetch.bind(globalThis),
): Promise<ExplainResponse> {
  const path = explainPath(addr);
  const body = await requestJson(path, { method: "POST" }, fetchImpl);
  if (!isExplain(body)) {
    throw new ApiError(path, 200, "bad_shape", `${path} returned an unexpected JSON shape`);
  }
  return body;
}
