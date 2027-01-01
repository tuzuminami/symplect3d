"""Engine-neutral geometry of the modeling benchmark. See docs/modeling-benchmark.md.

Both arms hand over the same evidence: one triangle mesh per named object, in metres
with Z up, and PNG images of fixed cameras. Everything here works on that evidence
only, so no check depends on how an engine stores its shapes. The silhouette and Clay
images that people compare are drawn here for both arms from those meshes.
"""

from dataclasses import dataclass
import json
import math
import os
from pathlib import Path
import re
import stat

import cv2
import numpy as np


EVIDENCE_VERSION = 1
STAGES = ("mask", "draft", "lighting", "final")  # Images that an engine can render.
NAME = re.compile(r"[a-z][a-z0-9_]{0,63}")
GROUND = "ground"
DETAIL = "detail"
GROUND_TOP = 0.005  # The ground is not checked, so nothing of it may stand up.
MAX_TRIANGLES = 20_000_000
MAX_IMAGE_SIDE = 8192
FRAGMENTS = 2_000_000
# Rays that enter an object without leaving it. Above this share it bounds no volume.
OPEN_SHARE = 0.02
AXES = {"x": 0, "y": 1, "z": 2}
WELD = 1e-6  # Metres. Points of a rim within this distance are one point.
ROUNDING = 2 * float(np.finfo(np.float32).eps)  # Of a coordinate, on both sides of a sheet.
MAX_FILE_BYTES = 2 << 30
MIN_SPREAD = 1  # Of 255. A picture that varies less shows nothing.


class EvidenceError(ValueError):
    """The evidence breaks the contract."""


def need(ok, message):
    if not ok:
        raise EvidenceError(message)


@dataclass
class Mesh:
    vertices: np.ndarray
    faces: np.ndarray
    normals: np.ndarray = None

    def used(self):
        return self.vertices[np.unique(self.faces)]

    def bounds(self):
        points = self.used()
        return points.min(axis=0), points.max(axis=0)

    def centroid(self):
        """Centre of the surface, which exists for open meshes too."""
        a, b, c = (self.vertices[self.faces[:, i]] for i in range(3))
        area = np.linalg.norm(np.cross(b - a, c - a), axis=1)
        return ((a + b + c) / 3 * area[:, None]).sum(axis=0) / area.sum()

    def volume(self):
        a, b, c = (self.vertices[self.faces[:, i]] for i in range(3))
        return float(np.einsum("ij,ij->i", a, np.cross(b, c)).sum() / 6)

    def welded(self):
        """Triangles over merged points, without those that merging made into a line.

        Equal points are one point. At an open rim, points no farther apart than WELD are too,
        because the two sides of a seam may have been rounded differently.
        """
        points, weld = np.unique(self.vertices, axis=0, return_inverse=True)
        faces = unfolded(weld.reshape(-1)[self.faces])
        if len(rim := np.unique(unpaired_edges(faces))):
            to = np.arange(len(points))
            to[rim] = rim[join_points(points[rim])]
            faces = unfolded(to[faces])
        return points, faces

    def open_edges(self):
        """Edges that do not have as many triangles in one direction as in the other."""
        return len(unpaired_edges(self.welded()[1]))

    def flaw(self):
        """Why the surface does not bound a volume, or None.

        No triangle may lie on another one, whichever way it faces. The surface is then cut at
        every edge that more than two triangles share, as two blocks that touch along an edge do.
        Each piece must be closed for itself and hold a volume. Otherwise a sheet with two
        sides, or one that hangs on a solid, would count as closed.
        """
        points, faces = self.welded()
        side = Sides(faces)
        if count := np.count_nonzero(side.surplus()):
            return f"{count} open edges"
        opposite = np.concatenate([faces[:, 2], faces[:, 0], faces[:, 1]])
        if count := (len(opposite) - len(np.unique(side.edge * len(points) + opposite))) // 3:
            return f"{count} triangles that lie on another triangle"
        piece = side.pieces()
        # With edges of its own for every piece, pieces that meet at an edge are looked at apart.
        apart = np.unique(np.tile(piece, 3) * len(side.edges) + side.edge, return_inverse=True)[1]
        if count := np.count_nonzero(np.bincount(apart.reshape(-1), side.sign)):
            return f"{count} edges where more than two triangles meet without closed parts"
        if not len(faces):
            return "no volume"
        # Seen from a corner of its own, so that the place of a small piece costs no digits.
        corner = points[faces[np.unique(piece, return_index=True)[1], 0]][piece]
        a, b, c = (points[faces[:, i]] - corner for i in range(3))
        normal = np.cross(b - a, c - a)
        area = np.bincount(piece, np.linalg.norm(normal, axis=1) / 2)
        volume = np.abs(np.bincount(piece, np.einsum("ij,ij->i", a, normal) / 6))
        # A plate of this area and volume would be 2 * volume / area thick. The contract names no
        # least thickness, so only what the rounding of a coordinate can make counts as flat.
        reach = np.zeros(len(area))
        np.maximum.at(reach, piece, np.abs(points[faces]).max(axis=(1, 2)))
        thin = np.count_nonzero(2 * volume <= ROUNDING * reach * area)
        return f"{thin} parts without a volume" if thin else None


def unfolded(f):
    """The triangles with three different corners."""
    return f[(f[:, 0] != f[:, 1]) & (f[:, 1] != f[:, 2]) & (f[:, 2] != f[:, 0])]


