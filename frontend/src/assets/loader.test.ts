import { describe, expect, test } from "bun:test";
import { AnimationClip, BufferGeometry, Float32BufferAttribute, Group, Mesh, MeshStandardMaterial } from "three";
import { overlayLines, overlayText } from "../ui/errorOverlay";
import type { GltfResult, LoaderDeps } from "./loader";
import { checkBuildingModel, collectMaterialNames, findClip, findMissingMaterials, loadAssets } from "./loader";

function model(...materialNames: string[]): Group {
  const root = new Group();
  for (const name of materialNames) {
    const g = new BufferGeometry();
    g.setAttribute("position", new Float32BufferAttribute([0, 0, 0, 1, 0, 0, 0, 1, 0], 3));
    root.add(new Mesh(g, new MeshStandardMaterial({ name })));
  }
  return root;
}

const buildingManifest = {
  units: "meters",
  bboxAxes: "Blender XYZ",
  gltfUpAxis: "Y",
  stackStep: 2.0,
  assets: [
    {
      id: "shack",
      role: "function",
      file: "shack.glb",
      bbox: { min: [-2, -2, 0], max: [2, 2, 3], width: 4, depth: 4, height: 3 },
      nativeHeight: 3,
      triangles: 158,
      windows: 5,
      bytes: 12040,
      modelSeed: 109,
      sizeRangeBytes: [0, 64],
    },
    {
      id: "gate",
      role: "export",
      file: "gate.glb",
      bbox: { min: [-3, -2, 0], max: [3, 2, 4.75], width: 6, depth: 4, height: 4.75 },
      nativeHeight: 4.75,
      triangles: 100,
      windows: 2,
      bytes: 1000,
      modelSeed: 1,
    },
  ],
};

const propsManifest = {
  units: "meters",
  up: "Y",
  origin: "ground-center",
  props: [
    { name: "prop_pumpkin", file: "prop_pumpkin.glb", role: "prop_decor", nativeHeight: 0.66, footprint: [0.66, 0.7], triangles: 400 },
  ],
};

const streetkitManifest = {
  vehicle: {
    file: "vehicle_frankenrod.glb",
    animations: ["WingFold", "WingFlap"],
    triangles: 1388,
    bbox: { width: 5.4, length: 4.2, height: 2.07 },
  },
};
function clips(...names: string[]): AnimationClip[] {
  return names.map((n) => new AnimationClip(n, 1, []));
}
function deps(overrides: {
  json?: Record<string, unknown>;
  models?: Record<string, Group | Error>;
  vehicleClips?: AnimationClip[] | Error;
}): LoaderDeps {
  const json: Record<string, unknown> = {
    "/assets/buildings/manifest.json": buildingManifest,
    "/assets/props/manifest.json": propsManifest,
    "/assets/streetkit/manifest.json": streetkitManifest,
    ...overrides.json,
  };
  const models: Record<string, Group | Error> = {
    "/assets/buildings/shack.glb": model("body", "windows"),
    "/assets/buildings/gate.glb": model("body", "windows"),
    "/assets/props/prop_pumpkin.glb": model("pumpkin"),
    ...overrides.models,
  };
  const vehicleClips = overrides.vehicleClips ?? clips("WingFold", "WingFlap");
  return {
    fetchJson: (path) => {
      const v = json[path];
      return v instanceof Error ? Promise.reject(v) : v === undefined ? Promise.reject(new Error("HTTP 404")) : Promise.resolve(v);
    },
    loadModel: (path) => {
      const m = models[path];
      if (m === undefined) return Promise.reject(new Error("HTTP 404"));
      return m instanceof Error ? Promise.reject(m) : Promise.resolve(m);
    },
    loadGltf: (path): Promise<GltfResult> => {
      if (path !== "/assets/streetkit/vehicle_frankenrod.glb") return Promise.reject(new Error("HTTP 404"));
      return vehicleClips instanceof Error
        ? Promise.reject(vehicleClips)
        : Promise.resolve({ scene: model("car_body"), animations: vehicleClips });
    },
  };
}

describe("material check", () => {
  test("collects material names from every mesh", () => {
    expect([...collectMaterialNames(model("body", "windows"))].sort()).toEqual(["body", "windows"]);
  });

  test("passes when body and windows exist", () => {
    expect(checkBuildingModel("/assets/buildings/shack.glb", model("windows", "body"))).toEqual([]);
  });

  test("names the file and each missing material", () => {
    expect(findMissingMaterials("/assets/buildings/gate.glb", new Set(["body"]))).toEqual([
      { kind: "material", path: "/assets/buildings/gate.glb", material: "windows" },
    ]);
    const both = checkBuildingModel("/assets/buildings/gate.glb", model("other"));
    expect(both.map((f) => f.material)).toEqual(["body", "windows"]);
  });
});

