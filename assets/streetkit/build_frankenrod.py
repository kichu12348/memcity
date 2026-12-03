"""Model, animate and qualify the Frankenrod in a fresh Blender session."""
import json
import math
import struct
from pathlib import Path
from tempfile import TemporaryDirectory

import bmesh
import bpy
from mathutils import Matrix, Vector


OUT = Path("C:/Users/kichu/Desktop/memcity/assets/streetkit")
NAME = "vehicle_frankenrod"
CLIPS = ("WingFold", "WingFlap")
PALETTE = {
    "car_body": ((.025,.015,.045), .45, .45),
    "car_trim": ((.06,.065,.075), .35, .80),
    "wing_membrane": ((.03,.012,.035), .75, .05),
    "car_glass": ((.01,.02,.025), .15, .20),
    "glow_amber": ((.05,.02,0), .5, 0, (1,.52,.08), 5),
    "glow_ecto": ((.01,.05,.02), .5, 0, (.18,1,.32), 5.5),
    "glow_tail": ((.05,.01,.01), .5, 0, (1,.06,.08), 4.5),
}


def materials():
    result = {}
    for name,(rgb,rough,metal,*glow) in PALETTE.items():
        mat = bpy.data.materials.get(name) or bpy.data.materials.new(name)
        mat.use_nodes = True
        mat.diffuse_color = (*rgb,1)
        ports = mat.node_tree.nodes["Principled BSDF"].inputs
        ports["Base Color"].default_value = (*rgb,1)
        ports["Roughness"].default_value = rough
        ports["Metallic"].default_value = metal
        if glow:
            ports["Emission Color"].default_value = (*glow[0],1)
            ports["Emission Strength"].default_value = glow[1]
        result[name] = mat
    return result


class Mesh:
    def __init__(self, slots):
        self.bm = bmesh.new()
        self.slots = slots

    def ring(self, points):
        return [self.bm.verts.new(p) for p in points]

    def face(self, verts, material):
        f = self.bm.faces.new(verts)
        f.material_index = self.slots.index(material)
        f.smooth = False

    def bridge(self,a,b,mat):
        for i in range(len(a)):
            j = (i+1)%len(a)
            self.face([a[i],a[j],b[j],b[i]],mat)

    def loft(self, sections, mat, bands=None, cap=None):
        previous = None
        for i,points in enumerate(sections):
            ring = self.ring(points)
            if previous is None:
                self.face(ring[::-1],mat)
            else:
                self.bridge(previous,ring,bands[i-1] if bands else mat)
            previous = ring
        self.face(previous,cap or mat)

    def turned(self, origin, axis, profile, sides, mat, bands=None, cap=None, phase=0):
        axis = Vector(axis).normalized()
        ref = Vector((1,0,0)) if abs(axis.x)<.9 else Vector((0,1,0))
        u = (ref-axis*ref.dot(axis)).normalized()
        v = axis.cross(u)
        sections = []
        for distance,radius in profile:
            center = Vector(origin)+axis*distance
            sections.append([center + radius*(u*math.cos(a)+v*math.sin(a))
                             for a in (phase+math.tau*i/sides for i in range(sides))])
        self.loft(sections,mat,bands,cap)

    def rod(self,points,radii,mat,sides=4):
        path = [Vector(p) for p in points]
        chord = (path[-1]-path[0]).normalized()
        ref = Vector((0,0,1)) if abs(chord.z)<.88 else Vector((0,1,0))
        rings = []
        for i,p in enumerate(path):
            axis = (path[min(i+1,len(path)-1)]-path[max(0,i-1)]).normalized()
            u = ref.cross(axis).normalized()
            v = axis.cross(u)
            rings.append([p+radii[i]*(u*math.cos(a)+v*math.sin(a))
                          for a in (math.tau*j/sides for j in range(sides))])
        self.loft(rings,mat)

    def finish(self,name,scene,mats):
        # Each component is a closed volume.
        bmesh.ops.recalc_face_normals(self.bm,faces=list(self.bm.faces))
        bmesh.ops.triangulate(self.bm,faces=list(self.bm.faces))
        assert all(e.is_manifold for e in self.bm.edges), name
        assert all(f.calc_area()>1e-10 for f in self.bm.faces), name
        mesh = bpy.data.meshes.new(name)
        self.bm.to_mesh(mesh)
        self.bm.free()
        for key in self.slots:
            mesh.materials.append(mats[key])
        mesh.update()
        obj = bpy.data.objects.new(name,mesh)
        scene.collection.objects.link(obj)
        return obj


