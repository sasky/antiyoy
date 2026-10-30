"""Builds every Antiyoy Grid asset in Blender and exports assets/models/<name>.glb.

Run inside Blender (Blender MCP or the Text Editor):
    exec(open("/path/to/repo/assets/blender/build_assets.py").read())

Numbers come from docs/asset-spec.md; pivots, orientations and material keys follow
docs/blender-agent-prompt.md. Frame: +X east, +Y north, +Z up, 1 unit = hex circumradius.
Each asset is one object whose mesh data is named <name>, one material slot per key.
"""

import math
import os

import bmesh
import bpy
from mathutils import Vector as V

REPO = os.environ.get("ANTIYOY_REPO", "/Users/cam/Sasky/antiyoy")
MODELS_DIR = os.path.join(REPO, "assets", "models")
BLEND_PATH = os.path.join(REPO, "assets", "blender", "antiyoy_assets.blend")

TILE_R = 0.94
TILE_THICK = 0.41
TENT_CORNER = 2.51
TOWER_APEX = 4.48
FORT_APEX = 5.16
EPS = 1e-4

# ---------------------------------------------------------------- materials

FACTION = "#8FF3FF"  # preview only (slot 01 Ice); the engine tints at runtime


def srgb(hex_):
    def lin(c):
        return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4

    h = hex_.lstrip("#")
    return tuple(lin(int(h[i : i + 2], 16) / 255) for i in (0, 2, 4)) + (1.0,)


# name: (base, roughness, metallic, emission colour, strength, alpha)
MATERIALS = {
    "M_GlassBody": ("#121927", 0.4, 0.2, None, 0.0, 1.0),
    "M_Edge": ("#000000", 0.5, 0.0, FACTION, 3.0, 1.0),
    "M_Cap": ("#000000", 0.5, 0.0, FACTION, 5.0, 1.0),
    "M_TileTop": ("#11161F", 0.5, 0.0, FACTION, 0.13, 1.0),
    "M_TileRim": ("#000000", 0.5, 0.0, FACTION, 4.5, 1.0),
    "M_Underglow": ("#000000", 0.5, 0.0, FACTION, 1.2, 0.6),
    "M_BaseDisc": ("#000000", 0.5, 0.0, FACTION, 0.66, 1.0),
    "M_GroundRing": ("#000000", 0.5, 0.0, FACTION, 1.65, 1.0),
    "M_FarmTop": ("#000000", 0.5, 0.0, FACTION, 1.75, 1.0),
    "M_TentFace": ("#000000", 0.5, 0.0, FACTION, 1.0, 0.07),
    "M_TentFace_Fort": ("#000000", 0.5, 0.0, FACTION, 1.0, 0.09),
    "M_Growth": ("#000000", 0.5, 0.0, "#E8F0FF", 2.5, 1.0),
    "M_Growth_Shade": ("#E8F0FF", 0.5, 0.0, "#E8F0FF", 0.3, 0.3),
    "M_Growth_Lit": ("#E8F0FF", 0.5, 0.0, "#E8F0FF", 0.6, 0.6),
    "M_Grave": ("#000000", 0.5, 0.0, "#8A93A3", 0.8, 1.0),
    "M_OfflineOutline": ("#000000", 0.5, 0.0, "#6B7686", 1.0, 1.0),
    "M_Select": ("#000000", 0.5, 0.0, "#FFFFFF", 2.0, 1.0),
    "M_ReadyRing": ("#000000", 0.5, 0.0, FACTION, 3.0, 0.8),
}


