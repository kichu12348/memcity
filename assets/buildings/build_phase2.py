"""Build the ten remaining Memcity assets and stage the complete kit in Blender."""
import importlib.util
import json
import math
from pathlib import Path
from tempfile import TemporaryDirectory

import bpy
from mathutils import Vector


OUT = Path("C:/Users/kichu/Desktop/memcity/assets/buildings")
spec = importlib.util.spec_from_file_location("memcity_shared", OUT / "build_phase1.py")
kit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(kit)


def rows(b, walls, columns, width, levels, pane_height):
    for side, wall in enumerate(walls):
        for z in levels:
            for u in columns[side % 2]:
                b.window(side, wall, u, width[side % 2], z, z + pane_height)


def shop_row(b):
    b.loft([(3.5, 2.5, .16, 0), (3.5, 2.5, .16, .22),
            (3.36, 2.24, .14, .29), (3.36, 2.24, .14, 2.57),
            (3.5, 2.5, .17, 2.65), (3.5, 2.5, .17, 3.50),
            (3.40, 2.40, .15, 3.60), (3.20, 2.20, .13, 3.60),
            (3.20, 2.20, .13, 3.34)])
    # Two wide display bays flank a pair of glazed entrance doors.
    for u in (-2.02, 2.02):
        b.window(0, 2.24, u, 2.20, .57, 2.36)
    for u in (-.39, .39):
        b.window(0, 2.24, u, .68, .31, 2.36)
    for side in (1, 3):
        b.window(side, 3.36, 0, 2.85, .76, 2.28)
    for u in (-1.72, 1.72):
        b.window(2, 2.24, u, 1.65, 1.39, 2.16)


def apartment_block(b):
    # Alternating recessed floors and cantilevered balcony/slab edges.
    levels = [(3, 3, .17, 0), (3, 3, .17, .30), (2.76, 2.70, .14, .38)]
    for z in (2.80, 5.25, 7.70, 10.15):
        levels.extend([(2.76, 2.70, .14, z), (3, 3, .17, z+.08),
                       (3, 3, .17, z+.37)])
        if z < 10:
            levels.append((2.76, 2.70, .14, z+.43))
    levels.append((2.88, 2.88, .17, 10.80))
    b.loft(levels)
    rows(b, (2.70, 2.76, 2.70, 2.76), ((-1.63, 0, 1.63), (-1.27, 1.27)),
         (1.10, 1.48), (3.72, 6.17, 8.62), 1.18)
    for side in range(4):
        for u in (-1.50, 1.50):
            b.window(side, (2.70, 2.76)[side % 2], u, 1.22, 1.03, 2.21)
    b.block(0, -2.76, .30, 2.52, 1.48, .23)
    b.window(0, 2.875, 0, .76, .66, 2.20)


def office_tower(b):
    b.loft([(3.5, 3.5, .20, 0), (3.5, 3.5, .20, .42),
            (3.22, 3.20, .16, .52), (3.22, 3.20, .16, 2.40),
            (3.38, 2.68, .19, 2.58), (3.38, 2.68, .19, 13.40),
            (3.38, 2.68, .19, 13.70), (2.80, 1.97, .17, 13.70),
            (2.80, 1.97, .17, 18.12), (2.68, 1.85, .16, 18.40)])
    rows(b, (3.20, 3.22, 3.20, 3.22), ((-1.43, 1.43),)*2,
         (2.28, 2.28), (.72,), 1.45)
    rows(b, (2.68, 3.38, 2.68, 3.38), ((-2.02, 0, 2.02), (-1.17, 1.17)),
         (1.66, 1.84), (3.03, 5.13, 7.23, 9.33, 11.43), 1.50)
    rows(b, (1.97, 2.80, 1.97, 2.80), ((-1.24, 1.24), (0,)),
         (2.05, 2.77), (14.10, 16.16), 1.41)


