/**
 * Third-person chase camera for the car: behind and slightly above, smoothed, with mouse-drag
 * look-around that relaxes back behind the car when released.
 */
import type { PerspectiveCamera } from "three";
import { Vector3 } from "three";
import type { CarState } from "./carDynamics";
import { approach, forwardOf } from "./carDynamics";

export const CHASE_DISTANCE = 12;
export const CHASE_ELEVATION = 0.3;
export const CHASE_LOOK_AHEAD = 7;

export interface ChaseOffsets {
  yaw: number;
  pitch: number;
}

/** Ideal camera position for the car state and look-around offsets (pure; used by tests). */
export function chasePosition(s: Pick<CarState, "x" | "y" | "z" | "yaw" | "speed">, o: ChaseOffsets, out: Vector3): Vector3 {
  const a = s.yaw + o.yaw;
  const el = Math.min(Math.max(CHASE_ELEVATION + o.pitch, 0.04), 1.3);
  const dist = CHASE_DISTANCE + Math.min(Math.abs(s.speed), 40) * 0.06;
  // The camera sits opposite the forward vector (-sin a, -cos a).
  return out.set(
    s.x + Math.sin(a) * Math.cos(el) * dist,
    s.y + 1.6 + Math.sin(el) * dist,
    s.z + Math.cos(a) * Math.cos(el) * dist,
  );
}

export class ChaseCamera {
  private offsets: ChaseOffsets = { yaw: 0, pitch: 0 };
  private idle = 0;
  private dragging = false;
  private active = false;
  private readonly want = new Vector3();
  private readonly look = new Vector3();
  private readonly lookWant = new Vector3();
  private readonly cleanup: (() => void)[] = [];

  constructor(
    private readonly camera: PerspectiveCamera,
    canvas: HTMLElement,
  ) {
    let lastX = 0;
    let lastY = 0;
    const onDown = (e: PointerEvent): void => {
      if (!this.active || e.button !== 0) return;
      this.dragging = true;
      lastX = e.clientX;
      lastY = e.clientY;
    };
    const onMove = (e: PointerEvent): void => {
      if (!this.dragging) return;
      this.offsets.yaw -= (e.clientX - lastX) * 0.006;
      this.offsets.pitch += (e.clientY - lastY) * 0.004;
      this.offsets.pitch = Math.min(Math.max(this.offsets.pitch, -0.25), 1);
      lastX = e.clientX;
      lastY = e.clientY;
      this.idle = 0;
    };
    const onUp = (): void => {
      this.dragging = false;
    };
    canvas.addEventListener("pointerdown", onDown);
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("blur", onUp);
    this.cleanup.push(() => {
      canvas.removeEventListener("pointerdown", onDown);
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("blur", onUp);
    });
  }

  get isActive(): boolean {
    return this.active;
  }

  setActive(active: boolean): void {
    this.active = active;
    this.dragging = false;
    this.offsets = { yaw: 0, pitch: 0 };
  }

  /** Starts chasing from the current camera pose, which was looking at `from`; the camera swoops in. */
  begin(from: Vector3): void {
    this.look.copy(from);
    this.idle = 0;
  }

  /** Jumps the camera to its ideal place (no smoothing). */
  snap(s: CarState): void {
    chasePosition(s, this.offsets, this.want);
    this.camera.position.copy(this.want);
    this.aim(s);
    this.look.copy(this.lookWant);
    this.camera.lookAt(this.look);
  }

  private aim(s: CarState): void {
    const f = forwardOf(s.yaw);
    this.lookWant.set(s.x + f.x * CHASE_LOOK_AHEAD, s.y + 1.8, s.z + f.z * CHASE_LOOK_AHEAD);
  }

  update(s: CarState, dt: number): void {
    if (!this.active) return;
    if (!this.dragging) {
      this.idle += dt;
      if (this.idle > 1.5) {
        this.offsets.yaw = approach(this.offsets.yaw, 0, 1.6, dt);
        this.offsets.pitch = approach(this.offsets.pitch, 0, 1.6, dt);
      }
    }
    chasePosition(s, this.offsets, this.want);
    const k = this.dragging ? 25 : 7;
    this.camera.position.x = approach(this.camera.position.x, this.want.x, k, dt);
    this.camera.position.y = approach(this.camera.position.y, this.want.y, k, dt);
    this.camera.position.z = approach(this.camera.position.z, this.want.z, k, dt);
    this.camera.position.y = Math.max(this.camera.position.y, 1.2);
    this.aim(s);
    this.look.x = approach(this.look.x, this.lookWant.x, 10, dt);
    this.look.y = approach(this.look.y, this.lookWant.y, 10, dt);
    this.look.z = approach(this.look.z, this.lookWant.z, 10, dt);
    this.camera.lookAt(this.look);
  }

  dispose(): void {
    for (const c of this.cleanup) c();
    this.cleanup.length = 0;
  }
}