def material(name):
    m = bpy.data.materials.get(name)
    if m is None:
        m = bpy.data.materials.new(name)
    base, rough, metal, emit, strength, alpha = MATERIALS[name]
    bsdf = next(n for n in m.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    bsdf.inputs["Base Color"].default_value = srgb(base)
    bsdf.inputs["Roughness"].default_value = rough
    bsdf.inputs["Metallic"].default_value = metal
    bsdf.inputs["Emission Color"].default_value = srgb(emit) if emit else (0, 0, 0, 1)
    bsdf.inputs["Emission Strength"].default_value = strength
    bsdf.inputs["Alpha"].default_value = alpha
    m.surface_render_method = "BLENDED" if alpha < 1.0 else "DITHERED"
    m.use_backface_culling = False
    m.diffuse_color = srgb(emit or base)[:3] + (alpha,)
    return m


# ---------------------------------------------------------------- geometry


def polar(r, deg, z, cx=0.0, cy=0.0):
    a = math.radians(deg)
    return V((cx + r * math.cos(a), cy + r * math.sin(a), z))


def hex_corners(r, z):
    """Flat-top hexagon, east corner first, counter-clockwise."""
    return [polar(r, 60 * k, z) for k in range(6)]


def diamond(cx, cy, hd, z):
    """Square at 45°: E, N, W, S vertices."""
    return [V((cx + hd, cy, z)), V((cx, cy + hd, z)), V((cx - hd, cy, z)), V((cx, cy - hd, z))]


def chamfer(ring, corners, width):
    """Cut `corners` of a convex plan ring with a face `width` wide.
    Returns the new ring and the indices of the sides that are chamfer faces."""
    out, faces = [], set()
    n = len(ring)
    for i, p in enumerate(ring):
        if i not in corners:
            out.append(p)
            continue
        a, b = ring[i - 1], ring[(i + 1) % n]
        da, db = (a - p).normalized(), (b - p).normalized()
        half = math.acos(max(-1.0, min(1.0, da.dot(db)))) / 2
        d = width / (2 * math.sin(half))
        out.append(p + da * d)
        faces.add(len(out) - 1)  # side from this vertex to the next one
        out.append(p + db * d)
    return out, faces


def fit_dashes(length, dash, gap):
    """Dash intervals that start and end on the segment ends (no clipped dash)."""
    n = max(1, round((length + gap) / (dash + gap)))
    s = length / (n * dash + (n - 1) * gap)
    d, g = dash * s, gap * s
    return [(i * (d + g), i * (d + g) + d) for i in range(n)]


class Geo:
    def __init__(self):
        self.verts = []
        self.faces = []  # (indices, material)

    def poly(self, pts, mat, facing):
        """Planar convex polygon whose normal points along `facing`."""
        pts = [V(p) for p in pts]
        n = V((0, 0, 0))
        for i, a in enumerate(pts):  # Newell normal
            b = pts[(i + 1) % len(pts)]
            n += V(((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y)))
        if n.dot(facing) < 0:
            pts.reverse()
        base = len(self.verts)
        self.verts += pts
        self.faces.append((list(range(base, base + len(pts))), mat))

    def poly_out(self, pts, mat, centre):
        c = sum((V(p) for p in pts), V()) / len(pts)
        self.poly(pts, mat, c - centre)

    def prism(self, ring, z0, z1, side, top=None, side_mats=None, bottom=False):
        lo = [V((p.x, p.y, z0)) for p in ring]
        hi = [V((p.x, p.y, z1)) for p in ring]
        c = sum(lo + hi, V()) / (2 * len(ring))
        for i in range(len(ring)):
            j = (i + 1) % len(ring)
            mat = (side_mats or {}).get(i, side)
            self.poly_out([lo[i], lo[j], hi[j], hi[i]], mat, c)
        if top:
            self.poly(hi, top, V((0, 0, 1)))
        if bottom:
            self.poly(lo, side, V((0, 0, -1)))

    def rod(self, a, b, r, mat, sides=4, caps=True):
        a, b = V(a), V(b)
        d = (b - a).normalized()
        helper = V((1, 0, 0)) if abs(d.z) > 0.9 else V((0, 0, 1))
        u = d.cross(helper).normalized()
        v = d.cross(u).normalized()
        offs = [
            (u * math.cos(2 * math.pi * (k + 0.5) / sides) + v * math.sin(2 * math.pi * (k + 0.5) / sides)) * r
            for k in range(sides)
        ]
        ra = [a + o for o in offs]
        rb = [b + o for o in offs]
        for k in range(sides):
            j = (k + 1) % sides
            self.poly([ra[k], ra[j], rb[j], rb[k]], mat, offs[k] + offs[j])
        if caps:
            self.poly(ra, mat, -d)
            self.poly(rb, mat, d)

    def dashed_rod(self, a, b, r, dash, gap, mat, sides=4, caps=True):
        a, b = V(a), V(b)
        L = (b - a).length
        d = (b - a) / L
        for t0, t1 in fit_dashes(L, dash, gap):
            self.rod(a + d * t0, a + d * t1, r, mat, sides, caps)

    def loop_rods(self, pts, r, mat, dashed=None, sides=4, caps=True):
        for i, a in enumerate(pts):
            b = pts[(i + 1) % len(pts)]
            if dashed:
                self.dashed_rod(a, b, r, *dashed, mat, sides, caps)
            else:
                self.rod(a, b, r, mat, sides, caps)

    def hex_tube(self, radius, z, r, mat, dashed=None, caps=True):
        """Horizontal flat-top hex ring with a square section of half-size r.
        Solid rings are mitred; dashed rings are separate beams per dash."""
        if dashed:
            self.loop_rods(hex_corners(radius, z), r, mat, dashed, 4, caps)
            return
        k = 1 / math.cos(math.radians(30))
        rings = []
        for dr, dz in ((r, -r), (r, r), (-r, r), (-r, -r)):
            rings.append([polar((radius + dr * k), 60 * i, z + dz) for i in range(6)])
        for s in range(4):
            t = (s + 1) % 4
            for i in range(6):
                j = (i + 1) % 6
                quad = [rings[s][i], rings[s][j], rings[t][j], rings[t][i]]
                mid = (polar(radius, 60 * i, z) + polar(radius, 60 * j, z)) / 2
                self.poly(quad, mat, sum(quad, V()) / 4 - mid)

    def torus(self, cx, cy, z, R, r, mat, major=32, minor=6):
        grid = []
        for i in range(major):
            a = 2 * math.pi * i / major
            radial = V((math.cos(a), math.sin(a), 0))
            grid.append(
                [
                    V((cx, cy, z)) + radial * (R + r * math.cos(2 * math.pi * j / minor)) + V((0, 0, r * math.sin(2 * math.pi * j / minor)))
                    for j in range(minor)
                ]
            )
        for i in range(major):
            i2 = (i + 1) % major
            for j in range(minor):
                j2 = (j + 1) % minor
                quad = [grid[i][j], grid[i2][j], grid[i2][j2], grid[i][j2]]
                a = 2 * math.pi * (i + 0.5) / major
                tube_c = V((cx, cy, z)) + V((math.cos(a), math.sin(a), 0)) * R
                self.poly(quad, mat, sum(quad, V()) / 4 - tube_c)

    def octahedron(self, c, hw, hh, mat):
        c = V(c)
        ring = diamond(c.x, c.y, hw, c.z)
        top, bot = c + V((0, 0, hh)), c - V((0, 0, hh))
        for i in range(4):
            j = (i + 1) % 4
            self.poly_out([ring[i], ring[j], top], mat, c)
            self.poly_out([ring[i], ring[j], bot], mat, c)

    def icosphere(self, c, r, mat):
        bm = bmesh.new()
        bmesh.ops.create_icosphere(bm, subdivisions=1, radius=r)
        for f in bm.faces:
            self.poly_out([V(c) + v.co for v in f.verts], mat, V(c))
        bm.free()

    def annulus(self, rin, rout, z, segs, mat, a0=0.0, a1=360.0):
        for i in range(segs):
            b0 = a0 + (a1 - a0) * i / segs
            b1 = a0 + (a1 - a0) * (i + 1) / segs
            self.poly([polar(rin, b0, z), polar(rout, b0, z), polar(rout, b1, z), polar(rin, b1, z)], mat, V((0, 0, 1)))

    def disc(self, r, z, segs, mat):
        self.poly([polar(r, 360 * i / segs, z) for i in range(segs)], mat, V((0, 0, 1)))

    def dashed_outline(self, pts, width, dash, gap, normal, mat, back=None):
        """Mitred, dashed strip outline of a convex planar polygon facing `normal`.
        Dashes are fitted per side so each corner gets a clean mitred L.
        `back`: also emit a copy facing -normal, offset by `back` along -normal."""
        n = len(pts)
        normal = normal.normalized()
        # inward in-plane normals for each side (polygon may be either winding)
        centroid = sum(pts, V()) / n
        side_n = []
        for i in range(n):
            e = (pts[(i + 1) % n] - pts[i]).normalized()
            m = normal.cross(e)
            mid = (pts[i] + pts[(i + 1) % n]) / 2
            if m.dot(centroid - mid) < 0:
                m = -m
            side_n.append(m)

        def offset(s):
            out = []
            for i in range(n):
                n1, n2 = side_n[i - 1], side_n[i]
                out.append(pts[i] + (n1 + n2) * (s / (1 + n1.dot(n2))))
            return out

        outer, inner = offset(-width / 2), offset(width / 2)
        for i in range(n):
            j = (i + 1) % n
            L = (pts[j] - pts[i]).length
            for t0, t1 in fit_dashes(L, dash, gap):
                f0, f1 = t0 / L, t1 / L
                q = [
                    inner[i].lerp(inner[j], f0),
                    outer[i].lerp(outer[j], f0),
                    outer[i].lerp(outer[j], f1),
                    inner[i].lerp(inner[j], f1),
                ]
                self.poly(q, mat, normal)
                if back is not None:
                    self.poly([p - normal * back for p in q], mat, -normal)

    def slab(self, a, b, width, thick, normal, mat):
        """Thin box from a to b: `width` in the plane, `thick` along `normal` (ribs)."""
        a, b, normal = V(a), V(b), V(normal).normalized()
        d = (b - a).normalized()
        side = normal.cross(d).normalized() * (width / 2)
        up = normal * (thick / 2)
        ra = [a - side - up, a + side - up, a + side + up, a - side + up]
        rb = [b - side - up, b + side - up, b + side + up, b - side + up]
        c = (a + b) / 2
        for k in range(4):
            j = (k + 1) % 4
            self.poly_out([ra[k], ra[j], rb[j], rb[k]], mat, c)
        self.poly(ra, mat, -d)
        self.poly(rb, mat, d)

    def to_mesh(self, name):
        mats = []
        for _, m in self.faces:
            if m not in mats:
                mats.append(m)
        bm = bmesh.new()
        bv = [bm.verts.new(v) for v in self.verts]
        for idx, m in self.faces:
            f = bm.faces.new([bv[i] for i in idx])
            f.material_index = mats.index(m)
            f.smooth = False
        bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-5)
        old = bpy.data.meshes.get(name)
        if old:
            old.name = name + "__old"
        me = bpy.data.meshes.new(name)
        bm.to_mesh(me)
        bm.free()
        for m in mats:
            me.materials.append(material(m))
        if old:
            bpy.data.meshes.remove(old)
        return me


