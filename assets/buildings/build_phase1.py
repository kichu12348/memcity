"""Memcity Phase 1. Run in Blender's Text Editor or via Blender MCP.

Builds in a dedicated scene. All source vertices are authored in metres in
object space. Only the review lineup moves objects away from the origin.
"""
import json
import random
import struct
from collections import Counter
from pathlib import Path

import bmesh
import bpy
from mathutils import Matrix, Vector


OUT = Path("C:/Users/kichu/Desktop/memcity/assets/buildings")
SPECS = {
    "shack": ("function", 109, (4, 4, 3)),
    "house": ("function", 211, (5, 5, 4.5)),
    "tier_base": ("stack_base", 307, (6, 6, 2)),
    "tier_mid": ("stack_mid", 401, (6, 6, 2)),
    "tier_roof": ("stack_roof", 503, (6, 6, 1.5)),
}


BODY_COLOR = (.04, .045, .06, 1)
WINDOW_COLOR = (.02, .02, .02, 1)
WINDOW_EMISSION = (1, .82, .52, 1)
BODY_ROUGHNESS = .72
BODY_METALLIC = .08
WINDOW_STRENGTH = 3.5


def material(name, color, roughness):
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    shader = mat.node_tree.nodes.get("Principled BSDF")
    shader.inputs["Base Color"].default_value = (*color, 1)
    shader.inputs["Roughness"].default_value = roughness
    shader.inputs["Metallic"].default_value = 0
    mat.diffuse_color = (*color, 1)
    return mat


def apply_building_materials(body, windows):
    for mat, color in ((body, BODY_COLOR), (windows, WINDOW_COLOR)):
        mat.use_nodes = True
        mat.diffuse_color = color
        mat.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = color
    shader = body.node_tree.nodes["Principled BSDF"]
    shader.inputs["Roughness"].default_value = BODY_ROUGHNESS
    shader.inputs["Metallic"].default_value = BODY_METALLIC
    shader = windows.node_tree.nodes["Principled BSDF"]
    shader.inputs["Emission Color"].default_value = WINDOW_EMISSION
    shader.inputs["Emission Strength"].default_value = WINDOW_STRENGTH


def outline(x, y, cut):
    """Counterclockwise, clipped-corner rectangle, specified by half extents."""
    return [(-x+cut, -y), (x-cut, -y), (x, -y+cut), (x, y-cut),
            (x-cut, y), (-x+cut, y), (-x, y-cut), (-x, -y+cut)]


class Builder:
    def __init__(self, seed):
        self.bm = bmesh.new()
        self.uv = self.bm.loops.layers.uv.new("UVMap")
        self.rng = random.Random(seed)

    def face(self, verts, window=False):
        face = self.bm.faces.new(verts)
        face.material_index = int(window)
        face.smooth = False
        seed = tuple(self.rng.uniform(.05, .95) for _ in range(2)) if window else (0, 0)
        for loop in face.loops:
            loop[self.uv].uv = seed

    def path(self, points):
        return [self.bm.verts.new(p) for p in points]

    def bridge(self, a, b):
        for i in range(len(a)):
            j = (i + 1) % len(a)
            self.face([a[i], a[j], b[j], b[i]])

    def loft(self, levels, center=(0, 0), bottom=True, top=True):
        """Join successive clipped rectangles; height may be a roof function."""
        prev = None
        for x, y, cut, level in levels:
            ring = self.path([(px+center[0], py+center[1],
                               level(px, py) if callable(level) else level)
                              for px, py in outline(x, y, cut)])
            if prev is not None:
                self.bridge(prev, ring)
            elif bottom:
                self.face(ring[::-1])
            prev = ring
        if top:
            self.face(prev)
        return prev

    def block(self, x, y, z0, z1, width, depth, cut=.06):
        self.loft([(width/2, depth/2, cut, z) for z in (z0, z1)], (x, y))

    def window(self, side, wall, along, width, low, high):
        # Local horizontal tangent and exterior normal rotate together.
        nx, ny = [(0, -1), (1, 0), (0, 1), (-1, 0)][side]
        distance = wall + .02
        corners = [(along-width/2, low), (along+width/2, low),
                   (along+width/2, high), (along-width/2, high)]
        self.face(self.path([(nx*distance-ny*u, ny*distance+nx*u, z)
                             for u, z in corners]), window=True)

    def finish(self, name, materials, scene):
        self.bm.normal_update()
        mesh = bpy.data.meshes.new(name)
        for mat in materials:
            mesh.materials.append(mat)
        self.bm.to_mesh(mesh)
        self.bm.free()
        mesh.update()
        obj = bpy.data.objects.new(name, mesh)
        scene.collection.objects.link(obj)
        return obj


