import { describe, expect, test } from "bun:test";
import {
  WING_FLAP_CLIP,
  WING_FOLD_CLIP,
  parseBuildingManifest,
  parsePropsManifest,
  parseStreetkitManifest,
  streetkitPath,
} from "./manifest";

async function shipped(path: string): Promise<unknown> {
  const url = new URL(`../../../assets/${path}/manifest.json`, import.meta.url);
  return (await Bun.file(url).json()) as unknown;
}

describe("shipped manifests", () => {
  test("the building and props manifests parse", async () => {
    expect(parseBuildingManifest(await shipped("buildings")).assets.length).toBeGreaterThan(10);
    expect(parsePropsManifest(await shipped("props")).props.some((p) => p.name === "prop_streetlamp")).toBe(true);
  });

  test("the street kit manifest has the vehicle with the WingFold and WingFlap clips", async () => {
    const kit = parseStreetkitManifest(await shipped("streetkit"));
    expect(kit.vehicle.role).toBe("vehicle");
    expect(streetkitPath(kit.vehicle)).toBe("/assets/streetkit/vehicle_frankenrod.glb");
    const names = kit.vehicle.animations.map((a) => a.toLowerCase());
    expect(names).toContain(WING_FOLD_CLIP.toLowerCase());
    expect(names).toContain(WING_FLAP_CLIP.toLowerCase());
    expect(kit.vehicle.bbox.length).toBeGreaterThan(4);
  });
});

describe("street kit manifest parsing", () => {
  const vehicle = { file: "car.glb", animations: ["WingFold", "WingFlap"], triangles: 1, bbox: { width: 1, length: 2, height: 1 } };

  test("rejects a non-vehicle role, bad files and missing fields", () => {
    expect(() => parseStreetkitManifest({ vehicle: { ...vehicle, role: "prop" } })).toThrow();
    expect(() => parseStreetkitManifest({ vehicle: { ...vehicle, file: "../car.glb" } })).toThrow();
    expect(() => parseStreetkitManifest({ vehicle: { ...vehicle, animations: "WingFold" } })).toThrow();
    expect(() => parseStreetkitManifest({})).toThrow();
    expect(() => parseStreetkitManifest([])).toThrow();
  });
});