def skyscraper(b):
    b.loft([(4, 4, .54, 0), (4, 4, .54, .54), (3.65, 3.65, .56, .70),
            (3.65, 3.65, .56, 3.34), (3.20, 3.20, .52, 3.85),
            (3.20, 3.20, .52, 20.8), (2.58, 2.58, .43, 21.6),
            (2.58, 2.58, .43, 25.6), (1.30, 1.30, .31, 27.3),
            (.50, .50, .15, 27.9), (.22, .22, .08, 28.2)])
    ring = b.path([(x, y, 28.2) for x, y in kit.outline(.22, .22, .08)])
    apex = b.bm.verts.new((0, 0, 31.5))
    for i, v in enumerate(ring):
        b.face((v, ring[(i+1) % len(ring)], apex))
    for side in range(4):
        for u in (-2.08, 0, 2.08):
            b.window(side, 3.65, u, 1.12, 1.0, 2.99)
        for z in (4.25, 7.56, 10.87, 14.18, 17.49):
            for u in (-1.83, -.61, .61, 1.83):
                b.window(side, 3.20, u, .64, z, z+2.84)
        for u in (-1.32, 0, 1.32):
            b.window(side, 2.58, u, .67, 22.05, 25.19)


def mega_tower(b):
    # Broad podium, three receding office terraces and a lantern crown.
    b.loft([(5, 5, .58, 0), (5, 5, .58, .66), (4.80, 4.80, .56, .84),
            (4.80, 4.80, .56, 7.55), (5, 5, .58, 7.74), (5, 5, .58, 8.10),
            (4.04, 4.04, .44, 8.10), (4.04, 4.04, .44, 18.35),
            (4.22, 4.22, .46, 18.50), (4.22, 4.22, .46, 18.87),
            (3.11, 3.11, .36, 18.87), (3.11, 3.11, .36, 27.80),
            (3.26, 3.26, .37, 27.92), (3.26, 3.26, .37, 28.23),
            (2.09, 2.09, .25, 28.23), (2.09, 2.09, .25, 33.25),
            (1.28, 1.28, .18, 34.25), (1.28, 1.28, .18, 35.60),
            (.94, .94, .14, 36)])
    zones = [(4.80, (-3.05, -1.04, 1.04, 3.05), 1.47, (1.32, 4.47), 2.20),
             (4.04, (-2.59, 0, 2.59), 1.57, (8.65, 11.05, 13.45, 15.85), 1.66),
             (3.11, (-1.94, 0, 1.94), 1.14, (19.44, 22.15, 24.86), 2.00),
             (2.09, (-1.02, 1.02), 1.08, (28.84, 31.15), 1.49),
             (1.28, (0,), 1.32, (34.46,), .86)]
    for wall, columns, width, floors, height in zones:
        rows(b, (wall,)*4, (columns, columns), (width, width), floors, height)


def clock_face(b, side, wall, z):
    nx, ny = ((0,-1), (1,0), (0,1), (-1,0))[side]
    def point(u, v, d):
        return (nx*d-ny*u, ny*d+nx*u, z+v)
    def circle(radius, distance):
        angles = [2*math.pi*i/16 for i in range(16)]
        return b.path([point(radius*math.cos(a), radius*math.sin(a), distance) for a in angles])
    back = circle(1.19, wall)
    lip = circle(1.19, wall+.13)
    inset = circle(1.05, wall+.13)
    dial = circle(1.05, wall+.075)
    for a, c in ((back, lip), (lip, inset), (inset, dial)):
        b.bridge(a, c)
    b.face(dial)
    # The two broad luminous hands show 10:10 on each faceted dial.
    for angle, length, width, depth in ((150, .59, .14, .095), (30, .84, .11, .102)):
        dx, dy = math.cos(math.radians(angle)), math.sin(math.radians(angle))
        coords = [(t*dx-s*dy, t*dy+s*dx) for t, s in
                  ((-.08,-width/2), (length,-width/2), (length,width/2), (-.08,width/2))]
        b.face(b.path([point(u, v, wall+depth) for u, v in coords]), window=True)


