import type { BufferGeometry, Material, Mesh, Object3D } from "three";

/** `Mesh` with concrete (non-`any`) geometry and material types. */
export type TypedMesh = Mesh<BufferGeometry, Material | Material[]>;

/** Type guard for meshes (including InstancedMesh) that avoids three.js' `any` generics. */
export function isMesh(obj: Object3D): obj is TypedMesh {
  return "isMesh" in obj && obj.isMesh === true;
}
