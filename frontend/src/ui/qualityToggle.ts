/** Quality toggle (High / Low / Off). Applies live through the QualityController. */
import type { Quality, QualityController } from "../render/quality";
import { QUALITY_LEVELS } from "../render/quality";

export function mountQualityToggle(root: HTMLElement, controller: QualityController): HTMLElement {
  const wrap = document.createElement("div");
  wrap.className = "quality";
  wrap.setAttribute("role", "group");
  wrap.setAttribute("aria-label", "Quality");

  const caption = document.createElement("span");
  caption.className = "quality-caption";
  caption.textContent = "Quality";
  wrap.append(caption);

  const buttons = new Map<Quality, HTMLButtonElement>();
  for (const level of QUALITY_LEVELS) {
    const b = document.createElement("button");
    b.type = "button";
    b.textContent = level;
    b.dataset["quality"] = level;
    b.addEventListener("click", () => {
      controller.set(level);
    });
    buttons.set(level, b);
    wrap.append(b);
  }

  const sync = (q: Quality): void => {
    for (const [level, b] of buttons) {
      b.classList.toggle("active", level === q);
      b.setAttribute("aria-pressed", level === q ? "true" : "false");
    }
  };
  controller.onChange(sync);
  sync(controller.quality);
  root.append(wrap);
  return wrap;
}