describe("loadAssets", () => {
  test("succeeds with all models and verified materials", async () => {
    const r = await loadAssets(deps({}));
    expect(r.ok).toBe(true);
    if (r.ok) {
      expect([...r.assets.buildings.keys()].sort()).toEqual(["gate", "shack"]);
      expect([...r.assets.props.keys()]).toEqual(["prop_pumpkin"]);
      expect(r.assets.streetkit.vehicle.foldClip.name).toBe("WingFold");
      expect(r.assets.streetkit.vehicle.flapClip.name).toBe("WingFlap");
    }
  });
  test("the vehicle clips are matched case-insensitively", async () => {
    const r = await loadAssets(deps({ vehicleClips: clips("wingfold", "WINGFLAP") }));
    expect(r.ok).toBe(true);
    expect(findClip(clips("Idle", "wingFOLD"), "WingFold")?.name).toBe("wingFOLD");
  });
  test("a vehicle missing a wing clip, or failing to load, is a failure with its path", async () => {
    const missing = await loadAssets(deps({ vehicleClips: clips("WingFold") }));
    expect(missing.ok).toBe(false);
    if (!missing.ok) {
      expect(overlayLines(missing.failures)).toEqual([
        "/assets/streetkit/vehicle_frankenrod.glb: missing animation clip \"WingFlap\"",
      ]);
    }
    const broken = await loadAssets(deps({ vehicleClips: new Error("parse error") }));
    expect(broken.ok).toBe(false);
    if (!broken.ok) {
      expect(overlayLines(broken.failures)).toEqual(["/assets/streetkit/vehicle_frankenrod.glb: parse error"]);
    }
  });
  test("a failed street kit manifest is reported with its path", async () => {
    const r = await loadAssets(deps({ json: { "/assets/streetkit/manifest.json": new Error("HTTP 500") } }));
    expect(r.ok).toBe(false);
    if (!r.ok) expect(overlayLines(r.failures)).toEqual(["/assets/streetkit/manifest.json: HTTP 500"]);
  });

  test("reports the exact path of every failing glb and missing material", async () => {
    const r = await loadAssets(
      deps({
        models: {
          "/assets/buildings/gate.glb": new Error("HTTP 404"),
          "/assets/buildings/shack.glb": model("body"),
          "/assets/props/prop_pumpkin.glb": new Error("parse error"),
        },
      }),
    );
    expect(r.ok).toBe(false);
    if (!r.ok) {
      const lines = overlayLines(r.failures);
      expect(lines).toContain("/assets/buildings/gate.glb: HTTP 404");
      expect(lines).toContain('/assets/buildings/shack.glb: missing material "windows"');
      expect(lines).toContain("/assets/props/prop_pumpkin.glb: parse error");
      expect(lines.length).toBe(3);
    }
  });

  test("a failed manifest fetch is reported with its path and nothing is loaded for it", async () => {
    const r = await loadAssets(deps({ json: { "/assets/props/manifest.json": new Error("HTTP 500") } }));
    expect(r.ok).toBe(false);
    if (!r.ok) {
      expect(overlayLines(r.failures)).toEqual(["/assets/props/manifest.json: HTTP 500"]);
    }
  });

  test("a malformed manifest is a failure with its path", async () => {
    const r = await loadAssets(deps({ json: { "/assets/buildings/manifest.json": { assets: 3 } } }));
    expect(r.ok).toBe(false);
    if (!r.ok) {
      expect(r.failures.some((f) => f.path === "/assets/buildings/manifest.json")).toBe(true);
    }
  });
});

describe("error overlay content", () => {
  test("lists title and one line per failure with the exact path", () => {
    const text = overlayText([
      { kind: "load", path: "/assets/buildings/gate.glb", reason: "HTTP 404" },
      { kind: "material", path: "/assets/buildings/house.glb", material: "windows" },
    ]);
    const lines = text.split("\n");
    expect(lines.length).toBe(3);
    expect(lines[1]).toBe("/assets/buildings/gate.glb: HTTP 404");
    expect(lines[2]).toBe('/assets/buildings/house.glb: missing material "windows"');
  });
});