BODY,TRIM,GLASS,AMBER,ECTO,TAIL = "car_body","car_trim","car_glass","glow_amber","glow_ecto","glow_tail"
SKIN = "wing_membrane"


def framed_panel(m, perimeter, normal, fill, inset=.85, depth=.014):
    # A raised bevel frames the pane. Both rings follow the supplied plane.
    points = [Vector(p) for p in perimeter]
    center = sum(points,Vector())/len(points)
    outward = Vector(normal).normalized()
    m.loft([points,[center+(p-center)*inset+outward*depth for p in points]],
           TRIM,cap=fill)


def chassis(m):
    stations = [(-2.01,.54,.36,.68),(-1.65,.82,.24,.85),
                (.10,.76,.24,.86),(.64,.66,.27,.85),(1.63,.53,.30,.76),
                (2.02,.43,.37,.66)]
    rings = []
    for y,w,l,h in stations:
        rings.append([(x,y,z) for x,z in [(-w*.82,l),(w*.82,l),(w,h-.075),
                       (w*.77,h),(0,h+.045),(-w*.77,h),(-w,h-.075)]])
    m.loft(rings,BODY)
    # Coffered coach cabin and arched rain gutters above its steep, glazed ends.
    def cabin(y,w,base,eave,crown):
        return [(x,y,z) for x,z in [(-w,base),(w,base),(w,eave),(w*.73,crown-.042),
                                     (0,crown),(-w*.73,crown-.042),(-w,eave)]]
    m.loft([cabin(-1.58,.64,.77,1.31,1.49),cabin(-1.40,.67,.77,1.36,1.54),
            cabin(-.03,.67,.81,1.36,1.54),cabin(.29,.61,.82,1.24,1.42)],BODY)
    # Pointed rear coach window and a split windshield.
    def rear_pane(x,z):
        return (x,-1.59,z)
    for side in (-1,1):
        outline=[(.045,.945),(.49,.945),(.49,1.222),(.295,1.38),(.045,1.29)]
        framed_panel(m,[rear_pane(side*x,z) for x,z in outline],(0,-1,0),GLASS)
        framed_panel(m,[(side*x,.297,z-.046) for x,z in outline],(0,1,0),GLASS)
        # Twin lancet windows on the flat sides of the coach.
        for cy,half in ((-1.03,.293),(-.39,.255)):
            yz=[(cy-half,.921),(cy+half,.921),(cy+half,1.202),
                (cy,1.326),(cy-half,1.202)]
            framed_panel(m,[(side*.676,y,z) for y,z in yz],(side,0,0),GLASS,.88)
        # Shoulder rails, then the large transverse hinge journal.
        m.rod([(side*.68,-1.48,.896),(side*.68,.02,.896)],[.029,.022],TRIM,3)
        m.turned((side*.655,-.25,1.095),(side,0,0),[(0,.113),(.22,.087)],6,TRIM)
    # Stitched central spine changes height with the hood and the roof crown.
    m.rod([(0,.32,.905),(0,.65,.905),(0,1.63,.808),(0,1.98,.721)],
          [.025,.024,.019,.014],TRIM)
    for y,z in ((.58,.909),(.93,.880),(1.28,.846),(1.61,.814),
                (-1.17,1.546),(-.84,1.546),(-.51,1.546)):
        m.rod([(-.105,y-.036,z-.002),(.105,y+.036,z+.001)],[.019,.019],TRIM,3)
    m.rod([(0,-1.36,1.545),(0,-.10,1.545)],[.019,.019],TRIM)


