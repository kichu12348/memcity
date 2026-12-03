import "./style.css";
import type { CityJson } from "./api";
import { errorMessage, fetchCity, fetchDisasm, postExplain } from "./api";
import type { AssetFailure, LoadedAssets } from "./assets/loader";
import { loadAssets } from "./assets/loader";
import { districtBounds, boundsCenter, boundsExtent } from "./render/bounds";
import { CameraRig } from "./render/cameraRig";
import { CallRoads, callRoadTargets } from "./render/callRoads";
import { createGround } from "./render/ground";
import type { CityModel } from "./render/instancing";
import { RenderAssetError, buildCity, validateLayoutAssets } from "./render/instancing";
import { PickIndex } from "./render/pickIndex";
import { Picker, SelectionState } from "./render/picking";
import { QualityController, RenderPipeline } from "./render/quality";
import type { StorageLike } from "./render/quality";
import { createNightScene, followShadowTarget } from "./render/scene";
import { createTimeUniform } from "./render/windowShader";
import { ExplainModel } from "./ui/explainButton";
import { showErrorOverlay } from "./ui/errorOverlay";
import { Minimap } from "./ui/minimap";
import { mountQualityToggle } from "./ui/qualityToggle";
import { mountSearch } from "./ui/search";
import { SidePanel } from "./ui/sidePanel";
import { Tooltip, tooltipContent } from "./ui/tooltip";

function element<T extends HTMLElement>(id: string, ctor: new () => T): T {
  const el = document.getElementById(id);
  if (!(el instanceof ctor)) throw new Error(`index.html is missing #${id}`);
  return el;
}

function getStorage(): StorageLike | undefined {
  try {
    return window.localStorage;
  } catch {
    return undefined;
  }
}

async function settled<T>(p: Promise<T>): Promise<{ ok: true; value: T } | { ok: false; reason: string }> {
  try {
    return { ok: true, value: await p };
  } catch (err) {
    return { ok: false, reason: errorMessage(err) };
  }
}

