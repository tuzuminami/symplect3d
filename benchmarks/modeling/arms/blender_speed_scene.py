# Scene of the speed measurement for the baseline arm. The harness fills in the edit.
import bpy

EDIT = float("@EDIT@")


def material(name, colour):
    made = bpy.data.materials.new(name)
    made.use_nodes = True
    made.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (*colour, 1)
    return made


def add(name, mesh, place, look):
    made = bpy.data.objects.new(name, mesh)
    made.location = place
    bpy.context.scene.collection.objects.link(made)
    if not mesh.materials:
        mesh.materials.append(look)
    return made


def box_mesh(name, x, y, z):
    points = [(i * x / 2, j * y / 2, k * z / 2) for i in (-1, 1) for j in (-1, 1) for k in (-1, 1)]
    faces = [(0, 1, 3, 2), (4, 6, 7, 5), (0, 4, 5, 1), (2, 3, 7, 6), (0, 2, 6, 4), (1, 5, 7, 3)]
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata(points, [], faces)
    return mesh


bpy.ops.mesh.primitive_cylinder_add(radius=0.03, depth=0.04, vertices=48)
stud = bpy.context.object.data
bpy.data.objects.remove(bpy.context.object)
slab, block = box_mesh("slab", 1, 0.8, 0.1), box_mesh("block", 0.14, 0.14, 0.1)
add("slab", slab, (0, 0, 0.05), material("grey", (0.3, 0.3, 0.32)))
paint, steel = material("paint", (0.1, 0.3, 0.7)), material("steel", (0.7, 0.6, 0.5))
for number in range(20):
    x, y = -0.38 + 0.19 * (number % 5), -0.285 + 0.19 * (number // 5)
    bevel = add(f"block_{number + 1}", block, (x, y, 0.15), paint).modifiers.new("round", "BEVEL")
    bevel.width, bevel.segments = 0.01, 4
    add(f"stud_{number + 1}", stud, (x + (EDIT if number == 0 else 0), y, 0.22), steel)
lamp = bpy.data.lights.new("key", "AREA")
lamp.energy, lamp.size = 60, 1
light = bpy.data.objects.new("key", lamp)
light.location, light.rotation_euler = (-1, -1.5, 2), (0.7, 0, -0.6)
bpy.context.scene.collection.objects.link(light)