def hardware(m):
    for side in (-1,1):
        for cy in (-1.33,1.29):
            # A stepped, domed fender sweeps over a canted hover bell.
            rings = []
            for dy,w,low,high in [(-.68,.103,.43,.56),(-.26,.237,.44,.86),
                                 (.19,.237,.48,.895),(.65,.105,.41,.56)]:
                x = side*.787
                rings.append([(x+u,cy+dy,z) for u,z in
                              [(-w*.86,low),(w*.86,low),(w,high-.080),
                               (0,high),(-w,high-.080)]])
            m.loft(rings,BODY)
            axis=(side*.48,-.24,-1)
            m.turned((side*.78,cy,.53),axis,[(0,.214),(.415,.201),(.39,.139)],6,TRIM,
                     [TRIM,BODY],ECTO)
        # Cast-iron neck bolt with a broad hexagonal head outside each front fender.
        m.turned((side*.89,1.10,.696),(side,0,.16),[(0,.068),(.131,.068),
                 (.134,.135),(.225,.135)],6,TRIM,phase=math.pi/6)
        # Forward lantern headlight with a projecting faceted amber lens.
        m.turned((side*.694,1.64,.724),(0,1,.08),[(0,.115),(.171,.181),
                 (.200,.153),(.263,.092)],7,TRIM,[BODY,TRIM,AMBER],AMBER)
        # Paired, deeply recessed rocket exhausts protrude through the rear apron.
        m.turned((side*.442,-1.72,.417),(side*.10,-1,.025),[(0,.128),(.375,.174),
                 (.375,.132),(.319,.095)],7,TRIM,[TRIM,ECTO,BODY],ECTO)
        cx=side*.60
        coffin=[(-.064,-.115),(.064,-.115),(.103,.044),(.074,.113),(-.074,.113),(-.103,.044)]
        # Lamps sit on the sloping stern outboard of the rear doors.
        m.loft([[(cx+x,-1.89,.72+z) for x,z in coffin],
                [(cx+.84*x,-2.019,.72+.84*z) for x,z in coffin]],TRIM,cap=TAIL)
    shield=[(-.328,.394),(0,.329),(.328,.394),(.328,.639),(0,.745),(-.328,.639)]
    framed_panel(m,[(x,2.032,z) for x,z in shield],(0,1,0),GLASS,.87)
    for i in range(-2,3):
        x=i*.108
        top=.698-abs(i)*.019
        m.rod([(x,2.057,top),(x,2.071,.44+abs(i)*.013)],
              [.042,.009],TRIM,3)


def wing_mesh():
    m=Mesh([SKIN,TRIM])
    wrist=(.69,.39,.145)
    # Ordered boundary from wrist along the leading edge, then around four
    # concave bays. The narrow rim closes the underside of the membrane.
    edge=[(1.35,.48,.138),(1.81,.33,.104),(2.13,.085,.047),
          (1.96,.047,.046),(1.85,-.076,.040),(1.81,-.25,.023),(1.84,-.48,-.003),
          (1.67,-.389,.006),(1.50,-.421,-.005),(1.376,-.56,-.018),(1.27,-.84,-.043),
          (1.10,-.656,-.022),(.94,-.631,-.019),(.789,-.710,-.034),(.64,-.92,-.062),
          (.51,-.685,-.041),(.32,-.507,-.032),(.14,-.403,-.031),(.065,-.382,-.030),
          (.0,0,.0)]
    outline=[wrist,*edge]
    upper=m.ring(outline)
    lower=m.ring([(x,y,z-.023) for x,y,z in outline])
    for i in range(1,len(upper)-1):
        m.face([upper[0],upper[i],upper[i+1]],SKIN)
        m.face([lower[0],lower[i+1],lower[i]],SKIN)
    m.bridge(lower,upper,SKIN)
    m.rod([(0,0,.012),(.31,.135,.103),(.69,.39,.158),(1.35,.48,.150),
           (1.81,.33,.116),(2.13,.085,.049)],[.077,.067,.068,.050,.032,.006],TRIM,3)
    for point in (edge[6],edge[10],edge[14]):
        end=Vector(point)
        base=Vector(wrist)
        middle=base.lerp(end,.51)+Vector((.035,.019,.027))
        m.rod([base+Vector((0,0,.018)),middle,end],[.035,.026,.006],TRIM,3)
    return m


