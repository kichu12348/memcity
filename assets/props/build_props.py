"""Build and verify the six Memcity Halloween props in a dedicated Blender scene."""
import json
import math
import struct
from pathlib import Path
from tempfile import TemporaryDirectory

import bmesh
import bpy
from mathutils import Matrix, Vector


OUT = Path("C:/Users/kichu/Desktop/memcity/assets/props")
HOUSE = OUT.parent / "buildings" / "house.glb"
PALETTE = {
    "iron": ((.025, .028, .035), .55, .6),
    "stone": ((.055, .058, .068), .88, 0),
    "bark": ((.035, .025, .022), .92, 0),
    "pumpkin": ((.28, .06, .01), .72, 0),
    "stem": ((.04, .06, .02), .85, 0),
    "glow_warm": ((.05, .02, .01), .5, 0, (1, .48, .08), 4),
    "glow_eerie": ((.01, .05, .04), .5, 0, (.18, 1, .62), 4.5),
}


def material(name, rgb, roughness, metal, emission=None, strength=0):
    mat = bpy.data.materials.get(name) or bpy.data.materials.new(name)
    mat.use_nodes = True
    shader = mat.node_tree.nodes["Principled BSDF"].inputs
    shader["Base Color"].default_value = mat.diffuse_color = (*rgb, 1)
    shader["Roughness"].default_value = roughness
    shader["Metallic"].default_value = metal
    if emission:
        shader["Emission Color"].default_value = (*emission, 1)
        shader["Emission Strength"].default_value = strength
    return mat


def circle(x, y, z, radius, sides, phase=0):
    return [(x+radius*math.cos(a), y+radius*math.sin(a), z)
            for a in (phase+math.tau*i/sides for i in range(sides))]


class Builder:
    def __init__(self, slots):
        self.bm = bmesh.new()
        self.slots = slots

    def ring(self, points):
        return [self.bm.verts.new(p) for p in points]

    def face(self, verts, slot=0):
        face = self.bm.faces.new(verts)
        face.material_index = slot
        face.smooth = False
        return face

    def bridge(self, lower, upper, slot):
        for i in range(len(lower)):
            j = (i+1) % len(lower)
            self.face([lower[i], lower[j], upper[j], upper[i]], slot)

    def loft(self, rings, slot=0, tip=None):
        last = None
        for points in rings:
            ring = self.ring(points)
            if last is None:
                self.face(ring[::-1], slot)
            else:
                self.bridge(last, ring, slot)
            last = ring
        if tip is None:
            self.face(last, slot)
        else:
            apex = self.bm.verts.new(tip)
            for i, vert in enumerate(last):
                self.face([vert, last[(i+1) % len(last)], apex], slot)

    def radial(self, x, y, profile, sides, slot=0, phase=0, tip=None):
        self.loft([circle(x, y, z, radius, sides, phase) for z, radius in profile], slot, tip)

    def tube(self, path, sides, slot=0, phase=0):
        """Sweep a polygon around the tangent. A zero final radius makes a point."""
        centers = [Vector(p[:3]) for p in path]
        rings = []
        reference = Vector((0, 1, 0))
        for i, (center, point) in enumerate(zip(centers, path)):
            if point[3] == 0:
                break
            axis = (centers[min(i+1, len(path)-1)] - centers[max(i-1, 0)]).normalized()
            u = reference.cross(axis).normalized()
            v = axis.cross(u)
            rings.append([center + point[3]*(u*math.cos(a) + v*math.sin(a))
                          for a in (phase+math.tau*j/sides for j in range(sides))])
        self.loft(rings, slot, centers[-1] if path[-1][3] == 0 else None)

    def box(self, x0, x1, y0, y1, z0, z1, slot=0):
        self.loft([[(x0,y0,z), (x1,y0,z), (x1,y1,z), (x0,y1,z)] for z in (z0,z1)], slot)

    def object(self, name, scene):
        self.bm.normal_update()
        mesh = bpy.data.meshes.new(name)
        self.bm.to_mesh(mesh)
        self.bm.free()
        for mat in self.slots:
            mesh.materials.append(mat)
        mesh.update()
        obj = bpy.data.objects.new(name, mesh)
        scene.collection.objects.link(obj)
        return obj


