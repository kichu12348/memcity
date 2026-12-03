/** Full-screen Error_Overlay listing exact failing paths and missing material names. */
import type { AssetFailure } from "../assets/loader";

export const OVERLAY_ID = "error-overlay";

export const OVERLAY_TITLE = "memcity cannot render the city";

/** One line per failure; always contains the exact path. */
export function describeFailure(failure: AssetFailure): string {
  if (failure.kind === "material") {
    return `${failure.path}: missing material "${failure.material}"`;
  }
  return `${failure.path}: ${failure.reason}`;
}

export function overlayLines(failures: readonly AssetFailure[]): string[] {
  return failures.map(describeFailure);
}

/** Plain-text rendering of the overlay (title + one line per failure). */
export function overlayText(failures: readonly AssetFailure[], title: string = OVERLAY_TITLE): string {
  return [title, ...overlayLines(failures)].join("\n");
}

/**
 * Shows the overlay inside `root`, replacing any previous one. The caller must not
 * render a city afterwards.
 */
export function showErrorOverlay(
  root: HTMLElement,
  failures: readonly AssetFailure[],
  title: string = OVERLAY_TITLE,
): HTMLElement {
  root.querySelector(`#${OVERLAY_ID}`)?.remove();
  const overlay = document.createElement("div");
  overlay.id = OVERLAY_ID;
  overlay.setAttribute("role", "alert");

  const heading = document.createElement("h1");
  heading.textContent = title;
  overlay.append(heading);

  const list = document.createElement("ul");
  for (const failure of failures) {
    const item = document.createElement("li");
    const path = document.createElement("code");
    path.textContent = failure.path;
    item.append(path);
    const detail = document.createElement("span");
    detail.textContent =
      failure.kind === "material" ? ` missing material "${failure.material}"` : ` ${failure.reason}`;
    item.append(detail);
    list.append(item);
  }
  overlay.append(list);
  root.append(overlay);
  return overlay;
}