def animate(wing,side):
    # Values are for the right wing. Mirroring across X reverses Y and Z angles.
    poses = {
        "WingFold":[(1,(4,-28,-3)),(8,(-89,-14,-86)),(10,(-89,-14,-86))],
        "WingFlap":[(1,(4,-28,-3)),(12,(-5,26,0)),(24,(4,-28,-3))],
    }
    data=wing.animation_data_create()
    wing.rotation_mode="XYZ"
    for name,keys in poses.items():
        action=bpy.data.actions.new(wing.name+" "+name)
        data.action=action
        for frame,(x,y,z) in keys:
            wing.rotation_euler=tuple(math.radians(v) for v in (x,side*y,side*z))
            wing.keyframe_insert(data_path="rotation_euler",frame=frame,group="Hinge")
        slot=data.action_slot
        for layer in action.layers:
            for strip in layer.strips:
                bag=strip.channelbag(slot)
                for curve in bag.fcurves:
                    for key in curve.keyframe_points:
                        key.interpolation="BEZIER"
                        # A horizontal tangent at each extreme makes the flap
                        # loop join smoothly, including the first and last key.
                        key.handle_left_type=key.handle_right_type="FREE"
                        key.handle_left.y=key.handle_right.y=key.co.y
        data.action=None
        track=data.nla_tracks.new()
        track.name=name
        strip=track.strips.new(name,1,action)
        strip.action_slot=slot
        strip.extrapolation="NOTHING"
        track.mute=True
    wing.rotation_euler=tuple(math.radians(v) for v in (-89,-14*side,-86*side))


def pose(scene,wings,name,frame):
    for wing in wings:
        for t in wing.animation_data.nla_tracks:
            t.mute=t.name != name
    scene.frame_set(frame)
    bpy.context.view_layer.update()


def geometry_bounds(objects):
    points=[o.matrix_world @ v.co for o in objects for v in o.data.vertices]
    bounds=[[round(op(p[i] for p in points),6) for i in range(3)] for op in (min,max)]
    lo,hi=bounds
    return dict(min=lo,max=hi,width=round(hi[0]-lo[0],6),length=round(hi[1]-lo[1],6),
                height=round(hi[2]-lo[2],6))


def verify(path,source,objects,counts,expected):
    raw=path.read_bytes()
    n,=struct.unpack_from("<I",raw,12)
    doc=json.loads(raw[20:20+n])
    assert len(raw)<=150_000 and len(doc["meshes"])==len(doc["nodes"])==3
    assert {m["name"] for m in doc["materials"]}==set(PALETTE)
    assert not any(doc.get(k) for k in ("textures","images","cameras","skins"))
    assert "KHR_lights_punctual" not in doc.get("extensionsUsed",[])
    nodes=doc["nodes"]
    body=next(n for n in nodes if n["name"]=="frankenrod_body")
    wing_ids={i for i,n in enumerate(nodes) if n["name"] in ("wing_left","wing_right")}
    assert set(body["children"])==wing_ids
    for i in wing_ids:
        x=-.85 if nodes[i]["name"]=="wing_left" else .85
        assert max(abs(a-b) for a,b in zip(nodes[i]["translation"],(x,1.1,.25)))<1e-6
    clips=[a["name"] for a in doc["animations"]]
    assert sorted(clips)==sorted(CLIPS),clips
    for anim in doc["animations"]:
        targets={c["target"]["node"] for c in anim["channels"] if c["target"]["path"]=="rotation"}
        assert targets==wing_ids,(anim["name"],targets)
    print("Exported glTF clips:",", ".join(clips))
    temp=bpy.data.scenes.new("Frankenrod GLB import verification")
    temp.render.fps=24
    bpy.context.window.scene=temp
    try:
        bpy.ops.import_scene.gltf(filepath=str(path))
        all_objs=list(temp.objects)
        assert len(all_objs)==3 and all(o.type=="MESH" for o in all_objs)
        by_name={o.name.split(".")[0]:o for o in all_objs}
        wings=[by_name["wing_left"],by_name["wing_right"]]
        for o in all_objs:
            key=o.name.split(".")[0]
            o.data.calc_loop_triangles()
            assert len(o.data.loop_triangles)==counts[key]
        for w in wings:
            assert w.parent==by_name["frankenrod_body"]
            tracks=w.animation_data.nla_tracks
            assert {t.name for t in tracks}==set(CLIPS),[(t.name,t.strips[0].name) for t in tracks]
            w.animation_data.action=None
            for t in tracks:
                t.is_solo=False
        for name,frames in (("WingFold",(1,5,10)),("WingFlap",(1,12,24))):
            strips=[w.animation_data.nla_tracks[name].strips[0] for w in wings]
            for f in frames:
                imported_frame=round(strips[0].frame_start+f-1)
                pose(temp,wings,name,imported_frame)
                for w in wings:
                    key=w.name.split(".")[0]
                    q=w.matrix_local.to_quaternion()
                    target=expected[name,f,key]
                    assert abs(q.dot(target))>.9999,(key,name,f,list(q),list(target))
    finally:
        bpy.context.window.scene=source
        for o in list(temp.objects):
            bpy.data.objects.remove(o,do_unlink=True)
        bpy.data.scenes.remove(temp)
    return clips,len(raw)