def shack(b):
    def slope(z):
        return lambda x, y: z - .19*x
    b.loft([(1.79, 1.73, .12, 0), (1.79, 1.73, .12, .17),
            (1.66, 1.60, .10, .24), (1.66, 1.60, .10, slope(2.38)),
            (2, 2, .10, slope(2.38)), (2, 2, .10, slope(2.62))])
    # Front stoop and projecting door surround under the long shed eave.
    b.block(.73, -1.75, 0, .16, 1.15, .48)
    b.block(.73, -1.62, .15, 2.08, .92, .14)
    b.window(0, 1.69, .73, .47, 1.16, 1.90)
    b.window(0, 1.60, -.73, 1.18, .93, 1.66)
    for side in (1, 3):
        b.window(side, 1.66, -.31, 1.34, 1.01, 1.64)
    b.window(2, 1.60, .16, 1.32, 1.15, 1.65)


def house(b):
    b.loft([(2.19, 2.03, .13, 0), (2.19, 2.03, .13, .31),
            (2.09, 1.96, .09, .39), (2.09, 1.96, .09, 2.68)])
    # A five-sided gable prism with its own deep, continuous folded eave.
    ridge = -.32
    def section(points, depth):
        # Order runs around the X/Z section, outward toward the front (-Y).
        front = b.path([(x, -depth, z) for x, z in points])
        back = b.path([(x, depth, z) for x, z in points])
        b.face(front)
        b.face(back[::-1])
        b.bridge(back, front)
    section([(-2.09, 2.68), (2.09, 2.68), (ridge, 4.22)], 1.96)
    section([(-2.5, 2.42), (ridge, 4.22), (2.5, 2.42),
             (2.5, 2.70), (ridge, 4.5), (-2.5, 2.70)], 2.5)
    b.block(.92, -2.19, 0, .19, 1.52, .60)
    b.block(.92, -2.06, .19, .34, 1.32, .44)
    b.block(.92, -1.99, .34, 2.20, 1.08, .16)
    b.block(.92, -2.15, 2.19, 2.37, 1.52, .68)
    b.window(0, 2.07, .92, .46, 1.18, 2.00)
    for x in (-1.25, -.53):
        b.window(0, 1.96, x, .61, .98, 1.93)
    b.window(0, 1.96, ridge, .56, 2.86, 3.47)
    for side in (1, 3):
        for y in (-.89, .60):
            b.window(side, 2.09, y, .98, .96, 1.91)
    for x in (-1.07, 1.01):
        b.window(2, 1.96, x, 1.05, 1.02, 1.90)
    b.block(1.40, .82, 3.02, 4.02, .52, .70)
    b.block(1.40, .82, 4.02, 4.15, .65, .83)


def tier_base(b):
    b.loft([(3, 3, .24, 0), (3, 3, .24, .19),
            (2.69, 2.69, .23, .25), (2.69, 2.69, .23, 1.65),
            (3, 3, .24, 1.72), (3, 3, .24, 2)])
    for x in (-2.62, 2.62):
        for y in (-2.62, 2.62):
            b.block(x, y, .19, 1.72, .50, .50, .09)
    for side in range(4):
        for along in (-1.70, 1.70):
            b.window(side, 2.69, along, 1.15, .53, 1.46)
        for along in (-.40, .40):
            b.window(side, 2.69, along, .68, .26, 1.54)


def tier_mid(b):
    b.loft([(3, 3, .24, 0), (3, 3, .24, .19),
            (2.87, 2.87, .22, .27), (2.87, 2.87, .22, 1.60),
            (3, 3, .24, 1.67), (3, 3, .24, 2)], bottom=False)
    for side in range(4):
        for center in (-1.48, 1.48):
            for offset in (-.55, .55):
                b.window(side, 2.87, center+offset, .96, .50, 1.39)


def tier_roof(b):
    # Trace up and over the coping, then down to the inset roof deck.
    b.loft([(3, 3, .24, 0), (3, 3, .24, .38),
            (2.95, 2.95, .22, .44), (2.70, 2.70, .20, .44),
            (2.70, 2.70, .20, .18)], bottom=False)
    b.loft([(1.48, .99, .14, .18), (1.48, .99, .14, .31),
            (1.34, .88, .12, .38), (1.34, .88, .12, 1.25),
            (1.48, 1.0, .13, 1.28), (1.48, 1.0, .13, 1.43),
            (1.39, .91, .11, 1.50)], center=(-.38, .23), bottom=False)
    for along in (-.98, .22):
        b.window(0, .65, along, .97, .73, 1.06)
    b.window(1, .96, .23, .94, .73, 1.06)