function startRenderer(city: CityJson, assets: LoadedAssets, overlayRoot: HTMLElement): void {
  const layout = city.layout;
  const statusEl = element("status", HTMLDivElement);
  const canvas = element("city-canvas", HTMLCanvasElement);

  const layoutFailures = validateLayoutAssets(layout, assets);
  if (layoutFailures.length > 0) {
    showErrorOverlay(overlayRoot, layoutFailures);
    return;
  }

  const bounds = districtBounds(layout.districts);
  const center = boundsCenter(bounds);
  const extent = boundsExtent(bounds);

  const night = createNightScene(canvas, bounds);
  const time = createTimeUniform();
  const model: CityModel = buildCity(layout, assets, time);
  night.scene.add(createGround(layout.districts, bounds));
  night.scene.add(model.root);

  const pipeline = new RenderPipeline(night.renderer, night.scene, night.camera, night.sun);
  const quality = new QualityController(pipeline, getStorage());
  mountQualityToggle(element("quality-root", HTMLDivElement), quality);

  const rig = new CameraRig(night.camera, canvas, extent, center);
  const callRoads = new CallRoads(night.scene);

  // Lookups built once.
  const addrToIndex = new Map<string, number>();
  city.functions.forEach((fn, i) => addrToIndex.set(fn.addr, i));

  const selection = new SelectionState(model);
  const explain = new ExplainModel(city.llmAvailable, postExplain);
  const panel = new SidePanel(element("side-panel-root", HTMLElement), explain, {
    onClose: () => {
      selection.clear();
    },
    onCallClick: (addr) => {
      const idx = addrToIndex.get(addr);
      if (idx !== undefined) selectFunction(idx, true);
    },
  });

  let requestToken = 0;
  selection.onChange((idx) => {
    callRoads.clear();
    const token = ++requestToken;
    const fn = idx === null ? undefined : city.functions[idx];
    if (idx === null || !fn) {
      panel.close();
      return;
    }
    panel.open(fn, city.sections);
    fetchDisasm(fn.addr).then(
      (resp) => {
        if (token !== requestToken) return;
        panel.showDisasm(resp);
        const from = model.anchors.get(idx);
        if (!from) return;
        const targets = callRoadTargets(idx, resp.callTargets, addrToIndex, (i) => model.anchors.has(i));
        const to = targets.flatMap((i) => {
          const a = model.anchors.get(i);
          return a ? [a] : [];
        });
        callRoads.show(from, to);
      },
      (err: unknown) => {
        if (token !== requestToken) return;
        panel.showError(errorMessage(err));
      },
    );
  });

  function selectFunction(idx: number, focus: boolean): void {
    const anchor = model.anchors.get(idx);
    const fn = city.functions[idx];
    if (!anchor || !fn) {
      statusEl.textContent = fn ? `${fn.rawName} has no building in the layout` : "Unknown function";
      return;
    }
    statusEl.textContent = "";
    selection.select(idx);
    if (focus) rig.focusOn(anchor.x, anchor.topY * 0.5, anchor.z, Math.max(anchor.size, anchor.topY));
  }

  // Tooltip + picking.
  const tooltip = new Tooltip(element("tooltip-root", HTMLDivElement));
  const pickIndex = new PickIndex(model.pickBoxes);
  const picker = new Picker(canvas, night.camera, pickIndex, {
    onHover: (e) => {
      const fn = e.funcIndex === null ? undefined : city.functions[e.funcIndex];
      if (fn) tooltip.show(tooltipContent(fn, city.sections), e.clientX, e.clientY);
      else tooltip.hide();
      canvas.style.cursor = fn ? "pointer" : "";
    },
    onClick: (idx) => {
      selectFunction(idx, false);
    },
  });

  // Search + minimap.
  mountSearch(element("search-root", HTMLDivElement), city.functions, {
    onSelect: (idx) => {
      selectFunction(idx, true);
    },
  });
  const minimap = new Minimap(element("minimap-root", HTMLDivElement), layout.districts, bounds, {
    onMove: (x, z) => {
      rig.moveTo(x, z);
    },
  });

  window.addEventListener("keydown", (e) => {
    if (e.key === "Escape") selection.clear();
  });

  const resize = (): void => {
    const w = Math.max(window.innerWidth, 1);
    const h = Math.max(window.innerHeight, 1);
    night.camera.aspect = w / h;
    night.camera.updateProjectionMatrix();
    pipeline.setSize(w, h, Math.min(window.devicePixelRatio || 1, 2));
  };
  window.addEventListener("resize", resize);
  resize();

  statusEl.textContent =
    `${String(city.functions.length)} functions, ${String(model.buildingInstances)} building pieces, ` +
    `${String(model.propInstances)} props, ${String(model.meshCount)} draw calls`;

  let last = performance.now();
  const start = last;
  const frame = (): void => {
    requestAnimationFrame(frame);
    const now = performance.now();
    const dt = Math.min((now - last) / 1000, 0.1);
    last = now;
    const elapsed = (now - start) / 1000;
    time.value = elapsed;
    rig.update(dt);
    picker.update();
    if (pipeline.shadowsEnabled) followShadowTarget(night.sun, rig.target);
    callRoads.update(elapsed);
    minimap.update({
      x: night.camera.position.x,
      z: night.camera.position.z,
      dirX: rig.target.x - night.camera.position.x,
      dirZ: rig.target.z - night.camera.position.z,
    });
    pipeline.render(dt);
  };
  requestAnimationFrame(frame);
}

async function main(): Promise<void> {
  const overlayRoot = element("overlay-root", HTMLDivElement);
  const statusEl = element("status", HTMLDivElement);
  statusEl.textContent = "Loading city and assets\u2026";

  const [cityResult, assetResult] = await Promise.all([settled(fetchCity()), settled(loadAssets())]);

  const failures: AssetFailure[] = [];
  if (!cityResult.ok) failures.push({ kind: "load", path: "/api/city", reason: cityResult.reason });
  if (!assetResult.ok) {
    failures.push({ kind: "load", path: "/assets", reason: assetResult.reason });
  } else if (!assetResult.value.ok) {
    failures.push(...assetResult.value.failures);
  }
  if (failures.length > 0 || !cityResult.ok || !assetResult.ok || !assetResult.value.ok) {
    statusEl.textContent = "";
    showErrorOverlay(overlayRoot, failures);
    return;
  }

  try {
    startRenderer(cityResult.value, assetResult.value.assets, overlayRoot);
  } catch (err) {
    statusEl.textContent = "";
    if (err instanceof RenderAssetError) {
      showErrorOverlay(overlayRoot, err.failures);
    } else {
      showErrorOverlay(overlayRoot, [{ kind: "load", path: "(renderer)", reason: errorMessage(err) }]);
    }
  }
}

void main();