def build():
    OUT.mkdir(parents=True,exist_ok=True)
    scene=bpy.data.scenes.new("Frankenrod")
    bpy.context.window.scene=scene
    scene.render.fps=24
    scene.frame_start,scene.frame_end=1,24
    scene.unit_settings.system="METRIC"
    mats=materials()
    mesh=Mesh([BODY,TRIM,GLASS,AMBER,ECTO,TAIL])
    chassis(mesh)
    hardware(mesh)
    body=mesh.finish("frankenrod_body",scene,mats)
    right=wing_mesh().finish("wing_right",scene,mats)
    left_mesh=right.data.copy()
    left_mesh.name="wing_left"
    left_mesh.transform(Matrix.Diagonal((-1,1,1,1)))
    left_mesh.flip_normals()
    left_mesh.update()
    left=bpy.data.objects.new("wing_left",left_mesh)
    scene.collection.objects.link(left)
    wings=[left,right]
    for side,wing in ((-1,left),(1,right)):
        wing.parent=body
        wing.location=(side*.85,-.25,1.1)
        animate(wing,side)
    objects=[body,*wings]
    counts={o.name:len(o.data.polygons) for o in objects}
    print("Triangle audit:",counts)
    assert sum(counts.values())<=1400,counts
    expected={}
    for name,frames in (("WingFold",(1,5,10)),("WingFlap",(1,12,24))):
        for f in frames:
            pose(scene,wings,name,f)
            for w in wings:
                expected[name,f,w.name]=w.matrix_local.to_quaternion()
    for w in wings:
        assert abs(expected["WingFlap",1,w.name].dot(expected["WingFlap",24,w.name]))>.999999
        assert abs(expected["WingFlap",1,w.name].dot(expected["WingFlap",12,w.name]))<.95
    pose(scene,wings,"WingFlap",1)
    flight=geometry_bounds(objects)
    pose(scene,wings,"WingFold",10)
    folded=geometry_bounds(objects)
    for o in objects:
        o.select_set(True)
    bpy.context.view_layer.objects.active=body
    with TemporaryDirectory(prefix=".frankenrod-",dir=OUT) as staging:
        dest=Path(staging)
        path=dest/(NAME+".glb")
        bpy.ops.export_scene.gltf(filepath=str(path),export_format="GLB",use_selection=True,
                                  use_active_scene=True,export_yup=True,export_apply=False,
                                  export_materials="EXPORT",export_animations=True,
                                  export_nla_strips=True,export_animation_mode="NLA_TRACKS",
                                  export_merge_animation="NLA_TRACK",export_force_sampling=True,
                                  export_anim_slide_to_zero=True,export_current_frame=True,
                                  export_cameras=False,export_lights=False)
        clips,size=verify(path,scene,objects,counts,expected)
        manifest_path=OUT/"manifest.json"
        manifest=json.loads(manifest_path.read_text(encoding="utf-8")) if manifest_path.exists() else {}
        entry=manifest.get("vehicle",{})
        if not isinstance(entry,dict):
            entry={}
        entry.update(file=path.name,animations=list(CLIPS),triangles=sum(counts.values()),bytes=size,
                     bbox=flight,bboxPose="WingFlap frame 1",bboxAxes="Blender XYZ (meters)",
                     foldedBbox=folded,bodyBbox=geometry_bounds([body]))
        manifest["vehicle"]=entry
        (dest/"manifest.json").write_text(json.dumps(manifest,indent=2)+"\n",encoding="utf-8")
        path.replace(OUT/path.name)
        (dest/"manifest.json").replace(manifest_path)
    pose(scene,wings,"WingFlap",1)
    preview(scene)
    return dict(clips=clips,counts=counts,vehicle=entry)