BUILDERS = dict(shack=shack, house=house, tier_base=tier_base,
                tier_mid=tier_mid, tier_roof=tier_roof)


def bounds(obj):
    points = [obj.matrix_world @ v.co for v in obj.data.vertices]
    return [[round(op(p[i] for p in points), 6) for i in range(3)]
            for op in (min, max)]


def inspect_mesh(obj, name, imported=False, expected_dims=None):
    mesh = obj.data
    mesh.calc_loop_triangles()
    lo, hi = bounds(obj)
    dims = [round(b-a, 6) for a, b in zip(lo, hi)]
    target = expected_dims if expected_dims is not None else SPECS[name][2]
    assert all(abs(a-b) < 2e-6 for a,b in zip(dims, target)), (name, lo, hi)
    assert lo == [-hi[0], -hi[1], 0], (name, lo, hi)
    assert obj.matrix_world == Matrix.Identity(4)
    assert len(mesh.loop_triangles) <= 1000 and len(mesh.materials) == 2
    assert len(mesh.uv_layers) == 1
    layer = mesh.uv_layers[0]
    if not imported:
        assert layer.name == "UVMap"
    seeds = Counter()
    for face in mesh.polygons:
        assert face.area > 0, (name, "degenerate face", face.index)
        if imported:
            # glTF stores explicit corner normals, not Blender's smooth flag.
            assert all(mesh.corner_normals[i].vector.dot(face.normal) > .9999
                       for i in face.loop_indices), (name, "normal", face.index)
        else:
            assert not face.use_smooth
        coords = {tuple(round(x, 6) for x in layer.data[i].uv) for i in face.loop_indices}
        assert len(coords) == 1
        uv, = coords
        slot = mesh.materials[face.material_index].name.split(".")[0]
        if slot == "windows":
            assert len(face.vertices) == (3 if imported else 4)
            assert all(.05 <= n <= .95 for n in uv)
            seeds[uv] += 1
        else:
            assert slot == "body" and uv == (0, 0)
    assert seeds and all(n == (2 if imported else 1) for n in seeds.values())
    return dict(bbox=dict(min=lo, max=hi, width=dims[0], depth=dims[1], height=dims[2]),
                nativeHeight=dims[2], triangles=len(mesh.loop_triangles), windows=len(seeds)), seeds


def check_glb(path):
    data = path.read_bytes()
    assert len(data) <= 150_000 and data[:4] == b"glTF"
    size, = struct.unpack_from("<I", data, 12)
    doc = json.loads(data[20:20+size])
    assert len(doc["nodes"]) == len(doc["meshes"]) == 1
    assert not any(doc.get(k) for k in ("images", "textures", "animations", "cameras"))
    prims = doc["meshes"][0]["primitives"]
    assert len(prims) == 2 and all("TEXCOORD_0" in p["attributes"] for p in prims)
    mats = {m["name"]: m for m in doc["materials"]}
    assert set(mats) == {"body", "windows"}
    body = mats["body"]["pbrMetallicRoughness"]
    def matches(actual, expected):
        return len(actual) == len(expected) and all(abs(a-b) < 1e-6 for a,b in zip(actual, expected))
    assert matches(body["baseColorFactor"], BODY_COLOR)
    assert abs(body["roughnessFactor"]-BODY_ROUGHNESS) < 1e-6
    assert abs(body["metallicFactor"]-BODY_METALLIC) < 1e-6
    assert matches(mats["windows"]["pbrMetallicRoughness"]["baseColorFactor"], WINDOW_COLOR)
    strength = mats["windows"]["extensions"]["KHR_materials_emissive_strength"]["emissiveStrength"]
    assert strength == WINDOW_STRENGTH and matches(mats["windows"]["emissiveFactor"], WINDOW_EMISSION[:3])
    assert "KHR_lights_punctual" not in doc.get("extensionsUsed", [])
    return len(data)


