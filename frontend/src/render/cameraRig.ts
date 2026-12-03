/**
 * Camera navigation: OrbitControls (mouse) plus a WASD fly mode that moves the camera
 * and the orbit target together. Fly keys are ignored while a text field has focus.
 * `focusOn` animates the camera to a building.
 */
import type { PerspectiveCamera } from "three";
import { Vector3 } from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import type { Bounds } from "./bounds";

export type FlyKey = "forward" | "back" | "left" | "right" | "up" | "down";

const KEY_MAP: Readonly<Record<string, FlyKey>> = {
  KeyW: "forward",
  KeyS: "back",
  KeyA: "left",
  KeyD: "right",
  KeyE: "up",
  KeyQ: "down",
};

/** True when keyboard input belongs to a text field (Search_Box etc.), not the fly controls. */
export function isTypingTarget(el: Element | null): boolean {
  if (!el) return false;
  const tag = el.tagName.toLowerCase();
  if (tag === "input" || tag === "textarea" || tag === "select") return true;
  return el instanceof HTMLElement && el.isContentEditable;
}

/** Maps a `KeyboardEvent.code` to a fly key, or `undefined`. */
export function flyKeyFor(code: string): FlyKey | undefined {
  return KEY_MAP[code];
}

/** Velocity (m/s) for the pressed keys; `forward`/`right` are unit vectors in world space. */
export function flyVelocity(
  pressed: ReadonlySet<FlyKey>,
  forward: Vector3,
  right: Vector3,
  speed: number,
): Vector3 {
  const v = new Vector3();
  if (pressed.has("forward")) v.add(forward);
  if (pressed.has("back")) v.sub(forward);
  if (pressed.has("right")) v.add(right);
  if (pressed.has("left")) v.sub(right);
  if (pressed.has("up")) v.y += 1;
  if (pressed.has("down")) v.y -= 1;
  if (v.lengthSq() > 0) v.normalize().multiplyScalar(speed);
  return v;
}

interface Tween {
  t: number;
  duration: number;
  fromTarget: Vector3;
  toTarget: Vector3;
  fromPos: Vector3;
  toPos: Vector3;
}

const easeInOut = (t: number): number => (t < 0.5 ? 2 * t * t : 1 - Math.pow(-2 * t + 2, 2) / 2);

export class CameraRig {
  readonly controls: OrbitControls;
  private readonly pressed = new Set<FlyKey>();
  private fast = false;
  private keysEnabled = true;
  private tween: Tween | undefined;
  private readonly cleanup: (() => void)[] = [];
  private readonly fwd = new Vector3();
  private readonly right = new Vector3();

