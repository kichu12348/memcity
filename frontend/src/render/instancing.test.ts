import { describe, expect, test } from "bun:test";
import {
  AnimationClip,
  BufferGeometry,
  Float32BufferAttribute,
  Group,
  Matrix4,
  Mesh,
  MeshStandardMaterial,
  Vector3,
} from "three";
import type { Building, Layout, StackedBuilding } from "../api";
import type { LoadedAssets, LoadedModel } from "../assets/loader";
import type { BuildingAsset, BuildingRole } from "../assets/manifest";
import { RenderAssetError, buildCity, validateLayoutAssets } from "./instancing";
import { callRoadTargets } from "./callRoads";
import { createTimeUniform } from "./windowShader";

/** Test-only stand-in for a loaded .glb: two primitives (body, windows) with a UV set. */
function fakeBuildingModel(path: string): LoadedModel {
  const root = new Group();
  for (const name of ["body", "windows"]) {
    const g = new BufferGeometry();
    g.setAttribute("position", new Float32BufferAttribute([-1, 0, -1, 1, 0, -1, 0, 3, 1], 3));
    g.setAttribute("normal", new Float32BufferAttribute([0, 1, 0, 0, 1, 0, 0, 1, 0], 3));
    g.setAttribute("uv", new Float32BufferAttribute([0.3, 0.4, 0.3, 0.4, 0.3, 0.4], 2));
    root.add(new Mesh(g, new MeshStandardMaterial({ name })));
  }
  return { path, root };
}

function fakePropModel(path: string): LoadedModel {
  const root = new Group();
  const g = new BufferGeometry();
  g.setAttribute("position", new Float32BufferAttribute([0, 0, 0, 1, 0, 0, 0, 1, 0], 3));
  root.add(new Mesh(g, new MeshStandardMaterial({ name: "glow_warm", emissive: 0xff7a14 })));
  return { path, root };
}

function asset(id: string, role: BuildingRole, h: number): BuildingAsset {
  return {
    id,
    role,
    file: `${id}.glb`,
    bbox: { min: [-3, -3, 0], max: [3, 3, h], width: 6, depth: 6, height: h },
    nativeHeight: h,
    triangles: 1,
    windows: 1,
    bytes: 1,
    modelSeed: 1,
  };
}

const ids: [string, BuildingRole, number][] = [
  ["shack", "function", 3],
  ["ruin_small", "ruin", 3.8],
  ["tier_base", "stack_base", 2],
  ["tier_mid", "stack_mid", 2],
  ["tier_roof", "stack_roof", 1.5],
];

function assets(): LoadedAssets {
  const list = ids.map(([id, role, h]) => asset(id, role, h));
  return {
    streetkit: {
      manifest: {
        vehicle: { role: "vehicle", file: "vehicle_frankenrod.glb", animations: [], triangles: 1, bbox: { width: 5, length: 4, height: 2 } },
      },
      vehicle: {
        path: "/assets/streetkit/vehicle_frankenrod.glb",
        scene: new Group(),
        animations: [],
        foldClip: new AnimationClip("WingFold", 1, []),
        flapClip: new AnimationClip("WingFlap", 1, []),
      },
    },
    buildingManifest: { units: "meters", bboxAxes: "Blender XYZ", gltfUpAxis: "Y", stackStep: 2.0, assets: list },
    propsManifest: {
      units: "meters",
      up: "Y",
      origin: "ground-center",
      props: [
        { name: "prop_pumpkin", file: "prop_pumpkin.glb", role: "prop_decor", nativeHeight: 0.66, footprint: [0.66, 0.7], triangles: 1 },
      ],
    },
    buildings: new Map(list.map((a) => [a.id, fakeBuildingModel(`/assets/buildings/${a.file}`)] as const)),
    props: new Map([["prop_pumpkin", fakePropModel("/assets/props/prop_pumpkin.glb")]]),
  };
}

function building(i: number, archetype = "shack"): Building {
  return {
    funcIndex: i,
    stringIndex: null,
    archetype,
    pos: { x: i * 10, y: 0, z: 5 },
    rotY: 0,
    yScale: 1,
    litFraction: 0.5,
  };
}

function layout(n: number, stacks: StackedBuilding[] = []): Layout {
  return {
    districts: [],
    buildings: Array.from({ length: n }, (_, i) => building(i)),
    stacks,
    props: [
      { name: "prop_pumpkin", pos: { x: 1, y: 0, z: 1 }, rotY: 0 },
      { name: "prop_pumpkin", pos: { x: 2, y: 0, z: 2 }, rotY: 1 },
    ],
    roads: [],
  };
}