def landmark_clocktower(b):
    b.loft([(3.5,3.5,.44,0), (3.5,3.5,.44,.46), (3.05,3.05,.38,.62),
            (3.05,3.05,.38,2.08), (2.23,2.23,.28,2.62), (1.83,1.83,.21,2.82),
            (1.83,1.83,.21,10.64), (2.16,2.16,.23,10.92),
            (2.16,2.16,.23,13.88), (2.39,2.39,.25,14.03),
            (2.39,2.39,.25,14.36), (1.90,1.90,.22,14.43),
            (.61,.61,.12,16.46), (.31,.31,.09,16.60), (.16,.16,.05,17.20)])
    for side in range(4):
        clock_face(b, side, 2.16, 12.41)
        for u in (-.46, .46):
            b.window(side, 1.83, u, .42, 6.96, 9.66)
        b.window(side, 3.05, 0, .92, .78, 1.83)


def extrude_xz(b, points, front_y, back_y):
    """Extrude a counterclockwise X/Z outline, including concave arch reveals."""
    front = b.path([(x, front_y, z) for x,z in points])
    back = b.path([(x, back_y, z) for x,z in points])
    b.face(front)
    b.face(back[::-1])
    b.bridge(back, front)


def gate(b):
    opening = [(-1.70,0), (-1.70,2.12), (-1.47,2.80), (-.84,3.32),
               (0,3.50), (.84,3.32), (1.47,2.80), (1.70,2.12), (1.70,0)]
    extrude_xz(b, [(-2.85,0), *opening, (2.85,0), (2.85,4.02),
                   (2.55,4.31), (-2.55,4.31), (-2.85,4.02)], -1.62, 1.62)
    for x in (-2.39, 2.39):
        b.block(x, 0, 0, .34, 1.22, 4, .13)
        b.block(x, 0, .34, 4.30, .90, 3.60, .12)
        b.block(x, 0, 4.30, 4.75, 1.20, 3.94, .16)
        for side in (0, 2):
            b.window(side, 1.80, x, .40, 1.69, 2.63)
    b.block(0, 0, 4.31, 4.55, 4.20, 3.48, .16)


def sign(b):
    b.block(0, 0, 0, .14, .48, .40, .04)
    b.block(0, 0, .14, .89, .15, .16, .025)
    b.block(0, 0, .89, 1.50, 1.20, .18, .06)
    for side in (0, 2):
        b.window(side, .09, 0, .98, 1.00, 1.39)


def broken_wall(b, side, wall, profile, thickness, base):
    """A thick wall with a deliberately irregular, piecewise-linear fracture."""
    nx, ny = ((0,-1), (1,0), (0,1), (-1,0))[side]
    poly = [(profile[0][0], base), (profile[-1][0], base), *reversed(profile)]
    def surface(distance):
        return b.path([(nx*distance-ny*u, ny*distance+nx*u, z) for u,z in poly])
    outer, inner = surface(wall), surface(wall-thickness)
    b.face(outer)
    b.face(inner[::-1])
    b.bridge(inner, outer)


def ruin_small(b):
    b.block(0, 0, 0, .26, 4.8, 4.4, .17)
    broken_wall(b, 0, 1.99, [(-2.15,2.80), (-1.52,3.25), (-.85,2.77),
                             (-.45,1.49), (.04,1.66), (.47,.91)], .27, .26)
    broken_wall(b, 1, 2.15, [(-1.64,.75), (-.62,1.06), (-.32,.89),
                             (.48,2.39), (.96,2.15), (1.72,2.70)], .27, .26)
    broken_wall(b, 2, 1.99, [(-2.15,2.62), (-1.25,2.23), (-.58,3.05),
                             (.16,2.70), (.97,3.80), (2.15,2.78)], .27, .26)
    broken_wall(b, 3, 2.15, [(-1.72,2.75), (-.68,2.50), (.32,2.86),
                             (1.72,2.73)], .27, .26)
    b.window(0, 1.99, -1.44, .80, .93, 1.66)
    b.window(2, 1.99, .85, .76, 1.45, 2.12)
    b.window(3, 2.15, -.30, .83, 1.08, 1.67)


