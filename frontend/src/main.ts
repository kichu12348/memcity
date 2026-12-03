import "./style.css";
import type { CityJson } from "./api";
import { errorMessage, fetchCity, fetchDisasm, postExplain } from "./api";
import type { AssetFailure, LoadedAssets } from "./assets/loader";
import { loadAssets } from "./assets/loader";
import { districtBounds, boundsCenter, boundsExtent } from "./render/bounds";
import { cruiseRoute, findTallest } from "./render/autoCruise";
import { CameraRig } from "./render/cameraRig";
import { CallRoads, callRoadTargets } from "./render/callRoads";
import { createGround } from "./render/ground";
import type { CityModel } from "./render/instancing";
import { RenderAssetError, buildCity, validateLayoutAssets } from "./render/instancing";
import { BuildingCollider } from "./render/carCollision";
import { ModeController } from "./render/modeController";
import { PickIndex } from "./render/pickIndex";
import { Picker, SelectionState } from "./render/picking";
import { QualityController, RenderPipeline } from "./render/quality";
import type { StorageLike } from "./render/quality";
import { createNightScene, followShadowTarget } from "./render/scene";
import { downtown, pickSpawn } from "./render/spawn";
import { LampIndex, StreetLightPool, lampSpots } from "./render/streetLights";
import { FrankenCar } from "./render/vehicle";
import { createTimeUniform } from "./render/windowShader";
import { mountBadge, mountNotices } from "./ui/badge";
import { ExplainModel } from "./ui/explainButton";
import { showErrorOverlay } from "./ui/errorOverlay";
import { Minimap } from "./ui/minimap";
import { mountModeToggle } from "./ui/modeToggle";
import { mountQualityToggle } from "./ui/qualityToggle";
import { mountSearch } from "./ui/search";
import { SidePanel } from "./ui/sidePanel";
import { Tooltip, tooltipContent } from "./ui/tooltip";
import { Vector3 } from "three";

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
  night.scene.add(createGround(layout.districts, bounds, layout.roads));
  night.scene.add(model.root);

  const pipeline = new RenderPipeline(night.renderer, night.scene, night.camera, night.sun);
  const quality = new QualityController(pipeline, getStorage());
  mountQualityToggle(element("quality-root", HTMLDivElement), quality);

  const rig = new CameraRig(night.camera, canvas, extent, center);
  const callRoads = new CallRoads(night.scene);

  // Lookups built once.
  const addrToIndex = new Map<string, number>();
  city.functions.forEach((fn, i) => addrToIndex.set(fn.addr, i));
  // Default view: a dramatic low-angle look at the downtown skyline.
  const skyline = downtown(model.anchors.values());
  if (skyline) rig.skylineView(skyline, bounds);

  // Street lights: a pool of warm point lights following the nearest lamps (off with Quality = Off).
  const lampProp = assets.propsManifest.props.find((p) => p.name === "prop_streetlamp");
  const lamps = new LampIndex(lampProp ? lampSpots(layout.props, lampProp.name, lampProp.nativeHeight) : []);
  const streetLights = new StreetLightPool(night.scene, lamps);
  quality.onChange((q) => {
    streetLights.setEnabled(q !== "Off");
  });
  streetLights.setEnabled(quality.quality !== "Off");

  // The Frankenrod and the camera modes (Orbit / Drive / Fly / Auto-Cruise).
  const car = new FrankenCar(assets.streetkit.vehicle);
  night.scene.add(car.root);
  const entryIdx = city.entryAddr === null ? -1 : city.functions.findIndex((f) => f.addr === city.entryAddr);
  const entryAnchor = model.anchors.get(entryIdx);
  const spawn = pickSpawn(layout.roads, entryAnchor ?? center, { x: center.x, z: bounds.maxZ + 8 });
  const tallest = findTallest(model.anchors.values());
  const modes = new ModeController({
    camera: night.camera,
    canvas,
    rig,
    car,
    spawn,
    limits: {
      minX: bounds.minX - 300,
      maxX: bounds.maxX + 300,
      minZ: bounds.minZ - 300,
      maxZ: bounds.maxZ + 300,
      ceiling: Math.max(300, (tallest?.topY ?? 0) * 3 + 100),
    },
    collider: new BuildingCollider(model.pickBoxes),
    route: tallest ? cruiseRoute(layout.districts, tallest) : undefined,
  });
  mountModeToggle(element("mode-root", HTMLDivElement), modes);
  // `?mode=drive` or `?mode=fly` starts in that mode.
  const startMode = new URLSearchParams(window.location.search).get("mode");
  if (startMode === "drive" || startMode === "fly") modes.setMode(startMode);
  mountBadge(element("badge-root", HTMLDivElement), city.functions.length, city.functionsTotal);
  const notices: string[] = [];
  if (!assets.propsManifest.props.some((p) => p.name === "prop_neon_bollard")) {
    notices.push('/assets/props/manifest.json does not list "prop_neon_bollard"; bollards are skipped');
  }
  mountNotices(element("notice-root", HTMLDivElement), notices);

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
    if (focus) {
      // Search results and call links fly the orbit camera to the building.
      if (modes.mode !== "orbit") modes.setMode("orbit");
      rig.focusOn(anchor.x, anchor.topY * 0.5, anchor.z, Math.max(anchor.size, anchor.topY));
    }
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
      if (modes.mode === "orbit") rig.moveTo(x, z);
      else modes.teleport(x, z);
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
    `${String(model.propInstances)} props, ${String(layout.roads.length)} road tiles, ${String(model.meshCount)} draw calls`;

  let last = performance.now();
  const start = last;
  const focus = new Vector3();
  const heading = new Vector3();
  const frame = (): void => {
    requestAnimationFrame(frame);
    const now = performance.now();
    const dt = Math.min((now - last) / 1000, 0.1);
    last = now;
    const elapsed = (now - start) / 1000;
    time.value = elapsed;
    // Car physics, wing animation (mixer.update) and the chase camera; orbit mode uses the rig.
    modes.update(dt);
    if (modes.mode === "orbit") rig.update(dt);
    modes.focus(focus);
    picker.update();
    if (pipeline.shadowsEnabled) followShadowTarget(night.sun, focus);
    streetLights.update(focus.x, focus.z);
    callRoads.update(elapsed);
    night.camera.getWorldDirection(heading);
    minimap.update({
      x: night.camera.position.x,
      z: night.camera.position.z,
      dirX: heading.x,
      dirZ: heading.z,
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
