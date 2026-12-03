import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { PerspectiveCamera, Vector3 } from "three";
import type { District } from "../api";
import { cruiseRoute } from "./autoCruise";
import type { WingState } from "./carDynamics";
import { AIRBORNE_Y, GROUND_Y } from "./carDynamics";
import { ModeController } from "./modeController";
import type { ModeDeps } from "./modeController";

const win = new EventTarget();
const originalWindow: unknown = Reflect.get(globalThis, "window");
const originalDocument: unknown = Reflect.get(globalThis, "document");

beforeAll(() => {
  Reflect.set(globalThis, "window", win);
  Reflect.set(globalThis, "document", { activeElement: null });
});
afterAll(() => {
  Reflect.set(globalThis, "window", originalWindow);
  Reflect.set(globalThis, "document", originalDocument);
});

interface Frame {
  wing: WingState;
  exerting: boolean;
}

function setup(withRoute = true): { ctl: ModeController; frames: Frame[]; rigCalls: string[] } {
  const frames: Frame[] = [];
  const rigCalls: string[] = [];
  const district: District = {
    sectionIndex: 0,
    rect: { x: 0, z: 0, width: 100, depth: 100 },
    label: ".text",
    sectionType: "code",
    tint: [1, 1, 1],
    special: false,
  };
  const deps: ModeDeps = {
    camera: new PerspectiveCamera(),
    canvas: new EventTarget() as unknown as HTMLElement,
    rig: {
      target: new Vector3(50, 0, 50),
      setEnabled: (e: boolean) => {
        rigCalls.push(`enabled:${String(e)}`);
      },
      resumeAt: () => {
        rigCalls.push("resume");
      },
    },
    car: {
      setPose: () => undefined,
      update: (_dt: number, wing: WingState, exerting: boolean) => {
        frames.push({ wing, exerting });
      },
    },
    spawn: { x: 10, z: 10, yaw: 0 },
    limits: { minX: -500, maxX: 500, minZ: -500, maxZ: 500, ceiling: 400 },
    route: withRoute ? cruiseRoute([district], { x: 50, z: 50, topY: 40 }) : undefined,
  };
  return { ctl: new ModeController(deps), frames, rigCalls };
}

function run(ctl: ModeController, seconds: number): void {
  for (let t = 0; t < seconds; t += 1 / 60) ctl.update(1 / 60);
}