def round_trip(path, record, original_seeds, source, expected_dims=None):
    temp = bpy.data.scenes.new("GLB verification")
    bpy.context.window.scene = temp
    try:
        assert not temp.objects
        bpy.ops.import_scene.gltf(filepath=str(path))
        obj, = temp.objects
        actual, imported_seeds = inspect_mesh(obj, path.stem, imported=True, expected_dims=expected_dims)
        assert all(record[k] == v for k, v in actual.items())
        # Allow the glTF V-axis reversal to round-trip through float32.
        assert len(original_seeds) == len(imported_seeds)
        for uv in original_seeds:
            assert any(max(abs(a-b) for a, b in zip(uv, other)) < .000002
                       for other in imported_seeds)
        if path.stem == "tier_mid":
            assert len(imported_seeds) >= 8 and (0, 0) not in imported_seeds
            print(f"tier_mid.glb re-import PASS: {len(imported_seeds)} distinct nonzero "
                  f"window UV pairs across {sum(imported_seeds.values())} triangles.")
    finally:
        bpy.context.window.scene = source
        for obj in list(temp.objects):
            mesh = obj.data
            imported_materials = list(mesh.materials)
            bpy.data.objects.remove(obj, do_unlink=True)
            if not mesh.users:
                bpy.data.meshes.remove(mesh)
            for mat in imported_materials:
                if not mat.users:
                    bpy.data.materials.remove(mat)
        bpy.data.scenes.remove(temp)


def export_asset(scene, obj, name, role, seed, dims, dest):
    bpy.context.view_layer.update()
    bpy.ops.object.select_all(action="DESELECT")
    bpy.context.view_layer.objects.active = obj
    obj.select_set(True)
    record, seeds = inspect_mesh(obj, name, expected_dims=dims)
    path = dest / f"{name}.glb"
    bpy.ops.export_scene.gltf(filepath=str(path), export_format="GLB", use_selection=True,
                              use_active_scene=True, export_yup=True, export_apply=True,
                              export_texcoords=True, export_materials="EXPORT",
                              export_cameras=False, export_lights=False, export_animations=False)
    record.update(id=name, role=role, file=path.name, bytes=check_glb(path), modelSeed=seed)
    round_trip(path, record, seeds, scene, dims)
    return record


def build():
    OUT.mkdir(parents=True, exist_ok=True)
    # Only replace scenes and datablocks created by this generator.
    for old in list(bpy.data.scenes):
        if old.get("memcity_phase1"):
            for item in list(old.objects):
                if len(item.users_scene) == 1:
                    mesh = item.data if item.type == "MESH" else None
                    bpy.data.objects.remove(item, do_unlink=True)
                    if mesh and not mesh.users:
                        bpy.data.meshes.remove(mesh)
            bpy.data.scenes.remove(old)
    for mat in list(bpy.data.materials):
        if mat.get("memcity_phase1"):
            bpy.data.materials.remove(mat)
    if any(bpy.data.materials.get(n) for n in ("body", "windows")):
        raise ValueError("Run in a file with no existing body or windows material.")
    scene = bpy.data.scenes.new("Memcity · Phase 1")
    scene["memcity_phase1"] = True
    bpy.context.window.scene = scene
    scene.unit_settings.system = "METRIC"
    mats = (material("body", BODY_COLOR[:3], BODY_ROUGHNESS),
            material("windows", WINDOW_COLOR[:3], .5))
    apply_building_materials(*mats)
    for mat in mats:
        mat["memcity_phase1"] = True
    objects, records = {}, []
    for name, (role, seed, dims) in SPECS.items():
        builder = Builder(seed)
        BUILDERS[name](builder)
        obj = builder.finish(name, mats, scene)
        record = export_asset(scene, obj, name, role, seed, dims, OUT)
        if role == "function":
            record["sizeRangeBytes"] = [0, 64] if name == "shack" else [64, 256]
        objects[name] = obj
        records.append(record)
    manifest = dict(units="meters", bboxAxes="Blender XYZ", gltfUpAxis="Y",
                    stackStep=2.0, assets=records)
    if (OUT / "manifest.json").exists():
        previous = json.loads((OUT / "manifest.json").read_text(encoding="utf-8"))
        records.extend(row for row in previous["assets"] if row["id"] not in SPECS)
    (OUT / "manifest.json").write_text(json.dumps(manifest, indent=2)+"\n", encoding="utf-8")
    arrange_review(scene, objects)
    return manifest