describe("buildCity", () => {
  test("body and windows share the instance matrices and per-instance attributes", () => {
    const city = buildCity(layout(10), assets(), createTimeUniform());
    const group = city.archetypes.find((g) => g.id === "shack");
    expect(group?.meshes.length).toBe(2);
    const [a, b] = group?.meshes ?? [];
    expect(a?.instanceMatrix).toBe(b?.instanceMatrix);
    expect(a?.geometry.getAttribute("instanceLitFraction")).toBe(b?.geometry.getAttribute("instanceLitFraction"));
    expect(a?.geometry.getAttribute("instanceSelected")).toBe(b?.geometry.getAttribute("instanceSelected"));
    expect(group?.instanceLitFraction.array[3]).toBeCloseTo(0.5, 6);
  });

  test("draw calls do not depend on the number of buildings", () => {
    const small = buildCity(layout(10), assets(), createTimeUniform());
    const big = buildCity(layout(20000), assets(), createTimeUniform());
    expect(big.buildingInstances).toBe(20000);
    expect(big.meshCount).toBe(small.meshCount);
    expect(big.meshCount).toBe(3); // shack body + windows, pumpkin
  });

  test("applies transforms in meters and computes the culling sphere from all instances", () => {
    const city = buildCity(layout(5), assets(), createTimeUniform());
    const mesh = city.archetypes[0]?.meshes[0];
    const m = new Matrix4();
    mesh?.getMatrixAt(3, m);
    const p = new Vector3().setFromMatrixPosition(m);
    expect([p.x, p.y, p.z]).toEqual([30, 0, 5]);
    // sphere must reach the farthest instance (x = 40)
    const sphere = mesh?.boundingSphere;
    expect(sphere).not.toBeNull();
    expect((sphere?.center.x ?? 0) + (sphere?.radius ?? 0)).toBeGreaterThanOrEqual(41);
    expect(mesh?.frustumCulled).toBe(true);
  });

  test("stacks place tier pieces at k * stackStep read from the manifest", () => {
    const stack: StackedBuilding = { funcIndex: 0, base: { x: 7, y: 0, z: 9 }, nMid: 3, litFraction: 0.7 };
    const city = buildCity({ ...layout(0), buildings: [], stacks: [stack] }, assets(), createTimeUniform());
    const ys = (id: string): number[] => {
      const mesh = city.archetypes.find((g) => g.id === id)?.meshes[0];
      const out: number[] = [];
      for (let i = 0; i < (mesh?.count ?? 0); i++) {
        const m = new Matrix4();
        mesh?.getMatrixAt(i, m);
        out.push(new Vector3().setFromMatrixPosition(m).y);
      }
      return out;
    };
    expect(ys("tier_base")).toEqual([0]);
    expect(ys("tier_mid")).toEqual([2, 4, 6]);
    expect(ys("tier_roof")).toEqual([8]);
    // total height for picking / anchors: (nMid + 1) * step + roof height
    expect(city.anchors.get(0)?.topY).toBeCloseTo(8 + 1.5, 6);
  });

  test("setSelected toggles instanceSelected for all pieces of one function only", () => {
    const stack: StackedBuilding = { funcIndex: 5, base: { x: 0, y: 0, z: 0 }, nMid: 2, litFraction: 0.7 };
    const city = buildCity({ ...layout(3), stacks: [stack] }, assets(), createTimeUniform());
    const sel = (id: string): number[] => Array.from(city.archetypes.find((g) => g.id === id)?.instanceSelected.array ?? []);
    city.setSelected(5);
    expect(sel("tier_base")).toEqual([1]);
    expect(sel("tier_mid")).toEqual([1, 1]);
    expect(sel("shack")).toEqual([0, 0, 0]);
    city.setSelected(1);
    expect(sel("tier_base")).toEqual([0]);
    expect(sel("shack")).toEqual([0, 1, 0]);
    city.setSelected(null);
    expect(sel("shack")).toEqual([0, 0, 0]);
  });

  test("emissive prop accents are boosted for bloom", () => {
    const city = buildCity(layout(1), assets(), createTimeUniform());
    const mat = city.propMeshes[0]?.material;
    expect(mat instanceof MeshStandardMaterial && mat.emissiveIntensity > 1).toBe(true);
  });

  test("an unknown archetype is an asset error naming the manifest, never a fallback", () => {
    const bad = { ...layout(1), buildings: [building(0, "castle")] };
    const failures = validateLayoutAssets(bad, assets());
    expect(failures.length).toBe(1);
    expect(failures[0]?.path).toBe("/assets/buildings/manifest.json");
    expect(() => buildCity(bad, assets(), createTimeUniform())).toThrow(RenderAssetError);
  });
});

describe("callRoadTargets", () => {
  const addrToIndex = new Map([
    ["0x1000", 0],
    ["0x2000", 1],
    ["0x3000", 2],
  ]);

  test("keeps only known, distinct targets and excludes the selected function", () => {
    const targets = [
      { addr: "0x1000", isKnownFunction: true, name: "self" },
      { addr: "0x2000", isKnownFunction: true, name: "a" },
      { addr: "0x2000", isKnownFunction: true, name: "a" },
      { addr: "0x3000", isKnownFunction: false, name: null },
      { addr: "0x9999", isKnownFunction: true, name: "not in city" },
    ];
    expect(callRoadTargets(0, targets, addrToIndex, () => true)).toEqual([1]);
  });

  test("skips targets without a building", () => {
    const targets = [{ addr: "0x2000", isKnownFunction: true, name: "a" }];
    expect(callRoadTargets(0, targets, addrToIndex, () => false)).toEqual([]);
  });
});