  constructor(
    private readonly camera: PerspectiveCamera,
    domElement: HTMLElement,
    private readonly extent: number,
    center: { x: number; z: number },
  ) {
    this.controls = new OrbitControls(camera, domElement);
    this.controls.enableDamping = true;
    this.controls.dampingFactor = 0.08;
    this.controls.maxPolarAngle = Math.PI * 0.495;
    this.controls.minDistance = 4;
    this.controls.maxDistance = Math.max(extent * 3, 400);
    this.controls.target.set(center.x, 0, center.z);
    this.controls.update();
    // A user drag cancels any running camera animation.
    const cancel = (): void => {
      this.tween = undefined;
    };
    this.controls.addEventListener("start", cancel);
    this.cleanup.push(() => {
      this.controls.removeEventListener("start", cancel);
    });

    const onKeyDown = (e: KeyboardEvent): void => {
      if (!this.keysEnabled) return;
      if (isTypingTarget(document.activeElement) || e.ctrlKey || e.metaKey || e.altKey) return;
      if (e.code === "ShiftLeft" || e.code === "ShiftRight") this.fast = true;
      const key = flyKeyFor(e.code);
      if (key) {
        this.pressed.add(key);
        this.tween = undefined;
      }
    };
    const onKeyUp = (e: KeyboardEvent): void => {
      if (e.code === "ShiftLeft" || e.code === "ShiftRight") this.fast = false;
      const key = flyKeyFor(e.code);
      if (key) this.pressed.delete(key);
    };
    const onBlur = (): void => {
      this.pressed.clear();
      this.fast = false;
    };
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("keyup", onKeyUp);
    window.addEventListener("blur", onBlur);
    this.cleanup.push(() => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("keyup", onKeyUp);
      window.removeEventListener("blur", onBlur);
    });
  }

  get target(): Vector3 {
    return this.controls.target;
  }

  /**
   * Orbit mode on/off. When off (Drive / Fly), the mouse orbit and the free-fly keys are inert so
   * the car controls own the camera and the W/A/S/D/E/Q keys.
   */
  setEnabled(enabled: boolean): void {
    this.controls.enabled = enabled;
    this.keysEnabled = enabled;
    this.tween = undefined;
    if (!enabled) {
      this.pressed.clear();
      this.fast = false;
    }
  }

  /** Hands the camera back to orbit mode, looking at `(x, y, z)` from where the camera is now. */
  resumeAt(x: number, y: number, z: number): void {
    this.controls.target.set(x, y, z);
    this.controls.update();
  }

  /**
   * The default view: a dramatic low-angle look across the skyline from just outside the
   * south-west edge of the city, a little above the roofs of the tallest towers, instead of a flat
   * top-down map. `focus` is the downtown (the tallest buildings), `bounds` the city rectangle.
   */
  skylineView(focus: { x: number; z: number; topY: number }, bounds: Bounds): void {
    const azimuth = Math.PI * 0.2;
    const dx = -Math.sin(azimuth);
    const dz = Math.cos(azimuth);
    // Distance along the view ray to leave the city, so the camera is not among the towers.
    const tx = dx < 0 ? (focus.x - bounds.minX) / -dx : (bounds.maxX - focus.x) / dx;
    const tz = dz < 0 ? (focus.z - bounds.minZ) / -dz : (bounds.maxZ - focus.z) / dz;
    const dist = Math.min(Math.max(Math.min(tx, tz) + 70, 110), 1500);
    this.tween = undefined;
    this.controls.target.set(focus.x, Math.max(focus.topY * 0.5, 10), focus.z);
    this.camera.position.set(focus.x + dx * dist, Math.max(focus.topY * 1.1, 24), focus.z + dz * dist);
    this.controls.update();
  }
  /** Smoothly moves the orbit target to (x, y, z) at a distance suited to `size` meters. */
  focusOn(x: number, y: number, z: number, size: number): void {
    const toTarget = new Vector3(x, Math.max(y, 0), z);
    const dist = Math.min(Math.max(size * 3.5 + 25, 30), Math.max(this.extent, 60));
    const dir = this.camera.position.clone().sub(this.controls.target);
    if (dir.lengthSq() < 1e-6) dir.set(0, 0.6, 1);
    // Keep the viewing direction but never look from below or straight down.
    dir.y = Math.max(dir.y, dir.length() * 0.25);
    dir.normalize();
    this.tween = {
      t: 0,
      duration: 0.9,
      fromTarget: this.controls.target.clone(),
      toTarget,
      fromPos: this.camera.position.clone(),
      toPos: toTarget.clone().addScaledVector(dir, dist),
    };
  }

  /** Moves the target to a ground position, keeping the camera offset (used by the minimap). */
  moveTo(x: number, z: number): void {
    const offset = this.camera.position.clone().sub(this.controls.target);
    const toTarget = new Vector3(x, 0, z);
    this.tween = {
      t: 0,
      duration: 0.7,
      fromTarget: this.controls.target.clone(),
      toTarget,
      fromPos: this.camera.position.clone(),
      toPos: toTarget.clone().add(offset),
    };
  }

  update(dt: number): void {
    if (this.tween) {
      const tw = this.tween;
      tw.t = Math.min(tw.t + dt / tw.duration, 1);
      const k = easeInOut(tw.t);
      this.controls.target.lerpVectors(tw.fromTarget, tw.toTarget, k);
      this.camera.position.lerpVectors(tw.fromPos, tw.toPos, k);
      if (tw.t >= 1) this.tween = undefined;
    }
    if (this.pressed.size > 0) {
      this.camera.getWorldDirection(this.fwd);
      this.right.crossVectors(this.fwd, this.camera.up).normalize();
      const height = Math.max(this.camera.position.y, 8);
      const speed = Math.min(height * 1.2 + 15, 600) * (this.fast ? 3 : 1);
      const delta = flyVelocity(this.pressed, this.fwd, this.right, speed).multiplyScalar(dt);
      this.camera.position.add(delta);
      this.controls.target.add(delta);
      if (this.camera.position.y < 2) {
        const lift = 2 - this.camera.position.y;
        this.camera.position.y += lift;
        this.controls.target.y += lift;
      }
    }
    this.controls.update();
  }

  dispose(): void {
    for (const c of this.cleanup) c();
    this.cleanup.length = 0;
    this.controls.dispose();
  }
}