def night_lighting(scene):
    scene.world.use_nodes = True
    bg = scene.world.node_tree.nodes["Background"]
    bg.inputs["Color"].default_value = (.005, .008, .02, 1)
    bg.inputs["Strength"].default_value = .6
    moon_name = "Review · moonlight"
    moon = bpy.data.objects.get(moon_name)
    if moon is None:
        moon = bpy.data.objects.new(moon_name, bpy.data.lights.new(moon_name, "SUN"))
    if moon.name not in scene.objects:
        scene.collection.objects.link(moon)
    for obj in list(scene.collection.objects):
        if obj.type == "LIGHT" and obj != moon:
            scene.collection.objects.unlink(obj)
    moon.data.color = (.56, .73, 1)
    moon.data.energy = 2.8
    moon.data.angle = .23
    moon.rotation_euler = Vector((-.45, .85, -1.12)).to_track_quat("-Z", "Y").to_euler()


def arrange_review(scene, objects):
    # Positions along the viewing plane keep every model at the same screen scale.
    toward_camera = Vector((.43, -1, .49)).normalized()
    rotation = (-toward_camera).to_track_quat("-Z", "Y")
    right = rotation @ Vector((1, 0, 0))
    right.z = 0.0
    up = rotation @ Vector((0, 1, 0))
    positions = [-20.5, -13.6, -5.45, 3.10, 11.65, 21.05]
    for offset, obj in zip(positions, objects.values()):
        obj.location = right * offset
    stack = ["tier_base"] + ["tier_mid"]*3 + ["tier_roof"]
    for i, name in enumerate(stack):
        copy = bpy.data.objects.new(f"Tower {i+1} · {name}", objects[name].data)
        scene.collection.objects.link(copy)
        copy.location = right*positions[-1] + Vector((0, 0, i*2))

    scene.render.engine = "BLENDER_EEVEE"
    scene.world = bpy.data.worlds.new("Review · blue hour")
    night_lighting(scene)
    scene.view_settings.view_transform = "AgX"
    ground_mat = material("Review · slate", (.046, .064, .104), .94)
    ground_mat["memcity_phase1"] = True
    bpy.ops.mesh.primitive_plane_add(size=350, location=(0, 0, -.012))
    floor = bpy.context.object
    floor.name = "Review · ground"
    floor.data.materials.append(ground_mat)

    camera = bpy.data.cameras.new("Lineup")
    eye = bpy.data.objects.new("Review · camera", camera)
    scene.collection.objects.link(eye)
    eye.location = toward_camera * 70 + up * 3.38
    eye.rotation_euler = rotation.to_euler()
    camera.type, camera.ortho_scale = "ORTHO", 53.5
    scene.camera = eye
    scene.render.resolution_x, scene.render.resolution_y = 2560, 730
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = "PNG"

    caption = material("Review · captions", (.65, .76, .92), 1)
    caption_shader = caption.node_tree.nodes.get("Principled BSDF")
    caption_shader.inputs["Emission Color"].default_value = (.58, .69, .86, 1)
    caption_shader.inputs["Emission Strength"].default_value = .72
    caption["memcity_phase1"] = True
    for pos, label in zip(positions, [*objects, "base + 3 mid + roof"]):
        curve = bpy.data.curves.new(label, "FONT")
        curve.body, curve.align_x, curve.size = label, "CENTER", .48
        curve.materials.append(caption)
        text = bpy.data.objects.new(label + " · caption", curve)
        scene.collection.objects.link(text)
        text.rotation_euler = eye.rotation_euler
        text.location = right*pos - up*2.95 + toward_camera*10

    bpy.ops.object.select_all(action="DESELECT")
    for area in bpy.context.screen.areas:
        if area.type == "VIEW_3D":
            space = area.spaces.active
            space.camera = eye
            space.overlay.show_overlays = False
            space.show_gizmo = False
            space.region_3d.view_perspective = "CAMERA"
            space.region_3d.view_camera_zoom = 8
            space.shading.type = "MATERIAL"
            space.shading.use_scene_world = True
            space.shading.use_scene_lights = True
            area.tag_redraw()
    bpy.context.view_layer.update()


def capture_viewport(filename="lineup.png"):
    """Capture the camera-framed material-preview viewport after its redraw."""
    scene = bpy.context.scene
    scene.render.filepath = str(OUT / filename)
    area = next(a for a in bpy.context.screen.areas if a.type == "VIEW_3D")
    area.spaces.active.camera = scene.camera
    area.spaces.active.region_3d.view_perspective = "CAMERA"
    region = next(r for r in area.regions if r.type == "WINDOW")
    with bpy.context.temp_override(area=area, region=region):
        bpy.ops.wm.redraw_timer(type="DRAW_WIN_SWAP", iterations=1)
        bpy.ops.render.opengl(write_still=True, view_context=True)


if __name__ == "__main__":
    build()
    if not bpy.app.background:
        capture_viewport()