def ruin_tall(b):
    b.loft([(3.4,3.25,.26,0), (3.4,3.25,.26,.42), (3.09,2.95,.22,.52),
            (3.09,2.95,.22,5.10), (3.24,3.10,.22,5.20), (3.24,3.10,.22,5.53)])
    broken_wall(b, 0, 2.92, [(-3,11.24), (-2.13,12.14), (-1.50,10.84),
                             (-.83,11.14), (-.42,8.31), (.31,8.59), (1.03,6.35)], .31, 5.53)
    broken_wall(b, 1, 3, [(-2.61,6.65), (-1.44,6.22), (-.99,7.55),
                           (.23,7.12), (1.04,10.35), (1.59,9.96), (2.61,11.80)], .31, 5.53)
    broken_wall(b, 2, 2.92, [(-3,11.41), (-1.75,10.62), (-.77,12.80),
                             (.25,12.32), (1.08,14.20), (2.02,13.07), (3,12.40)], .31, 5.53)
    broken_wall(b, 3, 3, [(-2.61,12.25), (-1.15,11.38), (-.42,12.02),
                          (.63,10.45), (1.22,11.85), (2.61,11.15)], .31, 5.53)
    # Partial interior floor is visible through the missing front-right corner.
    b.block(-.94, .15, 8.02, 8.34, 3.52, 5.02, .18)
    for side, wall, along, z in ((0,2.95,-1.91,1.04), (0,2.95,.39,3.27),
            (1,3.09,.95,1.24), (2,2.95,-.76,3.21), (3,3.09,.96,2.04),
            (0,2.92,-1.96,8.85), (1,3,1.72,8.07), (2,2.92,1.18,11.08),
            (3,3,-1.06,8.74)):
        b.window(side, wall, along, .95, z, z+1.13)


# Role, reproducible seed, design dimensions and optional function-size range.
ASSETS = [
    (shop_row, "function", 607, (7,5,3.6), [256,1024]),
    (apartment_block, "function", 701, (6,6,10.8), [1024,4096]),
    (office_tower, "function", 809, (7,7,18.4), [4096,16384]),
    (skyscraper, "function", 907, (8,8,31.5), [16384,65536]),
    (mega_tower, "function", 1009, (10,10,36), [65536,None]),
    (landmark_clocktower, "entry", 1103, (7,7,17.2), None),
    (gate, "export", 1201, (6,4,4.75), None),
    (sign, "string", 1301, (1.2,.4,1.5), None),
    (ruin_small, "ruin", 1409, (4.8,4.4,3.8), None),
    (ruin_tall, "ruin", 1511, (6.8,6.5,14.2), None),
]


def approved_scene():
    for source in bpy.data.scenes:
        if source.get("memcity_phase1"):
            return source
    with bpy.data.libraries.load(str(OUT / "phase1_lineup.blend")) as (src, dest):
        dest.scenes = [n for n in src.scenes if n.startswith("Memcity")]
    source, = dest.scenes
    return source