# ---------------------------------------------------------------- assets

UNITS = {
    "unit_1_peasant": (0.18, 0.65, 0.34),
    "unit_2_spearman": (0.20, 1.00, 0.36),
    "unit_3_baron": (0.22, 1.75, 0.38),
    "unit_4_knight": (0.24, 2.00, 0.42),
}
EDGE_W = 0.02  # M_Edge strip width


def build(name):
    g = Geo()
    if name == "tile_hex":
        outer = hex_corners(TILE_R, 0.0)
        inner = hex_corners(TILE_R - 0.02 / math.cos(math.radians(30)), 0.0)
        g.poly(inner, "M_TileTop", V((0, 0, 1)))
        for i in range(6):  # top rim, flush with the top face
            j = (i + 1) % 6
            g.poly([inner[i], outer[i], outer[j], inner[j]], "M_TileRim", V((0, 0, 1)))
        glow_top = -TILE_THICK + 0.05
        for i in range(6):
            j = (i + 1) % 6
            mid = (outer[i] + outer[j]) / 2
            out = V((mid.x, mid.y, 0))
            top = [outer[j], outer[i]]
            if i in (3, 4, 5):  # SW, S, SE sides: lower front rim
                low = [V((p.x, p.y, glow_top)) for p in (outer[i], outer[j])]
                bot = [V((p.x, p.y, -TILE_THICK)) for p in (outer[i], outer[j])]
                g.poly([low[0], low[1], top[0], top[1]], "M_GlassBody", out)
                g.poly([bot[0], bot[1], low[1], low[0]], "M_Underglow", out)
            else:
                bot = [V((p.x, p.y, -TILE_THICK)) for p in (outer[i], outer[j])]
                g.poly([bot[0], bot[1], top[0], top[1]], "M_GlassBody", out)

    elif name in UNITS:
        hd, h, disc = UNITS[name]
        ring, edge = chamfer(diamond(0, 0, hd, 0), {3}, EDGE_W)  # south vertex
        g.prism(ring, 0.0, h, "M_GlassBody", "M_Cap", {i: "M_Edge" for i in edge})
        g.disc(disc, 0.004, 48, "M_BaseDisc")
        if name == "unit_2_spearman":
            g.octahedron((0, 0, 1.22), 0.10, 0.18, "M_Cap")
        elif name == "unit_3_baron":
            g.torus(0, 0, 0.85, 0.38, 0.02, "M_Edge")
        elif name == "unit_4_knight":
            g.torus(0, 0, 0.70, 0.42, 0.02, "M_Edge")
            g.torus(0, 0, 1.35, 0.32, 0.02, "M_Edge")
            g.octahedron((0, 0, 2.40), 0.14, 0.22, "M_Cap")

    elif name == "bld_town":
        for h, x, y in ((1.05, 0.0, 0.23), (0.70, -0.24, -0.10), (0.50, 0.24, -0.13)):
            ring, edge = chamfer(diamond(x, y, 0.16, 0), {3}, EDGE_W)
            g.prism(ring, 0.0, h, "M_GlassBody", "M_Edge", {i: "M_Edge" for i in edge})
        g.rod((0, 0.23, 1.18), (0, 0.23, 1.55), 0.015, "M_Edge", sides=6)
        g.icosphere((0, 0.23, 1.61), 0.06, "M_Cap")
        g.annulus(0.52, 0.56, 0.004, 48, "M_GroundRing")

    elif name == "bld_farm":
        s = 0.0125  # half-width of the stripe
        for x, y in ((0, 0.25), (0.25, 0), (0, -0.25), (-0.25, 0)):
            hd, z0, z1 = 0.20, 0.02, 0.08
            g.prism(diamond(x, y, hd, 0), z0, z1, "M_GlassBody")
            e, w = V((x + hd, y, z1)), V((x - hd, y, z1))
            ne, nw = V((x + hd - s, y + s, z1)), V((x - hd + s, y + s, z1))
            se, sw = V((x + hd - s, y - s, z1)), V((x - hd + s, y - s, z1))
            up = V((0, 0, 1))
            g.poly([ne, V((x, y + hd, z1)), nw], "M_FarmTop", up)
            g.poly([sw, V((x, y - hd, z1)), se], "M_FarmTop", up)
            g.poly([e, ne, nw, w, sw, se], "M_Edge", up)  # E–W stripe across the panel

    elif name in ("bld_tower", "bld_fortress"):
        if name == "bld_tower":
            r0, h0, r1, h1, apex, hh = 0.39, 0.16, 0.22, 2.34, TOWER_APEX, 0.35
        else:
            r0, h0, r1, h1, apex, hh = 0.48, 1.09, 0.30, 1.79, FORT_APEX, 0.41
        front = {4, 5}  # corners at 240° and 300° (the south-facing pair)
        ring, edge = chamfer(hex_corners(r0, 0), front, EDGE_W)
        g.prism(ring, 0.0, h0, "M_GlassBody", "M_Edge", {i: "M_Edge" for i in edge})
        ring, edge = chamfer(hex_corners(r1, 0), front, EDGE_W)
        g.prism(ring, h0, h1, "M_GlassBody", "M_Cap", {i: "M_Edge" for i in edge})
        g.rod((0, 0, h1), (0, 0, apex - hh), 0.02, "M_Edge", sides=6)

    elif name in ("tent_face", "tent_face_fort"):
        h, ribs, key = (
            (TOWER_APEX, (0.5,), "M_TentFace") if name == "tent_face" else (FORT_APEX, (0.5, 0.75), "M_TentFace_Fort")
        )
        o, a, b = V((0, 0, 0)), polar(TENT_CORNER, 60, -h), polar(TENT_CORNER, 120, -h)
        normal = (a - o).cross(b - o).normalized()
        if normal.y < 0:
            normal = -normal  # outward = north, over neighbour N
        g.poly([o, a, b], key, normal)
        for t in ribs:
            g.slab(a * t, b * t, 0.025, 0.006, normal, "M_Edge")

    elif name in ("tent_offline", "tent_offline_fort"):
        h = TOWER_APEX if name == "tent_offline" else FORT_APEX
        tri = [V((0, 0, 0)), polar(TENT_CORNER, 60, -h), polar(TENT_CORNER, 120, -h)]
        normal = (tri[1] - tri[0]).cross(tri[2] - tri[0]).normalized()
        if normal.y < 0:
            normal = -normal
        c = sum(tri, V()) / 3
        inset = [c + (p - c) * 0.8 + normal * 0.004 for p in tri]
        g.dashed_outline(inset, 0.03, 0.16, 0.10, normal, "M_OfflineOutline", back=0.0005)

    elif name == "tent_edge":
        g.rod((0, 0, 0), (0, 0, 1), 0.015, "M_Edge", sides=6)
    elif name == "tent_base":
        g.rod((-TENT_CORNER / 2, 0, 0), (TENT_CORNER / 2, 0, 0), 0.012, "M_Edge", sides=4)
    elif name == "tent_base_dashed":
        g.dashed_rod((-TENT_CORNER / 2, 0, 0), (TENT_CORNER / 2, 0, 0), 0.012, 0.14, 0.09, "M_Edge", sides=4)

    elif name == "tent_crystal":
        g.octahedron((0, 0, 0), 0.15, 0.35, "M_Cap")
        g.hex_tube(0.28, 0.0, 0.015, "M_Cap")
    elif name == "tent_crystal_fort":
        g.octahedron((0, 0, 0), 0.20, 0.41, "M_Cap")
        g.hex_tube(0.35, 0.0, 0.015, "M_Cap")
        g.hex_tube(0.48, 0.0, 0.012, "M_Cap", dashed=(0.08, 0.07), caps=False)

    elif name == "fx_ready_ring":
        g.annulus(0.94, 1.0, 0.006, 48, "M_ReadyRing")
    elif name == "fx_ready_ring_static":
        g.annulus(0.47, 0.50, 0.006, 48, "M_ReadyRing")
    elif name == "fx_select_ring":
        step = 360 / 24
        for i in range(24):
            g.annulus(0.575, 0.605, 0.008, 4, "M_Select", step * i, step * (i + 0.6))
    elif name == "fx_attack_hex":
        g.dashed_outline(hex_corners(TILE_R * 0.75, 0.01), 0.035, 0.14, 0.09, V((0, 0, 1)), "M_Select")

    elif name == "nat_pine":
        for h, hd, x, y in ((1.20, 0.12, 0.0, 0.0), (0.75, 0.10, -0.26, -0.13), (0.55, 0.09, 0.24, -0.20)):
            base = diamond(x, y, hd, 0.0)
            apex = V((x, y, h))
            c = V((x, y, h / 3))
            for i in range(4):
                j = (i + 1) % 4
                east = (base[i].x + base[j].x) / 2 > x + EPS
                g.poly_out([base[i], base[j], apex], "M_Growth_Lit" if east else "M_Growth_Shade", c)
                g.rod(base[i], apex, 0.008, "M_Growth")
            g.loop_rods(base, 0.008, "M_Growth")

    elif name == "nat_palm":
        e = 0.085
        g.rod((0, 0, 0), (0, 0, 0.72 - e), 0.02, "M_Growth", sides=6)
        for h, x in ((0.72, 0.0), (0.47, -0.22), (0.37, 0.22)):
            lo = [V((x - e, -e, h - e)), V((x + e, -e, h - e)), V((x + e, e, h - e)), V((x - e, e, h - e))]
            hi = [p + V((0, 0, 2 * e)) for p in lo]
            c = V((x, 0, h))
            for i in range(4):
                j = (i + 1) % 4
                east = (lo[i].x + lo[j].x) / 2 > x + EPS
                g.poly_out([lo[i], lo[j], hi[j], hi[i]], "M_Growth_Lit" if east else "M_Growth_Shade", c)
                g.rod(lo[i], hi[i], 0.007, "M_Growth")
            g.poly(hi, "M_Growth_Lit", V((0, 0, 1)))
            g.loop_rods(lo, 0.007, "M_Growth")
            g.loop_rods(hi, 0.007, "M_Growth")
            if x != 0.0:  # short side stem from the trunk to the cube's inner face
                g.rod((0, 0, h - 0.12), (x - math.copysign(e, x), 0, h - 0.03), 0.012, "M_Growth")

    elif name == "nat_grave":
        hd, h = 0.18, 0.65
        lo, hi = diamond(0, 0, hd, 0.0), diamond(0, 0, hd, h)
        dash = (0.06, 0.045)
        g.loop_rods(lo, 0.008, "M_Grave", dash)
        g.loop_rods(hi, 0.008, "M_Grave", dash)
        for i in range(4):
            g.dashed_rod(lo[i], hi[i], 0.008, *dash, "M_Grave")
        # small X on the south-east face (S vertex -> E vertex), camera-facing on the east side
        s_, e_ = lo[3], lo[0]
        out = V((1, -1, 0)).normalized() * 0.012
        along = (e_ - s_).normalized() * 0.07
        c = (s_ + e_) / 2 + V((0, 0, h * 0.55)) + out
        up = V((0, 0, 0.07))
        g.rod(c - along - up, c + along + up, 0.008, "M_Grave")
        g.rod(c - along + up, c + along - up, 0.008, "M_Grave")
    else:
        raise ValueError(name)
    return g