def streetlamp(b):
    b.radial(0, 0, [(0,.20), (.11,.20), (.15,.163), (.28,.158), (.34,.121),
                     (.84,.105), (.91,.143), (.99,.106), (1.05,.069),
                     (3.13,.052), (3.18,.085), (3.25,.065)], 6)
    b.tube([(0,0,3.22,.063), (0,0,3.47,.064), (.10,0,3.66,.063),
            (.29,0,3.76,.057), (.48,0,3.74,.054), (.64,0,3.63,.050),
            (.69,0,3.48,.048), (.69,0,3.39,.044)], 6)
    # Tapered hexagonal light, with a recessed pane in each iron frame.
    cx = .69
    bottom = b.ring(circle(cx,0,2.73,.155,6))
    top = b.ring(circle(cx,0,3.15,.235,6))
    b.face(bottom[::-1])
    b.face(top)
    for i in range(6):
        j = (i+1) % 6
        outer = [bottom[i], bottom[j], top[j], top[i]]
        a,c,d,e = [v.co.copy() for v in outer]
        def pane(u,v):
            p = a.lerp(c,u).lerp(e.lerp(d,u),v)
            p.x = cx+(p.x-cx)*.96
            p.y *= .96
            return p
        inner = b.ring([pane(.075,.065),pane(.925,.065),pane(.925,.935),pane(.075,.935)])
        b.bridge(outer, inner, 0)
        b.face(inner, 1)
    b.radial(cx,0,[(2.60,.042),(2.67,.075),(2.73,.169)],6)
    b.radial(cx,0,[(3.15,.262),(3.19,.262),(3.335,.073),(3.40,.055)],6)


def pumpkin(b):
    rings = []
    for z,r in [(0,.148),(.105,.300),(.27,.350),(.409,.309),(.512,.192),(.482,.057)]:
        ring = []
        for i in range(20):
            a = math.tau*i/20
            radius = r*(1 if i%2 else .84)
            ring.append((radius*math.cos(a), radius*math.sin(a), z))
        rings.append(ring)
    b.loft(rings)


def pumpkin_stem(b):
    b.tube([(0,0,.468,.057),(-.018,.005,.532,.053),(-.009,.012,.587,.040),
            (.045,.026,.641,.032)], 6, slot=1)


def dead_tree(b):
    # The main leader changes direction at each fork. Five side limbs fan out
    # in three dimensions, with a few secondary forks sharing their junctions.
    b.tube([(0,0,0,.33),(.015,.02,.26,.235),(-.15,.06,1.14,.176),
            (.06,-.045,1.98,.143),(-.20,.05,2.67,.105),(.01,.17,3.25,.077),
            (-.14,.26,3.88,.048),(.14,.34,4.50,0)], 7, phase=.2)
    for v in b.bm.verts:
        if v.co.z < .05:
            v.co.z = 0
    limbs = [
        [(-.04,0,1.57,.133),(-.49,-.06,2.02,.106),(-.88,-.19,2.18,.078),
         (-1.12,-.30,2.55,.058),(-1.28,-.39,3.09,0)],
        [(.02,-.04,1.91,.13),(.45,-.17,2.31,.102),(.79,-.34,2.35,.083),
         (1.06,-.41,2.73,.053),(1.24,-.49,3.20,0)],
        [(-.14,.05,2.55,.093),(-.43,.55,2.78,.074),(-.65,.93,3.18,.051),
         (-.88,1.25,3.34,0)],
        [(-.08,.12,2.87,.088),(.08,-.35,3.24,.070),(.02,-.76,3.46,.050),
         (.19,-1.24,3.91,0)],
        [(-.05,.21,3.49,.069),(.23,.45,3.72,.054),(.47,.72,3.81,.039),
         (.70,.92,4.24,0)],
    ]
    for path in limbs:
        b.tube(path, 5)
    for path in [
        [(-.83,-.18,2.18,.063),(-1.05,.02,2.25,.042),(-1.24,.14,2.53,0)],
        [(.76,-.32,2.35,.059),(.78,-.52,2.73,.043),(.67,-.63,3.02,0)],
        [(-.45,.56,2.80,.053),(-.74,.59,3.08,.035),(-.82,.53,3.47,0)],
        [(-.12,.25,3.84,.049),(-.41,.14,4.08,.031),(-.53,.14,4.33,0)],
    ]:
        b.tube(path, 4)


