import { describe, expect, test } from "bun:test";
import { AnimationClip, Group, Object3D, QuaternionKeyframeTrack } from "three";
import { FLAP_FAST_SCALE, WING_CROSSFADE_SECONDS, WingAnimator } from "./vehicle";

/** A clip that rotates `wing` about X, like the shipped wing clips rotate wing_left / wing_right. */
function setup(): { wing: Object3D; anim: WingAnimator } {
  const root = new Group();
  const wing = new Object3D();
  wing.name = "wing_left";
  root.add(wing);
  const fold = new AnimationClip("WingFold", 1, [
    new QuaternionKeyframeTrack("wing_left.quaternion", [0, 1], [0, 0, 0, 1, 0.7071, 0, 0, 0.7071]),
  ]);
  const flap = new AnimationClip("WingFlap", 1, [
    new QuaternionKeyframeTrack("wing_left.quaternion", [0, 0.5, 1], [0, 0, 0, 1, 0.38, 0, 0, 0.92, 0, 0, 0, 1]),
  ]);
  return { wing, anim: new WingAnimator(root, fold, flap) };
}

function tick(anim: WingAnimator, seconds: number): void {
  for (let t = 0; t < seconds - 1e-9; t += 1 / 60) anim.update(1 / 60);
}

describe("WingAnimator", () => {
  test("starts folded: WingFold plays once and stays clamped at its last frame", () => {
    const { wing, anim } = setup();
    expect(anim.state).toBe("fold");
    tick(anim, 2);
    expect(anim.fold.clampWhenFinished).toBe(true);
    expect(anim.fold.getEffectiveWeight()).toBeCloseTo(1);
    expect(wing.quaternion.x).toBeCloseTo(0.7071, 3);
    tick(anim, 5);
    expect(wing.quaternion.x).toBeCloseTo(0.7071, 3);
  });

  test("cross-fades to WingFlap in 0.35 s and then loops it", () => {
    const { anim } = setup();
    tick(anim, 1);
    anim.setState("flap");
    expect(anim.state).toBe("flap");
    tick(anim, WING_CROSSFADE_SECONDS / 2);
    const mid = anim.flap.getEffectiveWeight();
    expect(mid).toBeGreaterThan(0.2);
    expect(mid).toBeLessThan(0.8);
    tick(anim, WING_CROSSFADE_SECONDS);
    expect(anim.flap.getEffectiveWeight()).toBeCloseTo(1, 1);
    expect(anim.fold.getEffectiveWeight()).toBeCloseTo(0, 1);
    expect(anim.flap.loop).toBe(2201); // LoopRepeat
    tick(anim, 3);
    expect(anim.flap.isRunning()).toBe(true);
  });

  test("cross-fades back to WingFold when landing", () => {
    const { wing, anim } = setup();
    anim.setState("flap");
    tick(anim, 2);
    anim.setState("fold");
    tick(anim, WING_CROSSFADE_SECONDS + 0.1);
    expect(anim.fold.getEffectiveWeight()).toBeCloseTo(1, 1);
    expect(anim.flap.getEffectiveWeight()).toBeCloseTo(0, 1);
    tick(anim, 2);
    expect(wing.quaternion.x).toBeCloseTo(0.7071, 3);
  });

  test("setState with the current state does nothing", () => {
    const { anim } = setup();
    tick(anim, 1);
    const before = anim.fold.time;
    anim.setState("fold");
    expect(anim.fold.time).toBe(before);
  });

  test("flaps faster while exerting (ascending or boosting)", () => {
    const { anim } = setup();
    anim.setState("flap");
    tick(anim, 1);
    expect(anim.flap.timeScale).toBeCloseTo(1, 1);
    anim.setExerting(true);
    tick(anim, 2);
    expect(anim.flap.timeScale).toBeCloseTo(FLAP_FAST_SCALE, 1);
    anim.setExerting(false);
    tick(anim, 2);
    expect(anim.flap.timeScale).toBeCloseTo(1, 1);
  });
});