describe("modes", () => {
  test("starts in Orbit with the car parked and the wings folded", () => {
    const { ctl, frames } = setup();
    expect(ctl.mode).toBe("orbit");
    run(ctl, 1);
    expect(frames.at(-1)?.wing).toBe("fold");
    expect(ctl.state.y).toBe(GROUND_Y);
    ctl.controls.press("KeyW", true);
    run(ctl, 1);
    expect(ctl.state.speed).toBe(0); // car keys are inert in orbit mode
  });

  test("Drive: W/S throttle, A/D steer, wings stay folded", () => {
    const { ctl, frames, rigCalls } = setup();
    ctl.setMode("drive");
    expect(rigCalls).toContain("enabled:false");
    ctl.controls.press("KeyW", true);
    ctl.controls.press("KeyA", true);
    run(ctl, 2);
    expect(ctl.state.speed).toBeGreaterThan(15);
    expect(ctl.state.yaw).toBeGreaterThan(0.3);
    expect(ctl.state.roll).toBeGreaterThan(0.05);
    expect(frames.every((f) => f.wing === "fold")).toBe(true);
    ctl.controls.press("KeyW", false);
    ctl.controls.press("KeyA", false);
    ctl.controls.press("KeyD", true);
    run(ctl, 1);
    expect(ctl.state.roll).toBeLessThan(0.05);
  });

  test("Fly: the wings spread at once and the car takes off", () => {
    const { ctl, frames } = setup();
    ctl.setMode("drive");
    run(ctl, 0.2);
    ctl.toggleFly(); // the F key
    expect(ctl.mode).toBe("fly");
    run(ctl, 0.1);
    expect(frames.at(-1)?.wing).toBe("flap");
    run(ctl, 1.5);
    expect(ctl.state.y).toBeGreaterThan(AIRBORNE_Y);
    expect(frames.at(-1)?.wing).toBe("flap");
  });

  test("Space / E ascend and Ctrl / Q descend in Fly, boost speeds the flap", () => {
    const { ctl, frames } = setup();
    ctl.setMode("fly");
    run(ctl, 1);
    ctl.controls.press("Space", true);
    run(ctl, 2);
    const high = ctl.state.y;
    expect(high).toBeGreaterThan(20);
    expect(frames.at(-1)?.exerting).toBe(true);
    ctl.controls.press("Space", false);
    ctl.controls.press("ControlLeft", true);
    run(ctl, 2);
    expect(ctl.state.y).toBeLessThan(high);
    ctl.controls.press("ControlLeft", false);
    ctl.controls.press("ShiftLeft", true);
    run(ctl, 0.1);
    expect(frames.at(-1)?.exerting).toBe(true);
  });

  test("landing in Fly folds the wings; ascending above street level flaps again", () => {
    const { ctl, frames } = setup();
    ctl.setMode("fly");
    run(ctl, 1);
    ctl.controls.press("KeyQ", true);
    run(ctl, 6);
    expect(ctl.state.y).toBe(GROUND_Y);
    expect(frames.at(-1)?.wing).toBe("fold");
    ctl.controls.press("KeyQ", false);
    ctl.controls.press("KeyE", true);
    run(ctl, 1);
    expect(frames.at(-1)?.wing).toBe("flap");
  });

  test("F back to Drive: the car glides down flapping, then folds on the street", () => {
    const { ctl, frames } = setup();
    ctl.setMode("fly");
    ctl.controls.press("Space", true);
    run(ctl, 2);
    ctl.controls.press("Space", false);
    ctl.toggleFly();
    expect(ctl.mode).toBe("drive");
    run(ctl, 0.3);
    expect(frames.at(-1)?.wing).toBe("flap");
    run(ctl, 10);
    expect(ctl.state.y).toBe(GROUND_Y);
    expect(frames.at(-1)?.wing).toBe("fold");
  });

  test("the F and C hotkeys are bound to the window", () => {
    const { ctl } = setup();
    win.dispatchEvent(Object.assign(new Event("keydown"), { code: "KeyF", repeat: false, ctrlKey: false, metaKey: false, altKey: false }));
    expect(ctl.mode).toBe("fly");
    win.dispatchEvent(Object.assign(new Event("keydown"), { code: "KeyF", repeat: true, ctrlKey: false, metaKey: false, altKey: false }));
    expect(ctl.mode).toBe("fly"); // key repeat is ignored
    win.dispatchEvent(Object.assign(new Event("keydown"), { code: "KeyC", repeat: false, ctrlKey: false, metaKey: false, altKey: false }));
    expect(ctl.cruising).toBe(true);
    ctl.dispose();
  });

  test("back to Orbit hands the camera to the orbit rig", () => {
    const { ctl, rigCalls } = setup();
    ctl.setMode("drive");
    ctl.setMode("orbit");
    expect(rigCalls).toEqual(["enabled:false", "enabled:true", "resume"]);
  });
});

describe("auto-cruise", () => {
  test("C flies the car along the route with flapping wings until toggled off", () => {
    const { ctl, frames } = setup();
    expect(ctl.canCruise).toBe(true);
    ctl.toggleCruise();
    expect(ctl.cruising).toBe(true);
    expect(ctl.mode).toBe("fly");
    run(ctl, 20);
    expect(frames.at(-1)?.wing).toBe("flap");
    expect(ctl.state.y).toBeGreaterThan(14);
    const moved = Math.hypot(ctl.state.x - 10, ctl.state.z - 10);
    expect(moved).toBeGreaterThan(20);
    ctl.controls.press("KeyW", true);
    ctl.toggleCruise();
    expect(ctl.cruising).toBe(false);
    expect(ctl.mode).toBe("fly");
  });

  test("switching to Drive or Orbit stops the cruise", () => {
    const { ctl } = setup();
    ctl.toggleCruise();
    ctl.setMode("drive");
    expect(ctl.cruising).toBe(false);
  });

  test("without a route there is no cruise", () => {
    const { ctl } = setup(false);
    expect(ctl.canCruise).toBe(false);
    ctl.toggleCruise();
    expect(ctl.cruising).toBe(false);
    expect(ctl.mode).toBe("orbit");
  });
});