def stone_plinth(b):
    def plinth(x,y,z):
        c = .055
        return [(-x+c,-y,z),(x-c,-y,z),(x,-y+c,z),(x,y-c,z),(x-c,y,z),
                (-x+c,y,z),(-x,y-c,z),(-x,-y+c,z)]
    b.loft([plinth(.4,.175,0),plinth(.4,.175,.12),plinth(.36,.15,.17)])


def tombstone(b):
    # The break interrupts the right-hand shoulder of the arched crown.
    contour = [(-.32,.13),(.32,.13),(.32,.95),(.245,.973),(.257,1.064),
               (.173,1.15),(.044,1.204),(-.091,1.193),(-.222,1.136),(-.32,1.016)]
    angle = math.radians(6)
    def ring(y, inset):
        points = []
        for x,z in contour:
            x *= 1-inset
            z = .67+(z-.67)*(1-inset*.54)
            h = z-.13
            points.append((x*math.cos(angle)-h*math.sin(angle),y,
                           .13+x*math.sin(angle)+h*math.cos(angle)))
        return points
    # X/Z ring normals face -Y, so extrude from the back towards the front.
    b.loft([ring(.108,.065),ring(.083,0),ring(-.083,0),ring(-.108,.065)])


def iron_fence(b):
    # Each boundary carries half of the same post. Its mirror in the next
    # module completes the post without doubling its visible thickness.
    for edge, inward in ((-2,1),(2,-1)):
        rings = []
        for z,wx,wy in [(0,.103,.125),(.12,.103,.125),(.16,.078,.090),
                        (1.36,.078,.090),(1.40,.103,.120),(1.45,.103,.120),
                        (1.49,.075,.083)]:
            pts = [(edge,-wy,z),(edge+inward*wx,-wy,z),(edge+inward*wx,wy,z),(edge,wy,z)]
            rings.append(pts if inward==1 else pts[::-1])
        b.loft(rings, tip=(edge,0,1.6))
    for z in (.34,1.16):
        b.box(-1.924,1.924,.018,.080,z,z+.090)
    for i in range(-4,5):
        x = i*.40
        b.radial(x,0,[(.14,.042),(1.31,.042),(1.365,.077)],
                 4, tip=(x,0,1.57))


def wisp(b):
    def crystal(path, sides):
        rings = [circle(x,y,z,r,sides,a) for x,y,z,r,a in path[1:-1]]
        base = b.bm.verts.new(path[0][:3])
        prev = b.ring(rings[0])
        for i in range(sides):
            b.face([prev[(i+1)%sides],prev[i],base])
        for pts in rings[1:]:
            ring = b.ring(pts)
            b.bridge(prev,ring,0)
            prev = ring
        top = b.bm.verts.new(path[-1][:3])
        for i in range(sides):
            b.face([prev[i],prev[(i+1)%sides],top])
    crystal([(-.045,0,0),(-.018,0,.27,.148,.1),(.015,.006,.41,.136,.35),
             (-.037,.012,.58,.068,.58),(.055,.023,.80)], 6)
    for x,y,z,r,h,k in [(-.204,-.015,.44,.042,.20,-.03),(.196,.075,.35,.054,.25,.033),
                         (.050,-.191,.59,.041,.17,.026)]:
        crystal([(x-k*.5,y,z-h/2),(x,y,z,r,.25),(x+k,y+.015,z+h/2)], 4)