def stage(scene, source, models):
    angle = Vector((.43, -1, .49)).normalized()
    rotation = (-angle).to_track_quat("-Z", "Y")
    right = Vector((-angle.y, angle.x, 0)).normalized()
    up = rotation @ Vector((0, 1, 0))
    away = Vector((-angle.x, -angle.y, 0)).normalized()
    scene.world = source.world
    scene.render.engine = "BLENDER_EEVEE"
    scene.view_settings.view_transform = source.view_settings.view_transform
    for obj in source.objects:
        if obj.type == "LIGHT" or obj.name.startswith("Review · ground"):
            scene.collection.objects.link(obj)
    eye = source.camera.copy()
    eye.data = source.camera.data.copy()
    scene.collection.objects.link(eye)
    eye.name = "Complete kit · camera"
    eye.data.ortho_scale = 87
    eye.data.clip_end = 300
    eye.location = angle*85 + up*21
    eye.rotation_euler = rotation.to_euler()
    scene.camera = eye
    scene.render.resolution_x, scene.render.resolution_y = 3360, 2020
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = "PNG"
    caption_mat = next(o.data.materials[0] for o in source.objects if o.type == "FONT")

    near = [("shack",-37.2), ("house",-30.2), ("shop_row",-21.5), ("tier_base",-11.8),
            ("tier_mid",-2.1), ("tier_roof",7.6), ("gate",17.0), ("sign",24.4),
            ("ruin_small",32.0)]
    far = [("apartment_block",-35), ("office_tower",-23), ("skyscraper",-9.3),
           ("mega_tower",6.3), ("landmark_clocktower",21.9), ("ruin_tall",35.0)]
    for row, offset in ((near, 0), (far, 12.3)):
        for name, x in row:
            obj = models[name]
            obj.location = right*x + away*(offset / away.dot(up))
            label = bpy.data.curves.new(name + " label", "FONT")
            label.body, label.align_x, label.size = name, "CENTER", .60
            label.materials.append(caption_mat)
            text = bpy.data.objects.new(name + " · caption", label)
            scene.collection.objects.link(text)
            text.rotation_euler = eye.rotation_euler
            text.location = obj.location - up*3.00 + angle*12

    bpy.ops.object.select_all(action="DESELECT")
    for area in bpy.context.screen.areas:
        if area.type == "VIEW_3D":
            space = area.spaces.active
            space.camera = eye
            space.region_3d.view_perspective = "CAMERA"
            space.region_3d.view_camera_zoom = 4
            space.overlay.show_overlays = False
            space.show_gizmo = False
            space.shading.type = "MATERIAL"
            space.shading.use_scene_world = space.shading.use_scene_lights = True
            area.tag_redraw()
    bpy.context.view_layer.update()


def build():
    source = approved_scene()
    manifest_file = OUT / "manifest.json"
    manifest = json.loads(manifest_file.read_text(encoding="utf-8"))
    scene = bpy.data.scenes.new("Memcity · complete kit")
    bpy.context.window.scene = scene
    scene.unit_settings.system = "METRIC"
    mats = tuple(source.objects["shack"].data.materials)
    assert tuple(m.name for m in mats) == ("body", "windows")
    kit.apply_building_materials(*mats)
    kit.night_lighting(source)
    models, records = {}, {}

    # Use the approved geometry for the five review copies.
    for name in kit.SPECS:
        obj = source.objects[name].copy()
        scene.collection.objects.link(obj)
        models[name] = obj

    # Validate the entire batch before publishing any new GLB or manifest.
    with TemporaryDirectory(prefix=".phase2-", dir=OUT) as staging:
        dest = Path(staging)
        for make, role, seed, dims, byte_range in ASSETS:
            name = make.__name__
            builder = kit.Builder(seed)
            make(builder)
            obj = builder.finish(name, mats, scene)
            row = kit.export_asset(scene, obj, name, role, seed, dims, dest)
            if byte_range is not None:
                row["sizeRangeBytes"] = byte_range
            records[name] = row
            models[name] = obj
        previous = {row["id"]: row for row in manifest["assets"]}
        previous.update(records)
        manifest["assets"] = list(previous.values())
        (dest / "manifest.json").write_text(json.dumps(manifest, indent=2)+"\n", encoding="utf-8")
        for row in records.values():
            (dest / row["file"]).replace(OUT / row["file"])
        (dest / "manifest.json").replace(manifest_file)
    stage(scene, source, models)
    return manifest


if __name__ == "__main__":
    build()
    if not bpy.app.background:
        kit.capture_viewport("lineup_all.png")
