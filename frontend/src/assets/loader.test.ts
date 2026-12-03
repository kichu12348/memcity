import { describe, expect, test } from "bun:test";
import { BufferGeometry, Float32BufferAttribute, Group, Mesh, MeshStandardMaterial } from "three";
import { overlayLines, overlayText } from "../ui/errorOverlay";
import type { LoaderDeps } from "./loader";
import { checkBuildingModel, collectMaterialNames, findMissingMaterials, loadAssets } from "./loader";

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

function deps(overrides: {
  json?: Record<string, unknown>;
  models?: Record<string, Group | Error>;
}): LoaderDeps {
  const json: Record<string, unknown> = {
    "/assets/buildings/manifest.json": buildingManifest,
    "/assets/props/manifest.json": propsManifest,
    ...overrides.json,
  };
  const models: Record<string, Group | Error> = {
    "/assets/buildings/shack.glb": model("body", "windows"),
    "/assets/buildings/gate.glb": model("body", "windows"),
    "/assets/props/prop_pumpkin.glb": model("pumpkin"),
    ...overrides.models,
  };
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
    }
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