class Sides:
    """The three sides of every triangle: first all 0 to 1, then 1 to 2, then 2 to 0."""

    def __init__(self, f):
        start, end = f.T.reshape(-1), np.concatenate([f[:, 1], f[:, 2], f[:, 0]])
        base = int(f.max()) + 1 if len(f) else 1
        keys, edge = np.unique(np.minimum(start, end) * base + np.maximum(start, end), return_inverse=True)
        self.edges = np.stack([keys // base, keys % base], axis=1)
        self.edge, self.sign = edge.reshape(-1), np.where(start < end, 1, -1)
        self.triangles = len(f)

    def surplus(self):
        """For every edge the uses in one direction less those in the other."""
        return np.bincount(self.edge, self.sign, len(self.edges))

    def pieces(self):
        """Number of the connected piece of every triangle. Only edges of two triangles connect."""
        order = np.argsort(self.edge, kind="stable")
        double = np.bincount(self.edge, minlength=len(self.edges))[self.edge[order]] == 2
        pairs = order[double].reshape(-1, 2) % max(1, self.triangles)
        root = np.arange(self.triangles)
        while len(pairs := pairs[root[pairs[:, 0]] != root[pairs[:, 1]]]):
            ends = np.sort(root[pairs], axis=1)
            np.minimum.at(root, ends[:, 1], ends[:, 0])
            while (root[root] != root).any():
                root = root[root]
        return np.unique(root, return_inverse=True)[1].reshape(-1)


def unpaired_edges(f):
    sides = Sides(f)
    return sides.edges[sides.surplus() != 0]


def join_points(points, near=WELD):
    """For every point the index of one that stands for it and is no farther away than `near`.

    Two near points share a cell in at least one of four shifted grids, because each of the
    three axes can part them in one grid only. The distance itself decides in the end.
    """
    to = np.arange(len(points))
    for shift in range(4):
        cells = np.floor(points[to].astype(float) / (4 * near) + shift / 4)
        _, first, group = np.unique(cells, axis=0, return_index=True, return_inverse=True)
        other = to[first[group.reshape(-1)]]
        to = np.where(np.linalg.norm(points - points[other], axis=1) <= near, other, to)
    return to


def merge(meshes):
    vertices, faces, normals, base = [], [], [], 0
    for mesh in meshes:
        vertices.append(mesh.vertices)
        faces.append(mesh.faces + base)
        normals.append(mesh.normals if mesh.normals is not None else np.zeros_like(mesh.vertices))
        base += len(mesh.vertices)
    if not vertices:
        return Mesh(np.zeros((0, 3)), np.zeros((0, 3), np.int64), np.zeros((0, 3)))
    return Mesh(np.concatenate(vertices), np.concatenate(faces), np.concatenate(normals))


# --- Files ---------------------------------------------------------------------------

def write_ply(path, mesh):
    fields = "xyz" if mesh.normals is None else ("x", "y", "z", "nx", "ny", "nz")
    data = mesh.vertices if mesh.normals is None else np.hstack([mesh.vertices, mesh.normals])
    faces = np.zeros(len(mesh.faces), dtype=[("n", "u1"), ("v", "<u4", 3)])
    faces["n"], faces["v"] = 3, mesh.faces
    header = ["ply", "format binary_little_endian 1.0", f"element vertex {len(data)}",
              *(f"property float {name}" for name in fields),
              f"element face {len(faces)}", "property list uchar uint vertex_indices", "end_header"]
    Path(path).write_bytes(("\n".join(header) + "\n").encode() + data.astype("<f4").tobytes()
                           + faces.tobytes())


def parse_ply(data):
    """Read the one PLY layout of the contract. Anything else is refused."""
    end = data.find(b"end_header\n")
    need(data.startswith(b"ply\n") and 0 < end < 4096, "expected a PLY header")
    lines = [line for line in data[4:end].decode("ascii", "replace").splitlines()
             if not line.startswith("comment")]
    match = re.fullmatch(
        r"format binary_little_endian 1\.0\nelement vertex (\d+)\n"
        r"property float x\nproperty float y\nproperty float z\n"
        r"(property float nx\nproperty float ny\nproperty float nz\n)?"
        r"element face (\d+)\nproperty list uchar u?int vertex_indices", "\n".join(lines))
    need(match, "unsupported PLY layout")
    count, width, triangles = int(match[1]), 6 if match[2] else 3, int(match[3])
    need(0 < triangles <= MAX_TRIANGLES and 0 < count <= 3 * MAX_TRIANGLES, "invalid PLY counts")
    start = end + len(b"end_header\n")
    layout = np.dtype([("n", "u1"), ("v", "<u4", 3)])
    split = start + count * width * 4
    need(len(data) == split + triangles * layout.itemsize, "PLY length differs from its header")
    points = np.frombuffer(data, "<f4", count * width, start).reshape(count, width).astype(float)
    faces = np.frombuffer(data, layout, triangles, split)
    need((faces["n"] == 3).all(), "expected triangles")
    need(np.isfinite(points).all(), "non-finite vertex")
    index = faces["v"].astype(np.int64)
    need(index.max() < count, "face names a missing vertex")
    return Mesh(points[:, :3], index, points[:, 3:] if width == 6 else None)


def parse_png(data):
    """Pixels as RGB8. Alpha and metadata are dropped."""
    data = np.frombuffer(data, np.uint8)
    need(data[:8].tobytes() == b"\x89PNG\r\n\x1a\n", "expected a PNG")
    size = [int.from_bytes(data[i:i + 4].tobytes(), "big") for i in (16, 20)]
    need(all(0 < side <= MAX_IMAGE_SIDE for side in size), "invalid PNG size")
    image = cv2.imdecode(data, cv2.IMREAD_COLOR)
    need(image is not None, "unreadable PNG")
    return image[:, :, ::-1].copy()


def png_bytes(image):
    """Encode pixels alone, so no name, time or program of the source remains."""
    ok, data = cv2.imencode(".png", np.ascontiguousarray(image[:, :, ::-1]))
    need(ok, "cannot encode PNG")
    return data.tobytes()


def unique_object(pairs):
    result = dict(pairs)
    need(len(result) == len(pairs), "duplicate JSON key")
    return result


def parse_json(data):
    def constant(value):
        raise EvidenceError(f"non-finite number {value}")
    try:
        return json.loads(data.decode("utf-8"), object_pairs_hook=unique_object, parse_constant=constant)
    except (json.JSONDecodeError, UnicodeDecodeError) as error:
        raise EvidenceError(f"invalid JSON: {error}") from error


def load_json(path):
    return parse_json(Path(path).read_bytes())


def read_inside(root, name, last=None):
    """Bytes of a regular file below root, or only the `last` ones.

    An engine runs the script of an agent, which can put a link, a pipe or a changed folder
    anywhere at or below root, also while this reads. So every step from root on opens one name
    relative to the folder that is open already, and no step follows a link.
    """
    need(isinstance(name, str) and name and "\\" not in name and "\0" not in name, "invalid evidence path")
    parts = name.split("/")
    need(all(part not in ("", ".", "..") for part in parts), f"invalid evidence path {name!r}")
    root = Path(root)
    folder = os.open(root.parent, os.O_RDONLY | os.O_DIRECTORY)
    try:
        for part in (root.name, *parts[:-1]):
            inner = os.open(part, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=folder)
            os.close(folder)
            folder = inner
        # Without O_NONBLOCK a pipe would wait for a writer.
        file = os.open(parts[-1], os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=folder)
    except OSError as error:
        raise EvidenceError(f"evidence file {name!r} is missing or behind a link ({error.strerror})") from None
    finally:
        os.close(folder)
    with open(file, "rb") as stream:
        state = os.fstat(file)
        # A second name of a file can be one of a file elsewhere.
        need(stat.S_ISREG(state.st_mode) and state.st_nlink == 1, f"evidence file {name!r} is no plain file")
        if last is not None:
            stream.seek(max(0, state.st_size - last))
            return stream.read(last)
        need(state.st_size <= MAX_FILE_BYTES, f"evidence file {name!r} is too large")
        return stream.read(MAX_FILE_BYTES)


@dataclass
class Evidence:
    objects: dict  # name to Mesh, without the ground
    images: dict   # (view, stage) to RGB8 pixels
    engine: dict


def load_evidence(root, read=read_inside):
    """Read and validate manifest.json and every mesh and picture that it names. Each file is
    read once, with `read`."""
    data = parse_json(read(root, "manifest.json"))
    need(isinstance(data, dict) and data.get("schema_version") == EVIDENCE_VERSION,
         f"expected manifest schema_version {EVIDENCE_VERSION}")
    need(data.get("units") == "m" and data.get("up") == "z", "expected metres with Z up")
    engine = data.get("engine")
    need(isinstance(engine, dict) and all(isinstance(engine.get(k), str) for k in ("name", "version")),
         "manifest lacks the engine name and version")
    objects, images = {}, {}
    need(all(isinstance(data.get(k), list) and all(isinstance(item, dict) for item in data[k])
             for k in ("objects", "images")), "manifest lacks objects or images")
    for item in data["objects"]:
        name = item.get("name")
        need(isinstance(name, str) and NAME.fullmatch(name),
             f"object name {name!r} must match {NAME.pattern}")
        need(name not in objects, f"duplicate object {name!r}")
        try:
            mesh = parse_ply(read(root, item.get("mesh")))
            if part_of(name, (GROUND,)):
                need(mesh.bounds()[1][2] <= GROUND_TOP,
                     f"the ground must stay below z = {GROUND_TOP}. Use detail_ for anything on it")
                continue
            objects[name] = mesh
        except EvidenceError as error:
            raise EvidenceError(f"object {name!r}: {error}") from error
    for item in data["images"]:
        key = (item.get("view"), item.get("stage"))
        need(isinstance(key[0], str) and key[1] in STAGES and key not in images, f"invalid or repeated image {key}")
        images[key] = parse_png(read(root, item.get("path")))
    return Evidence(objects, images, {k: engine[k] for k in ("name", "version")})


def copy_evidence(source, folder):
    """Copy what the manifest names, and nothing else, to a new folder that no engine can write.
    Pictures are encoded again, without what an engine writes beside them, such as the date."""
    data = read_inside(source, "manifest.json")
    manifest, folder = parse_json(data), Path(folder)
    folder.mkdir(parents=True)
    (folder / "manifest.json").write_bytes(data)
    try:
        names = {item["mesh"]: bytes for item in manifest["objects"]}
        names.update((item["path"], lambda data: png_bytes(parse_png(data))) for item in manifest["images"])
    except (KeyError, TypeError) as error:
        raise EvidenceError("manifest lacks objects or images") from error
    for name, made in names.items():
        data = made(read_inside(source, name))
        need(name != "manifest.json", "the manifest names itself")
        try:
            (folder / name).parent.mkdir(parents=True, exist_ok=True)
            (folder / name).write_bytes(data)
        except (FileExistsError, IsADirectoryError, NotADirectoryError):
            raise EvidenceError(f"evidence file {name!r} has the name of a folder") from None


def spread(image):
    """How much a picture varies from place to place. One flat colour has 0, whatever colour it is."""
    return float(image.reshape(-1, image.shape[-1]).std(axis=0).max())


def check_rendered(evidence, request):
    """The engine rendered every requested image in its size, and none of them is empty."""
    for item in request["images"]:
        image = evidence.images.get((item["view"], item["stage"]))
        name = f"image {item['view']} {item['stage']}"
        need(image is not None, f"{name} is missing")
        need([image.shape[1], image.shape[0]] == list(request["size"]), f"{name} has another size")
        need(spread(image) > MIN_SPREAD, f"{name} is one flat colour")


# --- Cameras and scan conversion -----------------------------------------------------

class Camera:
    """Right-handed world with Z up. Pixel centres lie at i + 0.5, rows count downwards."""

    def __init__(self, view, size):
        self.w, self.h = size
        self.eye = np.array(view["position"], float)
        forward = np.array(view["target"], float) - self.eye
        self.forward = forward / np.linalg.norm(forward)
        right = np.cross(self.forward, np.array(view["up"], float))
        self.right = right / np.linalg.norm(right)
        self.up = np.cross(self.right, self.forward)
        self.ortho = view["projection"] == "orthographic"
        self.scale = (self.h / view["height_m"] if self.ortho
                      else self.h / 2 / math.tan(math.radians(view["fov_y_deg"]) / 2))

    def project(self, points):
        """Pixel positions and a depth key that is linear on screen and larger when nearer."""
        q = points - self.eye
        x, y, z = q @ self.right, q @ self.up, q @ self.forward
        if self.ortho:
            key, factor = -z, self.scale
        else:
            need(len(z) == 0 or z.min() > 1e-6, "an object reaches behind a fixed camera")
            key, factor = 1 / z, self.scale / z
        return np.stack([self.w / 2 + x * factor, self.h / 2 - y * factor], axis=1), key

    def rays(self):
        x = (np.arange(self.w) + 0.5 - self.w / 2) / self.scale
        y = (self.h / 2 - np.arange(self.h) - 0.5) / self.scale
        x, y = np.meshgrid(x, y)
        offset = x[..., None] * self.right + y[..., None] * self.up
        if self.ortho:
            return self.eye + offset, np.broadcast_to(self.forward, offset.shape)
        return np.broadcast_to(self.eye, offset.shape), offset + self.forward

    def depth(self, key):
        """Distance along the unnormalized ray of rays()."""
        return -key if self.ortho else 1 / key


def fragments(points, faces, w, h):
    """Yield pixel, face, weights and orientation of every triangle that covers a pixel centre.

    Triangles that share an edge never both take, or both miss, a point on it. Counting
    crossings along a ray depends on that.
    """
    tri = points[faces]
    low = np.maximum(np.ceil(tri.min(axis=1) - 0.5), 0).astype(np.int64)
    high = np.minimum(np.floor(tri.max(axis=1) - 0.5), [w - 1, h - 1]).astype(np.int64)
    span = np.maximum(high - low + 1, 0)
    counts = span[:, 0] * span[:, 1]
    live = np.flatnonzero(counts)
    total = np.cumsum(counts[live])
    start = 0
    while start < len(live):
        base = total[start - 1] if start else 0
        stop = max(start + 1, int(np.searchsorted(total, base + FRAGMENTS, "right")))
        ids = live[start:stop]
        start = stop
        face = np.repeat(ids, counts[ids])
        first = np.repeat(np.cumsum(counts[ids]) - counts[ids], counts[ids])
        local = np.arange(len(face)) - first
        px = low[face, 0] + local % span[face, 0]
        py = low[face, 1] + local // span[face, 0]
        center = np.stack([px + 0.5, py + 0.5], axis=1)
        t = tri[face]
        area = cross2(t[:, 1] - t[:, 0], t[:, 2] - t[:, 0])
        sign = np.sign(area)
        keep = sign != 0
        weights = []
        for i, j in ((1, 2), (2, 0), (0, 1)):
            p, q = t[:, i], t[:, j]
            # Evaluate each edge in one direction, so neighbours get exactly opposite values.
            swap = (p[:, 0] > q[:, 0]) | ((p[:, 0] == q[:, 0]) & (p[:, 1] > q[:, 1]))
            a, b = np.where(swap[:, None], q, p), np.where(swap[:, None], p, q)
            value = cross2(b - a, center - a) * np.where(swap, -1.0, 1.0)
            keep &= (value * sign > 0) | ((value == 0) & (swap == (sign > 0)))
            weights.append(value)
        weights = np.stack(weights, axis=1)[keep]
        total_weight = weights.sum(axis=1, keepdims=True)
        yield (py[keep] * w + px[keep], face[keep], weights / total_weight, sign[keep])


def cross2(a, b):
    return a[:, 0] * b[:, 1] - a[:, 1] * b[:, 0]


def nearest(points, key, faces, w, h):
    """Nearest surface per pixel: depth key, face (-1 for none) and weights."""
    best = np.full(w * h, -np.inf)
    hit = np.full(w * h, -1, np.int64)
    bary = np.zeros((w * h, 3))
    for pixel, face, weight, _ in fragments(points, faces, w, h):
        value = (key[faces[face]] * weight).sum(axis=1)
        front = np.flatnonzero(value > best[pixel])
        front = front[np.argsort(value[front], kind="stable")]  # The last write to a pixel stays.
        at = pixel[front]
        best[at], hit[at], bary[at] = value[front], face[front], weight[front]
    return best, hit, bary


def silhouette(mesh, view, size):
    camera = Camera(view, size)
    points, key = camera.project(mesh.vertices)
    return (nearest(points, key, mesh.faces, *size)[1] >= 0).reshape(size[1], size[0])


def iou(a, b):
    union = np.count_nonzero(a | b)
    return np.count_nonzero(a & b) / union if union else 0.0


def to_image(doubled):
    h, w = doubled.shape
    small = doubled.reshape(h // 2, 2, w // 2, 2).mean(axis=(1, 3))
    return np.repeat(np.clip(np.rint(small), 0, 255).astype(np.uint8)[..., None], 3, axis=2)


LIGHT = np.array([-0.45, -0.65, 0.95]) / np.linalg.norm([-0.45, -0.65, 0.95])


def pictures(mesh, views, size):
    """Silhouette and Clay of every view: neutral grey, one sun and a soft sky, for both arms."""
    shadow = ShadowMap(mesh)
    return {view["name"]: picture(mesh, view, size, shadow) for view in views}


def picture(mesh, view, size, shadow):
    size2 = (size[0] * 2, size[1] * 2)
    camera = Camera(view, size2)
    points, key = camera.project(mesh.vertices)
    best, hit, bary = nearest(points, key, mesh.faces, *size2)
    origin, direction = (a.reshape(-1, 3) for a in camera.rays())
    on = np.flatnonzero(hit >= 0)
    faces = mesh.faces[hit[on]]
    a, b, c = (mesh.vertices[faces[:, i]] for i in range(3))
    n = np.cross(b - a, c - a)
    n /= np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-30)
    if mesh.normals is not None:
        smooth = (mesh.normals[faces] * bary[on][:, :, None]).sum(axis=1)
        length = np.linalg.norm(smooth, axis=1, keepdims=True)
        n = np.where(length > 1e-6, smooth / np.maximum(length, 1e-6), n)
    away = (n * direction[on]).sum(axis=1) > 0
    depth = np.full(len(hit), np.inf)
    depth[on] = camera.depth(best[on])
    with np.errstate(divide="ignore", invalid="ignore"):
        t = -origin[:, 2] / direction[:, 2]
    floor = np.flatnonzero((np.abs(direction[:, 2]) > 1e-9) & (t > 0) & (t < depth))
    depth[floor] = t[floor]
    normal = np.zeros((len(hit), 3))
    normal[on] = np.where(away[:, None], -n, n)
    normal[floor] = [0, 0, 1]
    shade = np.full(len(hit), 0.85)
    seen = np.union1d(on, floor)
    world = origin[seen] + direction[seen] * depth[seen][:, None]
    light = np.maximum(normal[seen] @ LIGHT, 0) * shadow.lit(world, normal[seen])
    shade[seen] = 0.62 * (0.25 + 0.35 * (0.5 + 0.5 * normal[seen][:, 2]) + 0.75 * light)
    clay = 255 * np.clip(shade, 0, 1) ** (1 / 2.2)
    shape = (size2[1], size2[0])
    return {"silhouette": to_image(np.where(hit >= 0, 0.0, 255.0).reshape(shape)),
            "clay": to_image(clay.reshape(shape))}


class ShadowMap:
    """Depth of a mesh seen along LIGHT."""

    def __init__(self, mesh, side=1024):
        low, high = mesh.bounds()
        center, radius = (low + high) / 2, np.linalg.norm(high - low) / 2
        self.camera = Camera({"position": center + LIGHT * radius * 2, "target": center,
                              "up": [0, 0, 1], "projection": "orthographic",
                              "height_m": radius * 2.02}, (side, side))
        points, key = self.camera.project(mesh.vertices)
        self.best = nearest(points, key, mesh.faces, side, side)[0].reshape(side, side)
        self.texel, self.side = radius * 2.02 / side, side

    def lit(self, world, normal):
        at, own = self.camera.project(world + normal * 2 * self.texel)
        x, y = np.floor(at).astype(np.int64).T
        covered = (x >= 0) & (x < self.side) & (y >= 0) & (y < self.side)
        result = np.ones(len(world))
        result[covered] = own[covered] >= self.best[y[covered], x[covered]] - 2 * self.texel
        return result


# --- Solids along rays ---------------------------------------------------------------

def crossings(mesh, axis, low, high, steps):
    """Cast a grid of rays along an axis through a rectangle of the two other axes.

    Returns ray, position and winding step of every crossing, and the share of open rays.
    Open rays are left out.
    """
    others = [i for i in range(3) if i != axis]
    low, high = np.asarray(low, float), np.asarray(high, float)
    points = (mesh.vertices[:, others] - low) / (high - low) * steps
    ray, at, step = [], [], []
    for pixel, face, weight, sign in fragments(points, mesh.faces, *steps):
        ray.append(pixel)
        at.append((mesh.vertices[mesh.faces[face], axis] * weight).sum(axis=1))
        step.append(sign)
    if not ray:
        return np.zeros(0, np.int64), np.zeros(0), np.zeros(0), 0.0
    ray, at, step = np.concatenate(ray), np.concatenate(at), np.concatenate(step)
    balance = np.bincount(ray, weights=step, minlength=steps[0] * steps[1])
    touched = np.bincount(ray, minlength=steps[0] * steps[1]) > 0
    opened = balance != 0
    keep = ~opened[ray]
    share = np.count_nonzero(opened) / max(1, np.count_nonzero(touched))
    return ray[keep], at[keep], step[keep], share


def common_length(a, b):
    """Length inside both solids per ray, from two results of crossings()."""
    ray = np.concatenate([a[0], b[0]])
    at = np.concatenate([a[1], b[1]])
    steps = np.stack([np.concatenate([a[2], np.zeros(len(b[0]))]),
                      np.concatenate([np.zeros(len(a[0])), b[2]])], axis=1)
    order = np.lexsort((at, ray))
    ray, at = ray[order], at[order]
    winding = np.rint(np.cumsum(steps[order], axis=0))
    both = (winding[:-1] != 0).all(axis=1) & (ray[1:] == ray[:-1])
    return np.bincount(ray[:-1][both], weights=(at[1:] - at[:-1])[both], minlength=1)


def penetration(a, b, steps=96):
    """Depth by which two solids overlap: the smallest, over x, y and z, of the longest overlap.

    Returns None if either object is too open to have an inside.
    """
    low_a, high_a = a.bounds()
    low_b, high_b = b.bounds()
    low, high = np.maximum(low_a, low_b), np.minimum(high_a, high_b)
    if (high - low <= 1e-9).any():
        return 0.0
    depth = math.inf
    for axis in range(3):
        others = [i for i in range(3) if i != axis]
        rays = [crossings(m, axis, low[others], high[others], (steps, steps)) for m in (a, b)]
        if max(r[3] for r in rays) > OPEN_SHARE:
            return None
        depth = min(depth, float(common_length(*rays).max()))
    return depth


def fill(meshes, low, high, steps=48):
    """Share of a box that lies inside any of the solids, or None if one of them is open."""
    low, high = np.asarray(low, float), np.asarray(high, float)
    mesh = merge(meshes)
    ray, at, step, share = crossings(mesh, 2, low[:2], high[:2], (steps, steps))
    if share > OPEN_SHARE:
        return None
    order = np.lexsort((at, ray))
    ray, at = ray[order], np.clip(at[order], low[2], high[2])
    winding = np.rint(np.cumsum(step[order]))
    solid = (winding[:-1] != 0) & (ray[1:] == ray[:-1])
    return float((at[1:] - at[:-1])[solid].sum() / (steps * steps * (high[2] - low[2])))


def heights(mesh, side, low, high, step):
    """Nearest surface seen from one side over a window, and where there is any."""
    axis, sign = AXES[side[1]], 1 if side[0] == "+" else -1
    others = [i for i in range(3) if i != axis]
    low, high = np.asarray(low, float), np.asarray(high, float)
    w, h = np.maximum(np.rint((high - low) / step), 1).astype(int)
    points = (mesh.vertices[:, others] - low) / (high - low) * [w, h]
    height, hit, _ = nearest(points, sign * mesh.vertices[:, axis], mesh.faces, w, h)
    return sign * height.reshape(h, w), (hit >= 0).reshape(h, w)


def recess(mesh, side, low, high, step, square):
    """Depth of the surface below its own mean in a square around each point of a window.

    Returns the depth, and where the whole square lies on the surface and in the window.
    """
    height, hit = heights(mesh, side, low, high, step)
    size = max(3, int(round(square / step)) | 1)
    full = cv2.erode(hit.astype(np.uint8), np.ones((size, size), np.uint8),
                     borderType=cv2.BORDER_CONSTANT, borderValue=0) > 0
    mean = cv2.blur(np.where(hit, height, 0), (size, size))
    return np.where(full, (mean - height) * (1 if side[0] == "+" else -1), 0), full


def spots(mask, pixels):
    """Number of separate areas with at least that many pixels."""
    _, _, stats, _ = cv2.connectedComponentsWithStats(mask.astype(np.uint8), connectivity=8)
    return int(np.count_nonzero(stats[1:, cv2.CC_STAT_AREA] >= pixels))


# --- Reference shapes ----------------------------------------------------------------
# References come from the numbers of a task alone. A field is negative inside.

def shape_field(shape, p):
    kind = shape["shape"]
    if kind == "box":
        low, high = np.array(shape["min"], float), np.array(shape["max"], float)
        q = np.abs(p - (low + high) / 2) - (high - low) / 2
        r, c = shape.get("round", 0), shape.get("chamfer", 0)
        if r:
            q = q + r
            return np.sqrt((np.maximum(q, 0) ** 2).sum(axis=-1)) + np.minimum(q.max(axis=-1), 0) - r
        d = q.max(axis=-1)
        if c:
            for i, j in ((0, 1), (1, 2), (0, 2)):
                d = np.maximum(d, (q[..., i] + q[..., j] + c) / math.sqrt(2))
        return d
    if kind == "cylinder":
        axis = AXES[shape["axis"]]
        q = p - np.array(shape["center"], float)
        others = [i for i in range(3) if i != axis]
        radial = np.sqrt((q[..., others] ** 2).sum(axis=-1)) - shape["radius"]
        return np.maximum(radial, np.abs(q[..., axis]) - shape["length"] / 2)
    if kind == "ellipsoid":
        q = (p - np.array(shape["center"], float)) / np.array(shape["radii"], float)
        return (np.sqrt((q ** 2).sum(axis=-1)) - 1) * min(shape["radii"])
    if kind == "arc":  # A block between two radii and two angles of a circle in XZ.
        cx, cz = shape["center_xz"]
        x, z = p[..., 0] - cx, p[..., 2] - cz
        r = np.sqrt(x * x + z * z)
        d = np.maximum(shape["inner"] - r, r - shape["outer"])
        for angle, sign in ((shape["from_deg"], 1), (shape["to_deg"], -1)):
            a = math.radians(angle)
            d = np.maximum(d, sign * (x * math.sin(a) - z * math.cos(a)) + shape.get("gap", 0) / 2)
        low, high = shape["y"]
        return np.maximum(d, np.maximum(low - p[..., 1], p[..., 1] - high))
    if kind == "half_space":
        n = np.array(shape["normal"], float)
        return p @ (n / np.linalg.norm(n)) - shape["offset"]
    raise EvidenceError(f"unknown reference shape {kind!r}")


def value_noise(p, seed):
    """Lattice noise in -1..1 from integer hashes, without library functions."""
    cell = np.floor(p).astype(np.int64)
    f = p - cell
    f = f * f * (3 - 2 * f)
    total = np.zeros(p.shape[:-1])
    for corner in range(8):
        bit = np.array([corner & 1, corner >> 1 & 1, corner >> 2 & 1])
        q = (cell + bit).astype(np.uint32)
        k = (q[..., 0] * np.uint32(73856093) ^ q[..., 1] * np.uint32(19349663)
             ^ q[..., 2] * np.uint32(83492791) ^ np.uint32(seed * 2654435761 & 0xffffffff))
        k = (k ^ k >> np.uint32(13)) * np.uint32(1274126177)
        k = (k ^ k >> np.uint32(16)) & np.uint32(0xffffff)
        weight = np.where(bit, f, 1 - f).prod(axis=-1)
        total += weight * (k / 0x7fffff - 1)
    return total


def part_field(ops, p):
    d = None
    for op in ops:
        kind = op["op"]
        if kind == "noise":
            d = d + op["amplitude"] * value_noise(p / op["scale"], op["seed"])
        elif kind == "dent":  # Pushes the shapes that follow towards +y. Thickness is kept.
            q = (p[..., [0, 2]] - op["center_xz"]) / op["radius"]
            push = op["depth"] * np.maximum(1 - (q ** 2).sum(axis=-1), 0) ** 2
            p = p - push[..., None] * np.array([0.0, 1.0, 0.0])
        elif kind == "crack":  # A slit that follows a plane to a depth below the surface.
            n = np.array(op["normal"], float)
            bend = op["bend"] * value_noise(p / op["bend_scale"], op["seed"])
            slab = np.abs(p @ (n / np.linalg.norm(n)) - op["offset"] + bend) - op["width"] / 2
            d = np.maximum(d, -np.maximum(slab, -d - op["depth"]))
        else:
            other = shape_field(op, p)
            if d is None:
                need(kind == "add", "a reference part starts with add")
                d = other
            elif kind == "add":
                d = np.minimum(d, other)
            elif kind == "cut":
                d = np.maximum(d, -other)
            elif kind == "keep":
                d = np.maximum(d, other)
            else:
                raise EvidenceError(f"unknown reference operation {kind!r}")
    return d


TETRAHEDRA = np.array([[0, 1, 3, 7], [0, 3, 2, 7], [0, 2, 6, 7],
                       [0, 6, 4, 7], [0, 4, 5, 7], [0, 5, 1, 7]])


def extract(field, low, high, cell):
    """Closed mesh of the zero level of a field by marching tetrahedra."""
    # The odd offset keeps flat faces of a task off the lattice planes.
    low = np.asarray(low, float) - cell * 1.37
    n = np.ceil((np.asarray(high, float) - low) / cell + 1.5).astype(int) + 1
    axes = [low[i] + cell * np.arange(n[i]) for i in range(3)]
    grid = np.stack(np.meshgrid(*axes, indexing="ij"), axis=-1)
    values = field(grid).reshape(-1)
    values = np.where(values == 0, 1e-12, values)
    points = grid.reshape(-1, 3)
    index = np.arange(len(points)).reshape(n)
    corners = np.stack([index[(k & 1):n[0] - 1 + (k & 1), (k >> 1 & 1):n[1] - 1 + (k >> 1 & 1),
                              (k >> 2 & 1):n[2] - 1 + (k >> 2 & 1)].reshape(-1)
                        for k in range(8)], axis=1)
    negative = values[corners] < 0
    corners = corners[negative.any(axis=1) & ~negative.all(axis=1)]
    tets = corners[:, TETRAHEDRA].reshape(-1, 4)
    order = np.argsort(values[tets] >= 0, axis=1, kind="stable")  # Inside corners first.
    tets = np.take_along_axis(tets, order, axis=1)
    inner = (values[tets] < 0).sum(axis=1)
    corner = points[tets]
    mirrored = np.linalg.det(corner[:, 1:] - corner[:, :1]) < 0
    pairs, flip = [], []
    for count, pattern in ((1, [[(0, 1), (0, 2), (0, 3)]]), (3, [[(0, 3), (1, 3), (2, 3)]]),
                           (2, [[(0, 2), (0, 3), (1, 3)], [(0, 2), (1, 3), (1, 2)]])):
        t = tets[inner == count]
        for triangle in pattern:
            pairs.append(np.stack([t[:, list(edge)] for edge in triangle], axis=1))
            flip.append(mirrored[inner == count])
    pairs, flip = np.concatenate(pairs), np.concatenate(flip)
    need(len(pairs), "empty reference shape")
    flat = np.sort(pairs.reshape(-1, 2), axis=1)
    keys, inverse = np.unique(flat[:, 0] * len(points) + flat[:, 1], return_inverse=True)
    a, b = keys // len(points), keys % len(points)
    t = (values[a] / (values[a] - values[b]))[:, None]
    vertices = points[a] + (points[b] - points[a]) * t
    faces = inverse.reshape(-1, 3)
    faces[flip] = faces[flip][:, ::-1]
    return Mesh(vertices, faces)


def moved(op, offset):
    op = dict(op)
    for key in ("min", "max", "center"):
        if key in op:
            op[key] = [a + b for a, b in zip(op[key], offset)]
    if op.get("shape") == "half_space":
        n = np.array(op["normal"], float)
        op["offset"] += float(n @ offset / np.linalg.norm(n))
    return op


def reference_objects(part):
    """Bounds and operations of every object of a part."""
    if "each" in part:
        return [(item["bounds"], item["ops"]) for item in part["each"]]
    if "arc_steps" in part:
        return [(part["bounds"], [dict(op, from_deg=a, to_deg=b) for op in part["ops"]])
                for a, b in part["arc_steps"]]
    return [([[a + b for a, b in zip(corner, place)] for corner in part["bounds"]],
             [moved(op, place) for op in part["ops"]]) for place in part.get("at", [[0, 0, 0]])]


def reference(task):
    """Named reference meshes, built from the numbers of the task."""
    result = {}
    for part in task["reference"]["parts"]:
        objects = reference_objects(part)
        for number, ((low, high), ops) in enumerate(objects, 1):
            mesh = extract(lambda p, ops=ops: part_field(ops, p), low, high, part["cell_m"])
            # Evidence files hold 32-bit numbers, so references do too.
            mesh.vertices = mesh.vertices.astype(np.float32).astype(float)
            result[part["part"] + (f"_{number}" if len(objects) > 1 else "")] = mesh
    return result


# --- Checks --------------------------------------------------------------------------

def part_of(name, parts):
    """The longest part that equals the name or is followed by an underscore in it."""
    matches = [p for p in parts if name == p or name.startswith(p + "_")]
    return max(matches, key=len) if matches else None


def grouped(objects, task):
    parts = [*(part["part"] for part in task["parts"]), DETAIL]
    groups = {part: {} for part in parts}
    stray = []
    for name, mesh in objects.items():
        part = part_of(name, parts)
        if part is None:
            stray.append(name)
        else:
            groups[part][name] = mesh
    return groups, stray


def extent(mesh, axis, measure):
    low, high = (v[AXES[axis]] for v in mesh.bounds())
    return {"min": low, "max": high, "size": high - low, "center": (low + high) / 2}[measure]


def within(values, expected, tolerance):
    return bool(len(values)) and all(abs(v - expected) <= tolerance for v in values)


def natural(name):
    return [int(s) if s.isdigit() else s for s in re.split(r"(\d+)", name)]


class Checker:
    def __init__(self, task, objects, targets):
        self.task, self.objects, self.targets = task, objects, targets
        self.groups, self.stray = grouped(objects, task)
        self.whole = merge(objects.values())
        self.results = []

    def add(self, name, ok, measured, expected):
        def plain(value):
            if isinstance(value, (list, tuple)):
                return [plain(v) for v in value]
            return round(float(value), 5) if isinstance(value, (float, np.floating)) else value
        self.results.append({"check": name, "status": "pass" if ok else "fail",
                             "measured": plain(measured), "expected": plain(expected)})

    def pick(self, parts):
        return [mesh for part in parts for mesh in self.groups[part].values()]

    def run(self):
        counts_ok = True
        for part in self.task["parts"]:
            low, high = part["count"]
            count = len(self.groups[part["part"]])
            counts_ok &= low <= count <= high
            self.add(f"count {part['part']}", low <= count <= high, count, [low, high])
        self.add("known names", not self.stray, sorted(self.stray)[:8], [])
        opened = [f"{name}: {flaw}" for name, mesh in sorted(self.objects.items()) if (flaw := mesh.flaw())]
        self.add("closed objects", not opened, opened[:8], [])
        for spec in self.task["checks"]:
            parts = spec.get("parts", [spec["part"]] if "part" in spec else [])
            if any(not self.groups[part] for part in parts) or not self.objects:
                self.add(spec["id"], False, "missing part", "present")
                continue
            getattr(self, "check_" + spec["type"])(spec)
        return self.results

    def check_extent(self, spec):
        meshes = self.pick([spec["part"]])
        if not spec.get("each"):
            meshes = [merge(meshes)]
        base = 0
        if "relative_to" in spec:
            other = spec["relative_to"]
            if not self.groups[other["part"]]:
                return self.add(spec["id"], False, "missing part", "present")
            base = extent(merge(self.pick([other["part"]])), spec["axis"], other["measure"])
        values = [extent(m, spec["axis"], spec["measure"]) - base for m in meshes]
        worst = max(values, key=lambda v: abs(v - spec["value"]))
        self.add(spec["id"], within(values, spec["value"], spec["tol"]), worst,
                 [spec["value"] - spec["tol"], spec["value"] + spec["tol"]])

    def check_gap(self, spec):
        axis = AXES[spec["axis"]]
        boxes = sorted((m.bounds() for m in self.pick([spec["part"]])), key=lambda b: b[0][axis])
        gaps = [b[0][axis] - a[1][axis] for a, b in zip(boxes, boxes[1:])]
        self.add(spec["id"], within(gaps, spec["value"], spec["tol"]), gaps,
                 [spec["value"] - spec["tol"], spec["value"] + spec["tol"]])

    def check_positions(self, spec):
        """Each target has its own object whose surface centre is near."""
        centers = [m.centroid() for m in self.pick([spec["part"]])]
        axes = [AXES[a] for a in spec["axes"]]
        worst = 0.0
        for target in spec["at"]:
            if not centers:
                worst = math.inf
                break
            distance = [float(np.linalg.norm(c[axes] - target)) for c in centers]
            best = int(np.argmin(distance))
            worst = max(worst, distance[best])
            centers.pop(best)
        self.add(spec["id"], worst <= spec["tol"], worst if worst < math.inf else "too few objects",
                 [0, spec["tol"]])

    def check_arc(self, spec):
        """Surface centres lie on a circle in XZ at an even angular step."""
        centers = np.array([m.centroid() for m in self.pick([spec["part"]])])
        d = centers[:, [0, 2]] - spec["center_xz"]
        radius = np.hypot(d[:, 0], d[:, 1])
        angles = np.sort(np.degrees(np.arctan2(d[:, 1], d[:, 0])))
        ok = (within(radius, spec["radius"], spec["tol"])
              and within(np.diff(angles), spec["step_deg"], spec["step_tol_deg"]))
        self.add(spec["id"], ok, [radius.min(), radius.max(), *(np.diff(angles)[[0, -1]]
                                                                if len(angles) > 1 else [])],
                 [spec["radius"] - spec["tol"], spec["radius"] + spec["tol"], spec["step_deg"]])

    def check_no_intersection(self, spec):
        allowed = [set(pair) for pair in spec.get("allow", [])]
        items = [(part, name, mesh) for part, group in self.groups.items() if part != DETAIL
                 for name, mesh in group.items()]
        worst, where, opened = 0.0, None, None
        for i, (part_a, name_a, a) in enumerate(items):
            for part_b, name_b, b in items[i + 1:]:
                if {part_a, part_b} in allowed:
                    continue
                depth = penetration(a, b)
                if depth is None:
                    opened = f"{name_a} or {name_b} is not a solid"
                elif depth > worst:
                    worst, where = depth, f"{name_a} and {name_b}"
        self.add(spec["id"], opened is None and worst <= spec["tol"],
                 opened or (f"{worst:.5f} ({where})" if where else 0.0), [0, spec["tol"]])

    def check_solid(self, spec):
        share = fill(self.pick(spec["parts"]), spec["min"], spec["max"])
        low, high = spec["fill"]
        self.add(spec["id"], share is not None and low <= share <= high,
                 "not a solid" if share is None else share, spec["fill"])

    def check_level(self, spec):
        """The surface seen from one side lies at a coordinate over most of a window.

        With `at`, the window is repeated around each of these points, and the worst counts.
        """
        mesh, shares = merge(self.pick(spec["parts"])), []
        for place in spec.get("at", [[0, 0]]):
            height, hit = heights(mesh, spec["side"], *(np.add(c, place) for c in spec["window"]),
                                  spec["step_m"])
            near = hit & (np.abs(np.where(hit, height, 0) - spec["value"]) <= spec["tol"])
            shares.append(float(near.mean()))
        share = min(shares)
        self.add(spec["id"], share >= spec["min_share"], share, [spec["min_share"], 1])

    def check_relief(self, spec):
        """Cracks or dents: points deeper than their surroundings cover a share of a window.

        With `spots`, they also form at least that many separate areas of `spot_m` squared.
        """
        depth, full = recess(merge(self.pick(spec["parts"])), spec["side"], *spec["window"],
                      spec["step_m"], spec["square_m"])
        deep = full & (depth >= spec["depth_m"])
        share = np.count_nonzero(deep) / max(1, np.count_nonzero(full))
        low, high = spec["share"]
        self.add(spec["id"], low <= share <= high, share, spec["share"])
        if "spots" in spec:
            count = spots(deep, (spec["spot_m"] / spec["step_m"]) ** 2)
            self.add(f"{spec['id']}, separate", count >= spec["spots"], count, [spec["spots"], "more"])

    def check_silhouette(self, spec):
        view = next(v for v in self.task["views"] if v["name"] == spec["view"])
        target = self.targets[spec["view"]]
        value = iou(silhouette(self.whole, view, target.shape[::-1]), target)
        self.add(spec["id"], value >= spec["min_iou"], value, [spec["min_iou"], 1])


def silhouettes(task, objects):
    """Masks of the views that a task compares, at preview size."""
    whole = merge(objects.values())
    used = {spec["view"] for spec in task["checks"] if spec["type"] == "silhouette"}
    return {view["name"]: silhouette(whole, view, task["size"]["preview"])
            for view in task["views"] if view["name"] in used}


def check_geometry(task, objects, targets):
    """Every scripted condition of a task, as a list of results."""
    need(objects, "the scene has no object")
    return Checker(task, objects, targets).run()


def wanted_images(task):
    """Images that an engine renders of a submission: every mask, and the looks of some views."""
    return [(view["name"], stage) for view in task["views"]
            for stage in ("mask", "lighting", "final") if stage == "mask" or view.get("render")]


def check_images(task, evidence, size, min_iou):
    """The engine rendered every image, and its masks show the meshes that it handed over."""
    results = []

    def add(name, ok, measured, expected):
        results.append({"check": name, "status": "pass" if ok else "fail",
                        "measured": measured, "expected": expected})
    whole = merge(evidence.objects.values())
    views = {view["name"]: view for view in task["views"]}
    for view, stage in wanted_images(task):
        name, image = f"image {view} {stage}", evidence.images.get((view, stage))
        if image is None:
            add(name, False, "missing", "present")
            continue
        if image.shape[:2] != (size[1], size[0]):
            add(name, False, [image.shape[1], image.shape[0]], list(size))
        elif stage == "mask":
            value = iou(image.min(axis=2) < 128, silhouette(whole, views[view], size))
            add(name, value >= min_iou, round(value, 5), [min_iou, 1])
        else:
            value = round(spread(image), 3)
            add(name, value > MIN_SPREAD, value, "not one flat colour")
    return results


def passed(results):
    return bool(results) and all(item["status"] == "pass" for item in results)


# --- Task files ----------------------------------------------------------------------

def load_task(path):
    return parse_task(Path(path).read_bytes())


def parse_task(data):
    """Read a task and refuse one that the checks could not judge."""
    task = parse_json(data)
    need(isinstance(task, dict) and task.get("schema_version") == 1, "expected task schema_version 1")
    need(isinstance(task.get("id"), str) and NAME.fullmatch(task["id"]), "invalid task id")
    need(task.get("purpose") in ("benchmark", "practice"), "purpose must be benchmark or practice")
    need(isinstance(task.get("brief"), list) and all(isinstance(s, str) for s in task["brief"])
         and task["brief"], "the brief must be a list of lines")
    need(set(task.get("limits", {})) == {"active_s", "fresh_tokens", "revisions"}
         and all(type(v) is int and v > 0 for v in task["limits"].values()), "invalid limits")
    for name in ("final", "preview"):
        size = task["size"][name]
        need(len(size) == 2 and all(type(v) is int and 16 <= v <= 4096 and v % 2 == 0 for v in size),
             "image sizes must be even numbers of 16 to 4096")
    views = [view["name"] for view in task["views"]]
    need(len(set(views)) == len(views) and any(view.get("render") for view in task["views"]),
         "views need unique names and one with render")
    for view in task["views"]:
        need(NAME.fullmatch(view["name"]) and view["projection"] in ("orthographic", "perspective"),
             "invalid view")
        Camera(view, (16, 16))
    parts = [part["part"] for part in task["parts"]]
    need(len(set(parts)) == len(parts) and not {GROUND, DETAIL} & set(parts), "invalid parts")
    ids = [spec["id"] for spec in task["checks"]]
    need(len(set(ids)) == len(ids), "check ids must be unique")
    for spec in task["checks"]:
        need(hasattr(Checker, "check_" + spec["type"]), f"unknown check type {spec['type']!r}")
        used = spec.get("parts", [spec["part"]] if "part" in spec else [])
        need(all(part in parts for part in used), f"{spec['id']}: unknown part")
        need(spec["type"] != "silhouette" or spec["view"] in views, f"{spec['id']}: unknown view")
    need({"silhouette", "no_intersection", "extent"} <= {spec["type"] for spec in task["checks"]},
         "a task checks dimensions, intersections and silhouettes")
    need({part["part"] for part in task["reference"]["parts"]} == set(parts),
         "the reference must build every part")
    return task