GROUPS = {
    "Tiles": ["tile_hex"],
    "Units": list(UNITS),
    "Buildings": ["bld_town", "bld_farm", "bld_tower", "bld_fortress"],
    "Tent": [
        "tent_face",
        "tent_face_fort",
        "tent_edge",
        "tent_base",
        "tent_base_dashed",
        "tent_offline",
        "tent_offline_fort",
        "tent_crystal",
        "tent_crystal_fort",
    ],
    "FX": ["fx_ready_ring", "fx_ready_ring_static", "fx_select_ring", "fx_attack_hex"],
    "Nature": ["nat_pine", "nat_palm", "nat_grave"],
}
ALL = [n for names in GROUPS.values() for n in names]


def build_scene():
    """(Re)build every asset object. Objects are laid out in rows for viewing only;
    the export zeroes each object's transform, so mesh data is the contract."""
    scene = bpy.context.scene
    scene.unit_settings.system = "METRIC"
    scene.unit_settings.scale_length = 1.0
    root = bpy.data.collections.get("Assets") or bpy.data.collections.new("Assets")
    if root.name not in scene.collection.children:
        scene.collection.children.link(root)
    out = {}
    for row, (group, names) in enumerate(GROUPS.items()):
        col = bpy.data.collections.get(group) or bpy.data.collections.new(group)
        if col.name not in root.children:
            root.children.link(col)
        for k, name in enumerate(names):
            me = build(name).to_mesh(name)
            obj = bpy.data.objects.get(name)
            if obj is None:
                obj = bpy.data.objects.new(name, me)
            else:
                obj.data = me
            for c in list(obj.users_collection):
                c.objects.unlink(obj)
            col.objects.link(obj)
            if group == "Tent":  # apex pivots: hang the faces above the other rows
                obj.location = (k * 6.0 - 6.0, 12.0, 6.0)
            else:
                obj.location = (k * 2.5, -row * 4.0, 0.0)
            obj.rotation_euler = (0, 0, 0)
            obj.scale = (1, 1, 1)
            out[name] = obj
    return out


