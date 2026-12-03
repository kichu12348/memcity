/**
 * Night scene: midnight-navy background, FogExp2, one dim cool-blue directional light
 * and a faint ambient light (intensity <= 0.15). No geometry is created here; the city
 * is built exclusively from loaded `.glb` models in `instancing.ts`.
 */
import {
  ACESFilmicToneMapping,
  AmbientLight,
  Color,
  DirectionalLight,
  FogExp2,
  PerspectiveCamera,
  Scene,
  SRGBColorSpace,
  Vector3,
  WebGLRenderer,
} from "three";
import type { Bounds } from "./bounds";
import { boundsCenter, boundsExtent } from "./bounds";

export const NIGHT_BACKGROUND = 0x090f2b;
export const FOG_COLOR = 0x090f2b;
export const SUN_COLOR = 0x8aa8ff;
export const SUN_INTENSITY = 3.2;
export const AMBIENT_COLOR = 0x4a63a8;
export const AMBIENT_INTENSITY = 0.15;
export const SHADOW_RADIUS = 140;

export interface NightScene {
  renderer: WebGLRenderer;
  scene: Scene;
  camera: PerspectiveCamera;
  sun: DirectionalLight;
  ambient: AmbientLight;
  /** Fog density used for this city size. */
  fogDensity: number;
}

/** Fog density so that the far end of the city fades out regardless of its size. */
export function fogDensityFor(extent: number): number {
  const d = 1.3 / Math.max(extent, 300);
  return Math.min(Math.max(d, 0.0007), 0.004);
}

export function createNightScene(canvas: HTMLCanvasElement, bounds: Bounds): NightScene {
  const extent = Math.max(boundsExtent(bounds), 100);
  const center = boundsCenter(bounds);

  const renderer = new WebGLRenderer({ canvas, antialias: true, powerPreference: "high-performance" });
  renderer.outputColorSpace = SRGBColorSpace;
  renderer.toneMapping = ACESFilmicToneMapping;
  renderer.toneMappingExposure = 1.0;
  renderer.shadowMap.enabled = false;

  const scene = new Scene();
  scene.background = new Color(NIGHT_BACKGROUND);
  const fogDensity = fogDensityFor(extent);
  scene.fog = new FogExp2(FOG_COLOR, fogDensity);

  const ambient = new AmbientLight(AMBIENT_COLOR, AMBIENT_INTENSITY);
  scene.add(ambient);

  const sun = new DirectionalLight(SUN_COLOR, SUN_INTENSITY);
  sun.position.set(center.x - 120, 220, center.z + 90);
  sun.target.position.set(center.x, 0, center.z);
  sun.shadow.mapSize.set(2048, 2048);
  sun.shadow.camera.left = -SHADOW_RADIUS;
  sun.shadow.camera.right = SHADOW_RADIUS;
  sun.shadow.camera.top = SHADOW_RADIUS;
  sun.shadow.camera.bottom = -SHADOW_RADIUS;
  sun.shadow.camera.near = 10;
  sun.shadow.camera.far = 700;
  sun.shadow.bias = -0.0004;
  sun.shadow.normalBias = 0.6;
  scene.add(sun);
  scene.add(sun.target);

  const camera = new PerspectiveCamera(55, 1, 0.5, Math.max(extent * 6, 2000));
  camera.position.set(center.x, extent * 0.28 + 40, bounds.maxZ + extent * 0.22 + 40);
  camera.lookAt(new Vector3(center.x, 0, center.z));

  return { renderer, scene, camera, sun, ambient, fogDensity };
}

const SUN_OFFSET = new Vector3(-120, 220, 90);

/** Keeps the shadow frustum around the point the user is looking at. */
export function followShadowTarget(sun: DirectionalLight, focus: Vector3): void {
  sun.target.position.set(focus.x, 0, focus.z);
  sun.position.set(focus.x + SUN_OFFSET.x, SUN_OFFSET.y, focus.z + SUN_OFFSET.z);
  sun.target.updateMatrixWorld();
}
