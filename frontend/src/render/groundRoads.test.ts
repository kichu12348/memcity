import { describe, expect, test } from "bun:test";
import { MeshStandardMaterial } from "three";
import type { RoadTile } from "../api";
import {
  ALONG_X,
  ALONG_Z,
  CROSS,
  GROUND_FRAG_COLOR,
  GROUND_FRAG_DECL,
  applyRoadShader,
  buildRoadMask,
  createRoadTexture,
  maskValue,
} from "./groundRoads";

const tile = (ix: number, iz: number, kind: RoadTile["kind"], rotY = 0): RoadTile => ({
  kind,
  pos: { x: ix * 6 + 3, y: 0, z: iz * 6 + 3 },
  rotY,
});

describe("road mask", () => {
  const tiles = [tile(2, 1, "straight"), tile(3, 1, "cross"), tile(3, 2, "straight", Math.PI / 2), tile(3, 3, "straight", Math.PI / 2)];

  test("maps tile kinds to mask values", () => {
    expect(maskValue(tiles[0] as RoadTile)).toBe(ALONG_X);
    expect(maskValue(tiles[1] as RoadTile)).toBe(CROSS);
    expect(maskValue(tiles[2] as RoadTile)).toBe(ALONG_Z);
  });

  test("covers the tiles with a one-tile border and stores each tile at its lattice cell", () => {
    const m = buildRoadMask(tiles);
    expect([m.originX, m.originZ]).toEqual([1, 0]);
    expect([m.width, m.height]).toEqual([4, 5]);
    const at = (ix: number, iz: number): number => m.data[(iz - m.originZ) * m.width + (ix - m.originX)] ?? -1;
    expect(at(2, 1)).toBe(ALONG_X);
    expect(at(3, 1)).toBe(CROSS);
    expect(at(3, 2)).toBe(ALONG_Z);
    expect(at(3, 3)).toBe(ALONG_Z);
    expect(at(1, 0)).toBe(0); // border
    expect(m.data.reduce((n, v) => n + (v > 0 ? 1 : 0), 0)).toBe(4);
  });

  test("no roads give a 1x1 empty mask", () => {
    const m = buildRoadMask([]);
    expect([m.width, m.height, m.data[0]]).toEqual([1, 1, 0]);
  });

  test("a data texture with byte alignment 1 and nearest filtering", () => {
    const tex = createRoadTexture(buildRoadMask(tiles));
    expect(tex.unpackAlignment).toBe(1);
    expect(tex.generateMipmaps).toBe(false);
    expect(tex.image.width).toBe(4);
  });
});

describe("ground shader", () => {
  test("samples the mask and paints sidewalks, curbs and center lines into the diffuse color", () => {
    expect(GROUND_FRAG_DECL).toContain("uniform sampler2D uRoadMap");
    expect(GROUND_FRAG_COLOR).toContain("diffuseColor.rgb = col");
    expect(GROUND_FRAG_COLOR).toContain("dist < 1.0000"); // sidewalk
    expect(GROUND_FRAG_COLOR).toContain("dash");
    expect(GROUND_FRAG_COLOR).toContain("seam");
  });

  test("patches the three chunks it needs and uniforms it declares", () => {
    const material = new MeshStandardMaterial();
    applyRoadShader(material, createRoadTexture(buildRoadMask([tile(0, 0, "straight")])), buildRoadMask([tile(0, 0, "straight")]));
    const shader = {
      uniforms: {} as Record<string, { value: unknown }>,
      vertexShader: "#include <common>\n#include <begin_vertex>",
      fragmentShader: "#include <common>\n#include <color_fragment>\n#include <roughnessmap_fragment>",
    };
    material.onBeforeCompile(shader as unknown as Parameters<typeof material.onBeforeCompile>[0], undefined as never);
    expect(Object.keys(shader.uniforms).sort()).toEqual(["uRoadInfo", "uRoadMap"]);
    expect(shader.vertexShader).toContain("vGroundPos = position");
    expect(shader.fragmentShader).toContain("roadWet = 1.0");
    expect(shader.fragmentShader).toContain("roughnessFactor = mix(");
  });
});