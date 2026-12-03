/** Camera / mode HUD: Orbit | Drive | Fly toggle, Auto-Cruise button and key hints. */
import type { Mode, ModeController } from "../render/modeController";
import { MODES } from "../render/modeController";

const LABELS: Readonly<Record<Mode, string>> = { orbit: "Orbit", drive: "Drive", fly: "Fly" };

export const MODE_HINTS =
  "F fly \u00b7 C auto-cruise \u00b7 W/S throttle \u00b7 A/D steer \u00b7 Space/E up \u00b7 Ctrl/Q down \u00b7 Shift boost \u00b7 drag to look";

export function mountModeToggle(root: HTMLElement, ctl: ModeController): HTMLElement {
  const wrap = document.createElement("div");
  wrap.className = "modes";
  wrap.setAttribute("role", "group");
  wrap.setAttribute("aria-label", "Camera mode");

  const caption = document.createElement("span");
  caption.className = "modes-caption";
  caption.textContent = "Camera";
  wrap.append(caption);

  const buttons = new Map<Mode, HTMLButtonElement>();
  for (const mode of MODES) {
    const b = document.createElement("button");
    b.type = "button";
    b.textContent = LABELS[mode];
    b.dataset["mode"] = mode;
    b.addEventListener("click", () => {
      ctl.setMode(mode);
      b.blur();
    });
    buttons.set(mode, b);
    wrap.append(b);
  }

  const cruise = document.createElement("button");
  cruise.type = "button";
  cruise.className = "cruise";
  cruise.textContent = "Auto-Cruise";
  cruise.dataset["action"] = "cruise";
  cruise.disabled = !ctl.canCruise;
  cruise.addEventListener("click", () => {
    ctl.toggleCruise();
    cruise.blur();
  });
  wrap.append(cruise);

  const hint = document.createElement("div");
  hint.className = "modes-hint";
  hint.textContent = MODE_HINTS;

  const sync = (mode: Mode, cruising: boolean): void => {
    for (const [m, b] of buttons) {
      b.classList.toggle("active", m === mode);
      b.setAttribute("aria-pressed", m === mode ? "true" : "false");
    }
    cruise.classList.toggle("active", cruising);
    cruise.setAttribute("aria-pressed", cruising ? "true" : "false");
    hint.hidden = mode === "orbit" && !cruising;
  };
  ctl.onChange(sync);
  sync(ctl.mode, ctl.cruising);

  root.append(wrap, hint);
  return wrap;
}