def carve(obj, scene, profiles, front, back, glow=None):
    """Blind boolean recesses. Only the recessed back walls receive emission."""
    cutter_mesh = Builder([obj.data.materials[0]])
    for outline in profiles:
        area = sum(x*v-u*z for (x,z),(u,v) in zip(outline, outline[1:]+outline[:1]))
        points = outline if area > 0 else outline[::-1]
        cutter_mesh.loft([[(x,y,z) for x,z in points] for y in (back,front)])
    cutter = cutter_mesh.object("Temporary carving tool", scene)
    modifier = obj.modifiers.new("Carve recesses", "BOOLEAN")
    modifier.operation = "DIFFERENCE"
    modifier.solver = "EXACT"
    modifier.object = cutter
    bpy.context.view_layer.objects.active = obj
    bpy.ops.object.modifier_apply(modifier=modifier.name)
    bpy.data.objects.remove(cutter, do_unlink=True)
    recessed = [p for p in obj.data.polygons
                if all(abs(obj.data.vertices[i].co.y-back) < 1e-5 for i in p.vertices)]
    assert len(recessed) >= len(profiles), (obj.name, "missing recesses")
    if glow is not None:
        for p in recessed:
            p.material_index = glow


def pumpkin_face(obj, scene):
    left = [(-.189,.275),(-.054,.276),(-.117,.391)]
    right = [(-x,z) for x,z in left]
    grin = [(-.203,.229),(-.116,.200),(-.109,.167),(-.073,.172),(-.068,.204),
            (.010,.184),(.071,.209),(.110,.193),(.201,.239),(.151,.153),
            (.093,.130),(.050,.134),(.044,.156),(.010,.151),(.007,.124),
            (-.080,.132),(-.150,.160)]
    carve(obj,scene,[left,right,grin],-.6,-.177,glow=2)


def stone_engraving(obj, scene):
    cross = [(-.032,.45),(.032,.45),(.032,.73),(.135,.73),(.135,.787),
             (.032,.787),(.032,.90),(-.032,.90),(-.032,.787),(-.135,.787),
             (-.135,.73),(-.032,.73)]
    a = math.radians(6)
    tilted = [(x*math.cos(a)-(z-.13)*math.sin(a), .13+x*math.sin(a)+(z-.13)*math.cos(a))
              for x,z in cross]
    carve(obj,scene,[tilted],-.3,-.076)


SPECS = [
    ("prop_streetlamp","prop_street",streetlamp,("iron","glow_warm")),
    ("prop_pumpkin","prop_decor",pumpkin,("pumpkin","stem","glow_warm")),
    ("prop_dead_tree","prop_decor",dead_tree,("bark",)),
    ("prop_tombstone","prop_freed",tombstone,("stone",)),
    ("prop_iron_fence","prop_border",iron_fence,("iron",)),
    ("prop_wisp","prop_leak",wisp,("glow_eerie",)),
]


def bounds(mesh):
    return [Vector([f(v.co[i] for v in mesh.vertices) for i in range(3)]) for f in (min,max)]


def finalize(obj):
    mesh = obj.data
    lo,hi = bounds(mesh)
    mesh.transform(Matrix.Translation((-(lo.x+hi.x)/2,-(lo.y+hi.y)/2,-lo.z)))
    bm = bmesh.new()
    bm.from_mesh(mesh)
    bmesh.ops.triangulate(bm, faces=list(bm.faces))
    assert all(e.is_manifold for e in bm.edges), (obj.name,"open edge")
    assert all(f.calc_area() > 1e-10 for f in bm.faces), (obj.name,"degenerate triangle")
    assert len(bm.faces) <= 400, (obj.name,len(bm.faces))
    assert set(f.material_index for f in bm.faces) == set(range(len(mesh.materials)))
    bm.normal_update()
    bm.to_mesh(mesh)
    bm.free()
    mesh.update()


def append_detail(obj, build_detail):
    # Carve only the closed outer shell. Add the separate stem or plinth after
    # the Boolean so their overlapping attachment points retain both solids.
    builder = Builder(list(obj.data.materials))
    builder.bm.from_mesh(obj.data)
    build_detail(builder)
    builder.bm.to_mesh(obj.data)
    builder.bm.free()
    obj.data.update()


def measure(obj):
    assert obj.type == "MESH" and obj.matrix_world == Matrix.Identity(4)
    mesh = obj.data
    lo, hi = bounds(mesh)
    assert abs(lo.x+hi.x) < 1e-5 and abs(lo.y+hi.y) < 1e-5 and abs(lo.z) < 1e-6
    mesh.calc_loop_triangles()
    dims = [round(d,6) for d in hi-lo]
    return dims,len(mesh.loop_triangles)