def export_all(objs):
    os.makedirs(MODELS_DIR, exist_ok=True)
    report = {}
    for name, obj in objs.items():
        loc = obj.location.copy()
        obj.location = (0, 0, 0)
        bpy.ops.object.select_all(action="DESELECT")
        obj.select_set(True)
        bpy.context.view_layer.objects.active = obj
        bpy.ops.export_scene.gltf(
            filepath=os.path.join(MODELS_DIR, name + ".glb"),
            export_format="GLB",
            use_selection=True,
            export_yup=True,
            export_apply=True,
            export_normals=True,
            export_texcoords=False,
            export_tangents=False,
            export_materials="EXPORT",
            export_attributes=False,
            export_animations=False,
            export_skins=False,
            export_morph=False,
            export_cameras=False,
            export_lights=False,
            export_extras=False,
        )
        obj.location = loc
        me = obj.data
        me.calc_loop_triangles()
        bb = [V(c) for c in obj.bound_box]  # local = exported vertex space
        report[name] = {
            "tris": len(me.loop_triangles),
            "mats": [m.name for m in me.materials],
            "min": [round(min(v[i] for v in bb), 4) for i in range(3)],
            "max": [round(max(v[i] for v in bb), 4) for i in range(3)],
        }
    return report


def run(save=True):
    objs = build_scene()
    report = export_all(objs)
    if save:
        os.makedirs(os.path.dirname(BLEND_PATH), exist_ok=True)
        bpy.ops.wm.save_as_mainfile(filepath=BLEND_PATH)
    return report
