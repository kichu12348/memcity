/**
 * Quality_Setting (High / Low / Off) and the post-processing pipeline.
 *  - High: UnrealBloomPass + shadows
 *  - Low:  UnrealBloomPass, no shadows
 *  - Off:  neither
 * The setting is persisted in `localStorage` and applied live (no reload).
 */
import type { Camera, DirectionalLight, Scene, WebGLRenderer } from "three";
import { Vector2 } from "three";
import { EffectComposer } from "three/addons/postprocessing/EffectComposer.js";
import { OutputPass } from "three/addons/postprocessing/OutputPass.js";
import { RenderPass } from "three/addons/postprocessing/RenderPass.js";
import { UnrealBloomPass } from "three/addons/postprocessing/UnrealBloomPass.js";
import { isMesh } from "./meshGuard";

export type Quality = "High" | "Low" | "Off";

export const QUALITY_LEVELS: readonly Quality[] = ["High", "Low", "Off"];
export const DEFAULT_QUALITY: Quality = "High";
export const QUALITY_STORAGE_KEY = "memcity.quality";

export interface QualityPreset {
  bloom: boolean;
  shadows: boolean;
}

export const QUALITY_PRESETS: Readonly<Record<Quality, QualityPreset>> = {
  High: { bloom: true, shadows: true },
  Low: { bloom: true, shadows: false },
  Off: { bloom: false, shadows: false },
};

/**
 * Luminance (linear HDR) above which pixels bloom. Lit windows, lamps, wisps, the
 * selected building and Call_Roads are emissive with HDR intensity above this value;
 * the dim directional light keeps lit bodies well below it.
 */
export const BLOOM_THRESHOLD = 1.0;
export const BLOOM_STRENGTH = 0.85;
export const BLOOM_RADIUS = 0.55;

export function isQuality(value: unknown): value is Quality {
  return typeof value === "string" && (QUALITY_LEVELS as readonly string[]).includes(value);
}

/** Minimal `Storage` subset so tests can inject an in-memory store. */
export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

export function loadQuality(storage: StorageLike | undefined): Quality {
  try {
    const raw = storage?.getItem(QUALITY_STORAGE_KEY);
    return isQuality(raw) ? raw : DEFAULT_QUALITY;
  } catch {
    return DEFAULT_QUALITY;
  }
}

export function saveQuality(storage: StorageLike | undefined, quality: Quality): void {
  try {
    storage?.setItem(QUALITY_STORAGE_KEY, quality);
  } catch {
    // Storage may be unavailable (private mode); the setting still applies for this session.
  }
}

/** Something whose bloom and shadow flags can be switched live. */
export interface QualityTarget {
  setBloom(enabled: boolean): void;
  setShadows(enabled: boolean): void;
}

/** Applies a preset to `target`. */
export function applyQuality(target: QualityTarget, quality: Quality): QualityPreset {
  const preset = QUALITY_PRESETS[quality];
  target.setBloom(preset.bloom);
  target.setShadows(preset.shadows);
  return preset;
}

/** Holds the current setting, persists changes and notifies listeners. */
export class QualityController {
  private current: Quality;
  private readonly listeners: ((q: Quality) => void)[] = [];

  constructor(
    private readonly target: QualityTarget,
    private readonly storage: StorageLike | undefined,
  ) {
    this.current = loadQuality(storage);
    applyQuality(target, this.current);
  }

  get quality(): Quality {
    return this.current;
  }

  onChange(listener: (q: Quality) => void): void {
    this.listeners.push(listener);
  }

  set(quality: Quality): void {
    this.current = quality;
    applyQuality(this.target, quality);
    saveQuality(this.storage, quality);
    for (const l of this.listeners) l(quality);
  }
}

/** EffectComposer pipeline (render -> bloom -> output) with a direct-render path when bloom is off. */
export class RenderPipeline implements QualityTarget {
  private readonly composer: EffectComposer;
  private readonly bloomPass: UnrealBloomPass;
  private bloom = true;
  private shadows = false;

  constructor(
    private readonly renderer: WebGLRenderer,
    private readonly scene: Scene,
    private readonly camera: Camera,
    private readonly sun: DirectionalLight,
  ) {
    const size = renderer.getSize(new Vector2());
    this.composer = new EffectComposer(renderer, undefined);
    this.composer.addPass(new RenderPass(scene, camera));
    this.bloomPass = new UnrealBloomPass(size, BLOOM_STRENGTH, BLOOM_RADIUS, BLOOM_THRESHOLD);
    this.composer.addPass(this.bloomPass);
    this.composer.addPass(new OutputPass());
  }

  get bloomEnabled(): boolean {
    return this.bloom;
  }

  get shadowsEnabled(): boolean {
    return this.shadows;
  }

  setBloom(enabled: boolean): void {
    this.bloom = enabled;
    this.bloomPass.enabled = enabled;
  }

  setShadows(enabled: boolean): void {
    if (this.shadows === enabled && this.renderer.shadowMap.enabled === enabled) return;
    this.shadows = enabled;
    this.renderer.shadowMap.enabled = enabled;
    this.sun.castShadow = enabled;
    // Shader programs depend on the shadow-map flag, so materials must recompile.
    this.scene.traverse((obj) => {
      if (!isMesh(obj)) return;
      const mats = Array.isArray(obj.material) ? obj.material : [obj.material];
      for (const m of mats) m.needsUpdate = true;
    });
  }

  setSize(width: number, height: number, pixelRatio: number): void {
    this.renderer.setPixelRatio(pixelRatio);
    this.renderer.setSize(width, height, false);
    this.composer.setPixelRatio(pixelRatio);
    this.composer.setSize(width, height);
  }

  render(deltaSeconds: number): void {
    if (this.bloom) {
      this.composer.render(deltaSeconds);
    } else {
      this.renderer.render(this.scene, this.camera);
    }
  }
}