def verify_file(path, dims, tris, slots, scene):
    data = path.read_bytes()
    assert data[:4] == b"glTF" and len(data) <= 60000
    n, = struct.unpack_from("<I",data,12)
    doc = json.loads(data[20:20+n])
    assert len(doc["meshes"]) == len(doc["nodes"]) == 1
    assert not any(doc.get(k) for k in ("images","textures","animations","cameras"))
    assert "KHR_lights_punctual" not in doc.get("extensionsUsed",[])
    prims = doc["meshes"][0]["primitives"]
    assert sum(doc["accessors"][p["indices"]]["count"] for p in prims) == 3*tris
    assert {m["name"] for m in doc["materials"]} == set(slots)
    for mat in doc["materials"]:
        color, rough, metal, *glow = PALETTE[mat["name"]]
        pbr = mat["pbrMetallicRoughness"]
        assert max(abs(a-b) for a,b in zip(pbr["baseColorFactor"],(*color,1))) < 1e-6
        assert abs(pbr.get("roughnessFactor",1)-rough) < 1e-6
        assert abs(pbr.get("metallicFactor",1)-metal) < 1e-6
        if glow:
            assert max(abs(a-b) for a,b in zip(mat["emissiveFactor"],glow[0])) < 1e-6
            assert mat["extensions"]["KHR_materials_emissive_strength"]["emissiveStrength"] == glow[1]
    temp = bpy.data.scenes.new("Prop import verification")
    bpy.context.window.scene = temp
    try:
        bpy.ops.import_scene.gltf(filepath=str(path))
        obj, = temp.objects
        assert measure(obj) == (dims,tris)
        assert all(obj.data.corner_normals[i].vector.dot(p.normal) > .999
                   for p in obj.data.polygons for i in p.loop_indices)
    finally:
        bpy.context.window.scene = scene
        for imported in list(temp.objects):
            bpy.data.objects.remove(imported,do_unlink=True)
        bpy.data.scenes.remove(temp)
    return len(data)


def build():
    OUT.mkdir(parents=True,exist_ok=True)
    scene = bpy.data.scenes.new("Memcity Halloween props")
    bpy.context.window.scene = scene
    scene.unit_settings.system = "METRIC"
    materials = {n:material(n,*values) for n,values in PALETTE.items()}
    models, records, sizes = {},[],{}
    with TemporaryDirectory(dir=OUT,prefix=".staging-") as staging:
        dest = Path(staging)
        for name,role,model,slots in SPECS:
            builder = Builder([materials[s] for s in slots])
            model(builder)
            obj = builder.object(name,scene)
            if model == pumpkin:
                pumpkin_face(obj,scene)
                append_detail(obj,pumpkin_stem)
            if model == tombstone:
                stone_engraving(obj,scene)
                append_detail(obj,stone_plinth)
            finalize(obj)
            bpy.context.view_layer.update()
            dims,tris = measure(obj)
            if model == iron_fence:
                assert dims == [4,.25,1.6]
            bpy.ops.object.select_all(action="DESELECT")
            bpy.context.view_layer.objects.active = obj
            obj.select_set(True)
            path = dest / (name+".glb")
            bpy.ops.export_scene.gltf(filepath=str(path),export_format="GLB",use_selection=True,
                                      use_active_scene=True,export_yup=True,export_apply=True,
                                      export_materials="EXPORT",export_texcoords=True,
                                      export_cameras=False,export_lights=False,export_animations=False)
            sizes[name] = verify_file(path,dims,tris,slots,scene)
            models[name] = obj
            records.append(dict(name=name,file=path.name,role=role,nativeHeight=dims[2],
                                footprint=dims[:2],triangles=tris))
        manifest = dict(units="meters",up="Y",origin="ground-center",props=records)
        (dest/"manifest.json").write_text(json.dumps(manifest,indent=2)+"\n",encoding="utf-8")
        for row in records:
            (dest/row["file"]).replace(OUT/row["file"])
        (dest/"manifest.json").replace(OUT/"manifest.json")
    stage(scene,models)
    return {"manifest":manifest,"fileBytes":sizes}


