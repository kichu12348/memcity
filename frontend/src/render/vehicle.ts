/**
 * The Frankenstein hot rod (`vehicle_frankenrod.glb`): the loaded scene, its `AnimationMixer`
 * with the `WingFold` / `WingFlap` clips, and the spooky lights it carries.
 *
 * Nothing here is procedural geometry: the car is exactly the shipped model.
 *
 * Wing state machine (see `WingAnimator`):
 *  - grounded: `WingFold`, played once and clamped at its last frame (wings stay folded);
 *  - airborne / flying / cruising: cross-fade to the looping `WingFlap` over 0.35 s;
 *  - landing: cross-fade back to `WingFold` over 0.35 s.
 */
import type { AnimationAction, AnimationClip, Object3D } from "three";
import {
  AnimationMixer,
  Group,
  LoopOnce,
  LoopRepeat,
  Mesh,
  MeshStandardMaterial,
  PointLight,
  SpotLight,
} from "three";
import type { LoadedVehicle } from "../assets/loader";
import { approach } from "./carDynamics";
import type { CarState, WingState } from "./carDynamics";

export const WING_CROSSFADE_SECONDS = 0.35;
/** `WingFlap` plays at this speed normally and at `FLAP_FAST_SCALE` when ascending or boosting. */
export const FLAP_NORMAL_SCALE = 1;
export const FLAP_FAST_SCALE = 1.7;

/** Pumpkin-amber headlight. */
export const HEADLIGHT_COLOR = 0xffaa44;
/** Ectoplasm-green underglow. */
export const ECTO_COLOR = 0x2eff55;

/** In-memory albedo multiplier for the car's painted materials (the shipped albedo is very dark). */
export const CAR_ALBEDO_BOOST = 2.2;

/** Drives the two wing clips of one vehicle. */
export class WingAnimator {
  readonly mixer: AnimationMixer;
  readonly fold: AnimationAction;
  readonly flap: AnimationAction;
  private current: WingState = "fold";
  private flapScale = FLAP_NORMAL_SCALE;
  private targetScale = FLAP_NORMAL_SCALE;

  constructor(root: Object3D, foldClip: AnimationClip, flapClip: AnimationClip) {
    this.mixer = new AnimationMixer(root);
    this.fold = this.mixer.clipAction(foldClip);
    this.fold.setLoop(LoopOnce, 1);
    this.fold.clampWhenFinished = true;
    this.flap = this.mixer.clipAction(flapClip);
    this.flap.setLoop(LoopRepeat, Infinity);
    // Start folded: play the fold clip to its end (clamped).
    this.fold.play();
  }

  get state(): WingState {
    return this.current;
  }

  /** Cross-fades to `next` over `WING_CROSSFADE_SECONDS`. No-op when already there. */
  setState(next: WingState): void {
    if (next === this.current) return;
    const from = next === "flap" ? this.fold : this.flap;
    const to = next === "flap" ? this.flap : this.fold;
    to.reset();
    to.play();
    from.crossFadeTo(to, WING_CROSSFADE_SECONDS, false);
    this.current = next;
  }

  /** Flaps faster while ascending or boosting. */
  setExerting(exerting: boolean): void {
    this.targetScale = exerting ? FLAP_FAST_SCALE : FLAP_NORMAL_SCALE;
  }

  /** Call every frame. */
  update(dt: number): void {
    this.flapScale = approach(this.flapScale, this.targetScale, 6, dt);
    this.flap.timeScale = this.flapScale;
    this.mixer.update(dt);
  }
}

export class FrankenCar {
  /** World transform of the car. Add this to the scene. */
  readonly root = new Group();
  readonly model: Group;
  readonly wings: WingAnimator;
  readonly headlight: SpotLight;
  readonly ecto: PointLight;

  constructor(vehicle: LoadedVehicle) {
    this.root.name = "frankenrod";
    this.model = vehicle.scene;
    this.model.traverse((obj) => {
      if (obj instanceof Mesh) {
        obj.castShadow = true;
        obj.receiveShadow = true;
        // Wings animate outside the mesh's rest bounds; never cull the car by its bind pose.
        obj.frustumCulled = false;
        const materials: unknown = obj.material;
        for (const m of Array.isArray(materials) ? (materials as unknown[]) : [materials]) {
          if (m instanceof MeshStandardMaterial && (m.name === "car_body" || m.name === "car_trim")) {
            m.color.multiplyScalar(CAR_ALBEDO_BOOST);
          }
        }
      }
    });
    this.root.add(this.model);
    this.wings = new WingAnimator(this.model, vehicle.foldClip, vehicle.flapClip);

    // Forward-facing warm headlight at the nose (the car faces -Z).
    this.headlight = new SpotLight(HEADLIGHT_COLOR, 700, 80, 0.45, 0.7, 1.5);
    this.headlight.position.set(0, 0.95, -1.7);
    this.headlight.target.position.set(0, 0.1, -30);
    this.root.add(this.headlight);
    this.root.add(this.headlight.target);

    // Subtle ectoplasm glow under the hull.
    this.ecto = new PointLight(ECTO_COLOR, 25, 14, 2);
    this.ecto.position.set(0, 0.2, 0);
    this.root.add(this.ecto);
  }

  /** Places the car. Euler order YXZ: yaw, then pitch, then roll. */
  setPose(s: CarState): void {
    this.root.position.set(s.x, s.y, s.z);
    this.root.rotation.set(s.pitch, s.yaw, s.roll, "YXZ");
  }

  /** Advances the wing animation; call `mixer.update(delta)` through here every frame. */
  update(dt: number, wing: WingState, exerting: boolean): void {
    this.wings.setState(wing);
    this.wings.setExerting(exerting);
    this.wings.update(dt);
  }
}
