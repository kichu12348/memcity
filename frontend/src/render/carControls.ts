/**
 * Keyboard state for the car: W/S throttle, A/D steer, Space or E ascend, Ctrl or Q descend
 * (fly mode), Shift boost. Arrow keys mirror W/A/S/D. Ignored while a text field has focus.
 */
import type { CarInput } from "./carDynamics";
import { isTypingTarget } from "./cameraRig";

const AXES: Readonly<Record<string, "throttle+" | "throttle-" | "steer+" | "steer-" | "climb+" | "climb-" | "boost">> = {
  KeyW: "throttle+",
  ArrowUp: "throttle+",
  KeyS: "throttle-",
  ArrowDown: "throttle-",
  KeyA: "steer+",
  ArrowLeft: "steer+",
  KeyD: "steer-",
  ArrowRight: "steer-",
  Space: "climb+",
  KeyE: "climb+",
  ControlLeft: "climb-",
  ControlRight: "climb-",
  KeyQ: "climb-",
  ShiftLeft: "boost",
  ShiftRight: "boost",
};

/** Keys whose default browser action (scrolling) must not fire while driving. */
const SWALLOWED = new Set(["Space", "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"]);

export class CarControls {
  private readonly held = new Set<string>();
  private active = false;
  private readonly cleanup: (() => void)[] = [];

  constructor() {
    const onDown = (e: KeyboardEvent): void => {
      if (!this.active || isTypingTarget(document.activeElement)) return;
      if (AXES[e.code] === undefined) return;
      if (SWALLOWED.has(e.code)) e.preventDefault();
      this.held.add(e.code);
    };
    const onUp = (e: KeyboardEvent): void => {
      this.held.delete(e.code);
    };
    const onBlur = (): void => {
      this.held.clear();
    };
    window.addEventListener("keydown", onDown);
    window.addEventListener("keyup", onUp);
    window.addEventListener("blur", onBlur);
    this.cleanup.push(() => {
      window.removeEventListener("keydown", onDown);
      window.removeEventListener("keyup", onUp);
      window.removeEventListener("blur", onBlur);
    });
  }

  /** Controls only react while a car mode is active. */
  setActive(active: boolean): void {
    this.active = active;
    if (!active) this.held.clear();
  }

  /** Simulates key presses (tests, HUD buttons). */
  press(code: string, down: boolean): void {
    if (down) this.held.add(code);
    else this.held.delete(code);
  }

  read(): CarInput {
    let throttle = 0;
    let steer = 0;
    let climb = 0;
    let boost = false;
    for (const code of this.held) {
      switch (AXES[code]) {
        case "throttle+":
          throttle += 1;
          break;
        case "throttle-":
          throttle -= 1;
          break;
        case "steer+":
          steer += 1;
          break;
        case "steer-":
          steer -= 1;
          break;
        case "climb+":
          climb += 1;
          break;
        case "climb-":
          climb -= 1;
          break;
        case "boost":
          boost = true;
          break;
        default:
          break;
      }
    }
    return {
      throttle: Math.min(Math.max(throttle, -1), 1),
      steer: Math.min(Math.max(steer, -1), 1),
      climb: Math.min(Math.max(climb, -1), 1),
      boost,
    };
  }

  dispose(): void {
    for (const c of this.cleanup) c();
    this.cleanup.length = 0;
  }
}