def stage(scene, models):
    before = set(scene.objects)
    bpy.ops.import_scene.gltf(filepath=str(HOUSE))
    house, = set(scene.objects)-before
    models["house"] = house
    scene.world = bpy.data.worlds.new("Props · midnight")
    scene.world.use_nodes = True
    bg = scene.world.node_tree.nodes["Background"].inputs
    bg["Color"].default_value = (.005,.008,.02,1)
    bg["Strength"].default_value = .6
    scene.render.engine = "BLENDER_EEVEE"
    scene.view_settings.view_transform = "AgX"
    light = bpy.data.lights.new("Moonlight","SUN")
    light.color,light.energy,light.angle = (.56,.73,1),2.8,.23
    moon = bpy.data.objects.new("Moonlight",light)
    scene.collection.objects.link(moon)
    moon.rotation_euler = Vector((-.45,.85,-1.12)).to_track_quat("-Z","Y").to_euler()
    bpy.ops.mesh.primitive_plane_add(size=250,location=(0,0,-.009))
    ground = bpy.context.object
    ground.name = "Review ground"
    ground.data.materials.append(material("Props · ground",(.046,.064,.104),.94,0))

    angle = Vector((.23,-1,.29)).normalized()
    rot = (-angle).to_track_quat("-Z","Y")
    right = Vector((-angle.y,angle.x,0)).normalized()
    up = rot @ Vector((0,1,0))
    camera = bpy.data.cameras.new("Prop lineup")
    eye = bpy.data.objects.new("Prop lineup",camera)
    scene.collection.objects.link(eye)
    eye.location = angle*48 + up*1.83 - right*.83
    eye.rotation_euler = rot.to_euler()
    camera.type,camera.ortho_scale = "ORTHO",22.9
    scene.camera = eye
    scene.render.resolution_x,scene.render.resolution_y = 3300,1020
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = "PNG"
    caption = material("Props · label",(.64,.74,.88),1,0,(.55,.65,.82),.7)
    placements = [("house",-8.96,"house · 4.5 m"),("prop_streetlamp",-4.68,"streetlamp"),
                  ("prop_pumpkin",-2.96,"pumpkin"),("prop_dead_tree",-.48,"dead tree"),
                  ("prop_tombstone",1.82,"tombstone"),("prop_iron_fence",5.43,"iron fence"),
                  ("prop_wisp",8.88,"wisp")]
    for name, offset, label in placements:
        obj = models[name]
        obj.location = right*offset
        if name == "prop_wisp":
            # Show all three orbiting shards from the review camera.
            obj.rotation_euler.z = math.radians(151)
        curve = bpy.data.curves.new(label,"FONT")
        curve.body,curve.align_x,curve.size = label,"CENTER",.149
        curve.materials.append(caption)
        title = bpy.data.objects.new(label+" caption",curve)
        scene.collection.objects.link(title)
        title.rotation_euler = eye.rotation_euler
        title.location = right*offset - up*1.10 + angle*6
    bpy.ops.object.select_all(action="DESELECT")
    for area in bpy.context.screen.areas:
        if area.type == "VIEW_3D":
            space = area.spaces.active
            space.camera = eye
            space.region_3d.view_perspective = "CAMERA"
            space.region_3d.view_camera_zoom = 4
            space.overlay.show_overlays = space.show_gizmo = False
            space.shading.type = "MATERIAL"
            space.shading.use_scene_world = space.shading.use_scene_lights = True
            area.tag_redraw()
    bpy.context.view_layer.update()


def capture():
    scene = bpy.context.scene
    area = next(a for a in bpy.context.screen.areas if a.type == "VIEW_3D")
    area.spaces.active.camera = scene.camera
    area.spaces.active.region_3d.view_perspective = "CAMERA"
    region = next(r for r in area.regions if r.type == "WINDOW")
    scene.render.filepath = str(OUT/"lineup.png")
    with bpy.context.temp_override(area=area,region=region):
        bpy.ops.wm.redraw_timer(type="DRAW_WIN_SWAP",iterations=1)
        bpy.ops.render.opengl(write_still=True,view_context=True)


if __name__ == "__main__":
    build()
    if not bpy.app.background:
        capture()
