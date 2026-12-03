/**
 * Camera / mode state machine: Orbit (default skyline view), Drive (street-level cruise) and Fly
 * (hotkey F), plus Auto-Cruise (hotkey C). Owns the car state and moves the camera between the
 * orbit rig and the chase camera. Building picking is independent of the mode.
 */
import type { CatmullRomCurve3, PerspectiveCamera, Vector3 } from "three";
import { CruiseDriver } from "./autoCruise";
import type { CarInput, CarLimits, CarMode, CarState } from "./carDynamics";
import {
  GROUND_Y,
  IDLE_INPUT,
  isAirborne,
  isExerting,
  newCarState,
  stepCar,
  wingStateFor,
} from "./carDynamics";
import { CarControls } from "./carControls";
import type { BuildingCollider } from "./carCollision";
import type { CameraRig } from "./cameraRig";
import { isTypingTarget } from "./cameraRig";
import { ChaseCamera } from "./chaseCamera";
import type { SpawnPoint } from "./spawn";
import type { FrankenCar } from "./vehicle";

export type Mode = "orbit" | "drive" | "fly";
export const MODES: readonly Mode[] = ["orbit", "drive", "fly"];

/** Initial vertical speed when Fly is chosen on the ground, so the car visibly takes off. */
const TAKEOFF_VY = 24;

export interface ModeDeps {
  camera: PerspectiveCamera;
  canvas: HTMLElement;
  rig: Pick<CameraRig, "setEnabled" | "resumeAt" | "target">;
  car: Pick<FrankenCar, "setPose" | "update">;
  spawn: SpawnPoint;
  limits: CarLimits;
  /** Walls of the buildings; the car cannot drive through them. Optional. */
  collider?: Pick<BuildingCollider, "resolve">;
  /** Auto-cruise route; without one the cruise is unavailable. */
  route: CatmullRomCurve3 | undefined;
}

export type ModeListener = (mode: Mode, cruising: boolean) => void;

export class ModeController {
  readonly state: CarState;
  readonly controls = new CarControls();
  private current: Mode = "orbit";
  private cruise = false;
  private landed = false;
  private wasAirborne = false;
  private readonly chase: ChaseCamera;
  private readonly driver: CruiseDriver | undefined;
  private readonly listeners: ModeListener[] = [];
  private readonly cleanup: (() => void)[] = [];
  private lastInput: CarInput = IDLE_INPUT;

  constructor(private readonly deps: ModeDeps) {
    this.state = newCarState(deps.spawn.x, deps.spawn.z, deps.spawn.yaw);
    this.chase = new ChaseCamera(deps.camera, deps.canvas);
    this.driver = deps.route ? new CruiseDriver(deps.route) : undefined;
    deps.car.setPose(this.state);

    const onKey = (e: KeyboardEvent): void => {
      if (e.repeat || e.ctrlKey || e.metaKey || e.altKey || isTypingTarget(document.activeElement)) return;
      if (e.code === "KeyF") this.toggleFly();
      else if (e.code === "KeyC") this.toggleCruise();
    };
    window.addEventListener("keydown", onKey);
    this.cleanup.push(() => {
      window.removeEventListener("keydown", onKey);
    });
  }

  get mode(): Mode {
    return this.current;
  }

  get cruising(): boolean {
    return this.cruise;
  }

  /** Whether Auto-Cruise has a route (the city has at least one district). */
  get canCruise(): boolean {
    return this.driver !== undefined;
  }

  onChange(listener: ModeListener): void {
    this.listeners.push(listener);
  }

  private emit(): void {
    for (const l of this.listeners) l(this.current, this.cruise);
  }

  /** What the user is looking at on the ground (shadows, street lights, minimap). */
  focus(out: Vector3): Vector3 {
    if (this.current === "orbit") return out.copy(this.deps.rig.target);
    return out.set(this.state.x, this.state.y, this.state.z);
  }

  setMode(next: Mode): void {
    if (next === this.current) return;
    const prev = this.current;
    this.current = next;
    if (next !== "fly") this.cruise = false;
    const { rig, camera } = this.deps;
    if (next === "orbit") {
      this.chase.setActive(false);
      this.controls.setActive(false);
      rig.setEnabled(true);
      rig.resumeAt(this.state.x, 0, this.state.z);
    } else {
      this.controls.setActive(true);
      if (prev === "orbit") {
        // Swoop from where the orbit camera was looking.
        const from = rig.target.clone();
        rig.setEnabled(false);
        this.chase.setActive(true);
        this.chase.begin(from);
      }
      if (next === "fly") {
        this.landed = false;
        this.wasAirborne = isAirborne(this.state);
        if (!isAirborne(this.state)) this.state.vy = TAKEOFF_VY;
      }
    }
    // Keep the camera above ground whichever way it travels.
    camera.position.y = Math.max(camera.position.y, 1.2);
    this.emit();
  }

  /** F: Orbit/Drive -> Fly; Fly -> Drive (the car glides down and folds its wings on landing). */
  toggleFly(): void {
    this.setMode(this.current === "fly" ? "drive" : "fly");
  }

  /** C: start or stop Auto-Cruise (starts flying first if needed). */
  toggleCruise(): void {
    if (this.cruise) {
      this.cruise = false;
      this.emit();
      return;
    }
    const driver = this.driver;
    if (!driver) return;
    this.setMode("fly");
    this.cruise = true;
    driver.begin(this.state);
    this.emit();
  }

  /** Moves the car to a ground position (minimap click), keeping its altitude when flying. */
  teleport(x: number, z: number): void {
    const { limits } = this.deps;
    this.state.x = Math.min(Math.max(x, limits.minX), limits.maxX);
    this.state.z = Math.min(Math.max(z, limits.minZ), limits.maxZ);
    if (this.current !== "fly") this.state.y = GROUND_Y;
    this.deps.car.setPose(this.state);
    if (this.chase.isActive) this.chase.snap(this.state);
  }

  /** Per-frame update: car physics, wing animation (`mixer.update`), chase camera. */
  update(dt: number): void {
    const carMode: CarMode = this.current === "fly" ? "fly" : "drive";
    const driving = this.current !== "orbit";
    const input = driving && !this.cruise ? this.controls.read() : IDLE_INPUT;
    this.lastInput = input;
    if (this.cruise && this.driver) {
      this.driver.step(this.state, dt);
    } else {
      stepCar(this.state, input, carMode, dt, this.deps.limits);
      this.deps.collider?.resolve(this.state);
    }
    if (this.current === "fly") {
      const air = isAirborne(this.state);
      if (air) this.wasAirborne = true;
      else if (this.wasAirborne) this.landed = true;
    }
    const wing = wingStateFor(carMode, this.state, this.cruise, this.landed);
    this.deps.car.setPose(this.state);
    this.deps.car.update(dt, wing, !this.cruise && isExerting(input, this.state));
    if (driving) this.chase.update(this.state, dt);
  }

  /** Input read by the last `update` (for the HUD and tests). */
  get input(): CarInput {
    return this.lastInput;
  }

  dispose(): void {
    for (const c of this.cleanup) c();
    this.cleanup.length = 0;
    this.chase.dispose();
    this.controls.dispose();
  }
}