def preview(scene):
    scene.render.engine="BLENDER_EEVEE"
    scene.world=bpy.data.worlds.new("Midnight blue")
    scene.world.use_nodes=True
    bg=scene.world.node_tree.nodes["Background"].inputs
    bg["Color"].default_value=(.005,.008,.02,1)
    bg["Strength"].default_value=.6
    scene.view_settings.view_transform="AgX"

    def light(name,kind,color,power,position,direction):
        data=bpy.data.lights.new(name,kind)
        data.color,data.energy=color,power
        obj=bpy.data.objects.new(name,data)
        scene.collection.objects.link(obj)
        obj.location=position
        obj.rotation_euler=Vector(direction).to_track_quat("-Z","Y").to_euler()
        return data
    moon=light("Moonlight","SUN",(.56,.73,1),2.8,(0,0,6),(-.45,.85,-1.12))
    moon.angle=.23
    # Broad sky reflection on the glass and iron, and a local pool of exhaust light.
    sky=light("Cool sky reflection","AREA",(.64,.72,1),420,(-2,-3,4),(2,3,-3))
    sky.shape,sky.size,sky.size_y="RECTANGLE",5,2.4
    edge=light("Moonlit flank reflection","AREA",(.53,.66,1),300,(4,1,3),(-4,-1,-2))
    edge.shape,edge.size,edge.size_y="RECTANGLE",3.5,1.1
    exhaust=light("Exhaust spill","POINT",(.18,1,.32),22,(0,-2,.22),(0,0,-1))
    exhaust.shadow_soft_size=.42
    floor_mat=bpy.data.materials.new("Review pavement")
    floor_mat.use_nodes=True
    shader=floor_mat.node_tree.nodes["Principled BSDF"].inputs
    shader["Base Color"].default_value=(.030,.043,.065,1)
    shader["Roughness"].default_value=.81
    floor=bpy.data.curves.new("Review pavement","CURVE")
    floor.dimensions="2D"
    floor.fill_mode="BOTH"
    spline=floor.splines.new("POLY")
    spline.points.add(3)
    for p,xy in zip(spline.points,[(-60,-60),(60,-60),(60,60),(-60,60)]):
        p.co=(*xy,0,1)
    spline.use_cyclic_u=True
    floor.materials.append(floor_mat)
    ground=bpy.data.objects.new("Review pavement",floor)
    ground.location.z=-.24
    scene.collection.objects.link(ground)
    camera=bpy.data.cameras.new("Rear chase")
    eye=bpy.data.objects.new("Rear chase",camera)
    scene.collection.objects.link(eye)
    direction=Vector((.52244,-.43838,.73135)).normalized()
    rot=(-direction).to_track_quat("-Z","Y")
    eye.rotation_euler=rot.to_euler()
    scene.camera=eye
    scene.render.resolution_x,scene.render.resolution_y=1920,1120
    scene.render.resolution_percentage=100
    scene.render.image_settings.file_format="PNG"
    camera.type="ORTHO"
    screen_x=rot @ Vector((1,0,0))
    screen_y=rot @ Vector((0,1,0))
    verts=[o.matrix_world @ v.co for o in scene.objects if o.type=="MESH" for v in o.data.vertices]
    def span(axis):
        coords=[p.dot(axis) for p in verts]
        return (min(coords)+max(coords))/2,max(coords)-min(coords)
    x,w=span(screen_x)
    y,h=span(screen_y)
    eye.location=direction*14+screen_x*x+screen_y*(y-.07)
    camera.ortho_scale=max(w,h*1920/1120)*1.17
    bpy.ops.object.select_all(action="DESELECT")
    for area in bpy.context.screen.areas:
        if area.type=="VIEW_3D":
            space=area.spaces.active
            space.camera=eye
            space.region_3d.view_perspective="CAMERA"
            space.overlay.show_overlays=space.show_gizmo=False
            space.shading.type="MATERIAL"
            space.shading.use_scene_world=space.shading.use_scene_lights=True
            area.tag_redraw()
    bpy.context.view_layer.update()


def capture():
    scene=bpy.context.scene
    scene.render.filepath=str(OUT/(NAME+".png"))
    area=next(a for a in bpy.context.screen.areas if a.type=="VIEW_3D")
    space=area.spaces.active
    space.camera=scene.camera
    space.region_3d.view_perspective="CAMERA"
    space.shading.type="MATERIAL"
    space.shading.use_scene_world=space.shading.use_scene_lights=True
    space.overlay.show_overlays=space.show_gizmo=False
    region=next(r for r in area.regions if r.type=="WINDOW")
    with bpy.context.temp_override(area=area,region=region):
        bpy.ops.wm.redraw_timer(type="DRAW_WIN_SWAP",iterations=1)
        bpy.ops.render.opengl(view_context=True,write_still=True)


if __name__=="__main__":
    build()
    if not bpy.app.background:
        capture()
