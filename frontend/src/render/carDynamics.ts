/**
 * Flight and driving model of the Frankenrod. Pure math (no three.js scene objects), so it is
 * unit-tested directly.
 *
 * The car faces -Z in its own frame (glTF forward). With yaw `a` about +Y, the forward vector is
 * `(-sin a, 0, -cos a)`. Positive steer turns left (yaw grows), as seen from above.
 */

export type CarMode = "drive" | "fly";

export interface CarState {
  x: number;
  y: number;
  z: number;
  /** Radians about +Y. */
  yaw: number;
  /** Nose up is positive. */
  pitch: number;
  /** Positive lifts the car's right side (a right turn banks to a negative roll). */
  roll: number;
  /** Signed forward speed in m/s. */
  speed: number;
  /** Vertical speed in m/s. */
  vy: number;
}

export interface CarInput {
  /** -1 (brake / reverse) .. 1 (accelerate). */
  throttle: number;
  /** -1 (right) .. 1 (left). */
  steer: number;
  /** -1 (descend) .. 1 (ascend). Only used in fly mode. */
  climb: number;
  boost: boolean;
}

export const IDLE_INPUT: CarInput = { throttle: 0, steer: 0, climb: 0, boost: false };

export interface CarLimits {
  minX: number;
  maxX: number;
  minZ: number;
  maxZ: number;
  /** Highest altitude in meters. */
  ceiling: number;
}

/** Height of the road surface the car stands on (roads are lifted 0.06 m). */
export const GROUND_Y = 0.06;
/** The car counts as airborne above this height (m). */
export const AIRBORNE_Y = GROUND_Y + 0.6;
export const MAX_SPEED = 34;
export const BOOST_SPEED = 64;
export const REVERSE_SPEED = 12;
const ACCEL = 26;
const BRAKE = 44;
const GROUND_DRAG = 0.9;
const AIR_DRAG = 0.35;
const CLIMB_RATE = 16;
const BOOST_CLIMB_RATE = 28;
const SINK_RATE = 11;

export function newCarState(x: number, z: number, yaw: number): CarState {
  return { x, y: GROUND_Y, z, yaw, pitch: 0, roll: 0, speed: 0, vy: 0 };
}

export function forwardOf(yaw: number): { x: number; z: number } {
  return { x: -Math.sin(yaw), z: -Math.cos(yaw) };
}

export function isAirborne(s: Pick<CarState, "y">): boolean {
  return s.y > AIRBORNE_Y;
}

export type WingState = "fold" | "flap";

/**
 * Wings flap while cruising, while the car is in the air, and in fly mode until the car has
 * landed (so choosing Fly spreads the wings at once). They fold on the ground otherwise.
 *
 * `landed` is true once the car has touched down in the current fly session.
 */
export function wingStateFor(mode: CarMode, state: Pick<CarState, "y">, cruising: boolean, landed = false): WingState {
  if (cruising || isAirborne(state)) return "flap";
  return mode === "fly" && !landed ? "flap" : "fold";
}
/** True when the car is climbing or boosting (wing flaps speed up). */
export function isExerting(input: CarInput, state: Pick<CarState, "vy">): boolean {
  return input.boost || input.climb > 0 || state.vy > 2;
}

const clamp = (v: number, lo: number, hi: number): number => Math.min(Math.max(v, lo), hi);
/** Frame-rate independent approach of `current` to `target`. */
export const approach = (current: number, target: number, rate: number, dt: number): number =>
  current + (target - current) * (1 - Math.exp(-rate * dt));

/** Advances the car by `dt` seconds (clamped to 0.1 s). Mutates `s`. */
export function stepCar(s: CarState, input: CarInput, mode: CarMode, dt: number, limits?: CarLimits): void {
  const h = clamp(dt, 0, 0.1);
  if (h === 0) return;
  const top = input.boost ? BOOST_SPEED : MAX_SPEED;

  // Longitudinal speed.
  if (input.throttle > 0) {
    s.speed += ACCEL * (input.boost ? 1.8 : 1) * input.throttle * h;
  } else if (input.throttle < 0) {
    s.speed -= (s.speed > 0 ? BRAKE : ACCEL * 0.6) * -input.throttle * h;
  } else {
    s.speed = approach(s.speed, 0, mode === "fly" ? AIR_DRAG : GROUND_DRAG, h);
  }
  s.speed = clamp(s.speed, -REVERSE_SPEED, top);
  if (input.throttle > 0 && s.speed > MAX_SPEED && !input.boost) s.speed = approach(s.speed, MAX_SPEED, 2, h);

  // Steering needs motion; reversing mirrors the turn.
  const steerPower = clamp(Math.abs(s.speed) / 9, 0, 1) * Math.sign(s.speed);
  const yawRate = input.steer * (mode === "fly" ? 1.25 : 1.6) * steerPower;
  s.yaw += yawRate * h;

  // Vertical motion.
  if (mode === "fly") {
    const rate = input.boost ? BOOST_CLIMB_RATE : CLIMB_RATE;
    s.vy = approach(s.vy, input.climb * rate, 3.5, h);
  } else if (s.y > GROUND_Y) {
    s.vy = approach(s.vy, -SINK_RATE, 4, h);
  } else {
    s.vy = 0;
  }
  s.y += s.vy * h;
  if (s.y <= GROUND_Y) {
    s.y = GROUND_Y;
    if (s.vy < 0) s.vy = 0;
  }

  // Planar motion.
  const f = forwardOf(s.yaw);
  s.x += f.x * s.speed * h;
  s.z += f.z * s.speed * h;

  if (limits) {
    s.x = clamp(s.x, limits.minX, limits.maxX);
    s.z = clamp(s.z, limits.minZ, limits.maxZ);
    if (s.y > limits.ceiling) {
      s.y = limits.ceiling;
      if (s.vy > 0) s.vy = 0;
    }
  }

  // Attitude: bank into turns, nose follows the climb.
  const speedFactor = clamp(Math.abs(s.speed) / MAX_SPEED, 0.15, 1.2);
  const bank = (mode === "fly" ? 0.6 : 0.4) * speedFactor;
  s.roll = approach(s.roll, input.steer * bank * Math.sign(s.speed || 1), 5, h);
  const pitchTarget = clamp(Math.atan2(s.vy, Math.max(Math.abs(s.speed), 8)), -0.5, 0.5);
  s.pitch = approach(s.pitch, pitchTarget, 4, h);
}
