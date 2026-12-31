#!/usr/bin/env python3
"""Write the test files of this folder: one small flat, invented here, in the
ways that programs write such things.

    python3 make.py [--check]

Two rooms side by side, 4 x 3 m each, 2.7 m high; walls 300 mm outside and 100 mm
between; a door between the rooms, a window in each of the south wall's halves.
The three flats differ in version, unit, and in how shapes are written:

- flat-4.ifc: IFC4 in millimetres. Holes are rectangles moved through the wall; the
  windows are boxes, one of them sharing its numbers with the other; the door is
  drawn by its type. Quantities, properties and boundaries.
- flat-2x3.ifc: IFC2X3 in metres, everything drawn in plan and moved up, points
  shared by all who can, a door style with parameters, two doors of one style.
- rooms-2x3.ifc and slab-4.ifc: the same two rooms as a house, with what stands on, under and
  beside its walls; see `house`.
- flat-4x3.ifc: IFC4X3 in feet, turned by 30 degrees, outlines by lists of points;
  with comments, odd lines, a text in Latin 1, a record of the wrong form and
  two records with one number.
"""

import hashlib
import math
import pathlib
import sys

HERE = pathlib.Path(__file__).resolve().parent
DIGITS = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$"


def guid(text):
    n = int.from_bytes(hashlib.sha256(text.encode()).digest()[:16], "big")
    out = ""
    for _ in range(22):
        out = DIGITS[n % 64] + out
        n //= 64
    return out


def real(x):
    text = repr(round(float(x), 12) + 0.0).upper()
    if "E" in text and "." not in text:
        text = text.replace("E", ".E")
    return text[:-1] if text.endswith(".0") else text


class Ref(str):
    pass


class File:
    """Records, each written once when `share` is on."""

    def __init__(self, schema, scale, share):
        self.schema, self.scale, self.share = schema, scale, share
        self.lines, self.known = [], {}

    def value(self, v):
        if v is None:
            return "$"
        if isinstance(v, Ref):
            return str(v)
        if isinstance(v, bool):
            return ".T." if v else ".F."
        if isinstance(v, int):
            return str(v)
        if isinstance(v, float):
            return real(v)
        if isinstance(v, (list, tuple)):
            return "(" + ",".join(map(self.value, v)) + ")"
        return v

    def add(self, kind, *args, once=False):
        body = f"{kind}({','.join(map(self.value, args))})"
        # A thing has a shape and a placement of its own, whatever else is shared.
        own = ("IFCPRODUCTDEFINITIONSHAPE", "IFCLOCALPLACEMENT")
        shared = once or (self.share and kind not in own)
        if shared and body in self.known:
            return self.known[body]
        ref = Ref(f"#{len(self.lines) + 1}")
        self.lines.append(f"{ref}={body};")
        self.known[body] = ref
        return ref

    def size(self, mm):
        return float(mm) * self.scale

    # --- shapes ---------------------------------------------------------------

    def point(self, *xyz):
        return self.add("IFCCARTESIANPOINT", [self.size(c) for c in xyz])

    def direction(self, *xyz):
        return self.add("IFCDIRECTION", [float(c) for c in xyz], once=True)

    def axes(self, at=(0, 0, 0), z=None, x=None):
        return self.add(
            "IFCAXIS2PLACEMENT3D",
            self.point(*at),
            self.direction(*z) if z else None,
            self.direction(*x) if x else None,
        )

    def placement(self, parent, at=(0, 0, 0), z=None, x=None):
        return self.add("IFCLOCALPLACEMENT", parent, self.axes(at, z, x))

    def rectangle(self, x, y, middle=(0, 0)):
        where = self.add("IFCAXIS2PLACEMENT2D", self.point(*middle), self.direction(1, 0))
        return self.add("IFCRECTANGLEPROFILEDEF", ".AREA.", None, where, self.size(x), self.size(y))

    def outline(self, corners):
        points = [self.point(*c) for c in corners]
        curve = self.add("IFCPOLYLINE", [*points, points[0]])
        return self.add("IFCARBITRARYCLOSEDPROFILEDEF", ".AREA.", None, curve)

    def listed(self, corners):
        pairs = [[self.size(c) for c in p] for p in corners]
        args = [pairs, None] if self.schema.startswith("IFC4X3") else [pairs]
        points = self.add("IFCCARTESIANPOINTLIST2D", *args)
        steps = [f"IFCLINEINDEX(({i},{i % len(corners) + 1}))" for i in range(1, len(corners) + 1)]
        curve = self.add("IFCINDEXEDPOLYCURVE", points, "(" + ",".join(steps) + ")", ".F.")
        return self.add("IFCARBITRARYCLOSEDPROFILEDEF", ".AREA.", None, curve)

    def extrusion(self, profile, axes, depth, way=(0, 0, 1)):
        return self.add("IFCEXTRUDEDAREASOLID", profile, axes, self.direction(*way), self.size(depth))

    def shape(self, *items, kind="SweptSolid", more=()):
        body = self.add("IFCSHAPEREPRESENTATION", self.context, "'Body'", f"'{kind}'", list(items))
        return self.add("IFCPRODUCTDEFINITIONSHAPE", None, None, [body, *more])

    # --- things ---------------------------------------------------------------

    def rooted(self, kind, name, *args, key=None):
        said = f"'{name}'" if name is not None else None
        return self.add(kind, f"'{guid(f'{self.schema} {key or name}')}'", self.owner, said, None, *args)

    def units(self):
        si = lambda quantity, prefix, name: self.add("IFCSIUNIT", "*", quantity, prefix, name)
        if self.scale == 1:
            length = si(".LENGTHUNIT.", ".MILLI.", ".METRE.")
        else:
            length = si(".LENGTHUNIT.", None, ".METRE.")
        if self.scale not in (1, 0.001):
            one = self.add("IFCMEASUREWITHUNIT", "IFCLENGTHMEASURE(0.3048)", length)
            exponents = self.add("IFCDIMENSIONALEXPONENTS", 1, 0, 0, 0, 0, 0, 0)
            length = self.add("IFCCONVERSIONBASEDUNIT", exponents, ".LENGTHUNIT.", "'FOOT'", one)
        return self.add(
            "IFCUNITASSIGNMENT",
            [
                length,
                si(".AREAUNIT.", None, ".SQUARE_METRE."),
                si(".VOLUMEUNIT.", None, ".CUBIC_METRE."),
                si(".PLANEANGLEUNIT.", None, ".RADIAN."),
            ],
        )

    def start(self, turn=0):
        person = self.add("IFCPERSON", None, "'Example'", None, None, None, None, None, None)
        who = self.add("IFCORGANIZATION", None, "'Example'", None, None, None)
        both = self.add("IFCPERSONANDORGANIZATION", person, who, None)
        app = self.add("IFCAPPLICATION", who, "'1'", "'make.py'", "'make'")
        self.owner = self.add("IFCOWNERHISTORY", both, app, None, ".ADDED.", None, None, None, 0)
        self.context = self.add(
            "IFCGEOMETRICREPRESENTATIONCONTEXT", None, "'Model'", 3, 0.00001, self.axes(), None
        )
        project = self.rooted("IFCPROJECT", "Example", None, None, None, [self.context], self.units())
        x = (math.cos(math.radians(turn)), math.sin(math.radians(turn)), 0)
        ground = self.placement(None, (1000, 2000, 0) if turn else (0, 0, 0), (0, 0, 1) if turn else None, x if turn else None)
        site = self.rooted("IFCSITE", "Site", None, ground, None, None, ".ELEMENT.", None, None, None, None, None)
        house = self.rooted("IFCBUILDING", "House", None, self.placement(ground), None, None, ".ELEMENT.", None, None, None)
        self.level = self.placement(ground, (0, 0, 100))
        self.storey = self.rooted("IFCBUILDINGSTOREY", "Ground floor", None, self.level, None, None, ".ELEMENT.", self.size(100))
        for whole, part in ((project, site), (site, house), (house, self.storey)):
            self.rooted("IFCRELAGGREGATES", None, whole, [part], key=f"{whole}{part}")
        self.things, self.spaces = [], []

    def space(self, name, long_name, profile, axes, height=2700, clip=False):
        inside = ".INTERNAL." if self.schema != "IFC2X3" else ".INTERNAL."
        solid, kind = self.extrusion(profile, axes, height), "SweptSolid"
        if clip:
            # A roof that slopes over the room: what is over a plane is taken from it.
            plane = self.add("IFCPLANE", self.axes((0, 0, 2500), z=(0, 0.17, 0.985), x=(1, 0, 0)))
            solid = self.add("IFCBOOLEANCLIPPINGRESULT", ".DIFFERENCE.", solid, self.add("IFCHALFSPACESOLID", plane, ".F."))
            kind = "Clipping"
        s = self.rooted("IFCSPACE", name, None, self.placement(self.level), self.shape(solid, kind=kind), f"'{long_name}'", ".ELEMENT.", inside, None, key=f"space {name}")
        self.spaces.append(s)
        return s

    def newer(self, *args):
        """What later versions write after the attributes of the first."""
        return [] if self.schema == "IFC2X3" else list(args)

    def wall(self, name, place, solid, kind="IFCWALL"):
        w = self.rooted(kind, name, None, place, self.shape(solid), f"'{name}'", *self.newer(None))
        self.things.append(w)
        return w

    def hole(self, wall, name, place, solid):
        solids = solid if isinstance(solid, list) else [solid]
        o = self.rooted("IFCOPENINGELEMENT", f"Hole of {name}", None, place, self.shape(*solids), None, *self.newer(".OPENING."))
        self.rooted("IFCRELVOIDSELEMENT", None, wall, o, key=f"voids {name}")
        return o

    def filled(self, kind, name, hole, place, shape, width, height, *more):
        e = self.rooted(kind, name, None, place, shape, f"'{name}'", self.size(height), self.size(width), *more)
        self.rooted("IFCRELFILLSELEMENT", None, hole, e, key=f"fills {name}")
        self.things.append(e)
        return e

    def finish(self):
        self.rooted("IFCRELCONTAINEDINSPATIALSTRUCTURE", None, self.things, self.storey, key="in")
        self.rooted("IFCRELAGGREGATES", None, self.storey, self.spaces, key="spaces")

    def quantities(self, thing, name, amounts):
        """Lengths in the file's unit, areas and volumes in metres."""
        kinds = {1: "IFCQUANTITYLENGTH", 2: "IFCQUANTITYAREA", 3: "IFCQUANTITYVOLUME"}
        all = [
            self.add(kinds[d], f"'{n}'", None, None, self.size(x) if d == 1 else float(x), *self.newer(None))
            for n, d, x in amounts
        ]
        q = self.rooted("IFCELEMENTQUANTITY", name, None, all, key=f"{name} {thing}")
        self.rooted("IFCRELDEFINESBYPROPERTIES", None, [thing], q, key=f"has {name} {thing}")

    def properties(self, things, name, values):
        all = [self.add("IFCPROPERTYSINGLEVALUE", f"'{n}'", None, v, None) for n, v in values]
        p = self.rooted("IFCPROPERTYSET", name, all, key=f"{name} {things}")
        self.rooted("IFCRELDEFINESBYPROPERTIES", None, things, p, key=f"has {name} {things}")

    def text(self, lines=None):
        head = [
            "ISO-10303-21;",
            "HEADER;",
            "FILE_DESCRIPTION(('ViewDefinition [CoordinationView]'),'2;1');",
            "FILE_NAME('flat.ifc','2000-01-01T00:00:00',(''),(''),'make.py','make.py','');",
            f"FILE_SCHEMA(('{self.schema}'));",
            "ENDSEC;",
            "",
            "DATA;",
        ]
        return "\n".join([*head, *(lines or self.lines), "ENDSEC;", "", "END-ISO-10303-21;", ""])


def flat_4(twin=False):
    """With `twin`, each hole is drawn as two bodies: the same rectangle extruded from the middle
    plane of the wall, each way, as ArchiCAD writes them."""
    f = File("IFC4", 1, share=False)
    f.start()
    living = f.space("1", "Living room", f.rectangle(4000, 3000), f.axes((2000, 1500, 0)))
    bed = f.space("2", "Bedroom", f.rectangle(4000, 3000), f.axes((6100, 1500, 0)))
    # Each wall in its own placement, along x from its start.
    def wall(name, at, x, length, thick):
        place = f.placement(f.level, (*at, 0), (0, 0, 1), x)
        solid = f.extrusion(f.rectangle(length, thick, (length / 2, 0)), f.axes(), 2700)
        return place, f.wall(name, place, solid, "IFCWALLSTANDARDCASE")
    south_at, south = wall("South", (-300, -150), (1, 0, 0), 8700, 300)
    wall("North", (-300, 3150), (1, 0, 0), 8700, 300)
    wall("West", (-150, 0), (0, 1, 0), 3000, 300)
    wall("East", (8250, 0), (0, 1, 0), 3000, 300)
    middle_at, middle = wall("Middle", (4050, 0), (0, 1, 0), 3000, 100)

    def hole(wall, place, name, at, sill, w, h, thick):
        """A rectangle, its x upwards, moved through the wall."""
        own = f.placement(place, (at, -thick / 2, sill))
        solid = f.extrusion(f.rectangle(h, w, (h / 2, w / 2)), f.axes(z=(0, 1, 0), x=(0, 0, 1)), thick)
        if twin:
            # From the plane in the middle of the wall (thick / 2 on): 100 mm deeper each way.
            middle = (0, thick / 2, 0)
            out = f.extrusion(f.rectangle(h, w, (h / 2, -w / 2)), f.axes(middle, (0, -1, 0), (0, 0, 1)), thick / 2 + 100)
            more = 100 if twin == "uneven" else 0  # not the same rectangle: not one box
            into = f.extrusion(f.rectangle(h, w + more, (h / 2, (w + more) / 2)), f.axes(middle, (0, 1, 0), (0, 0, 1)), thick / 2 + 100)
            solid = [out, into]
        return own, f.hole(wall, name, own, solid)

    window_type = f.rooted("IFCWINDOWTYPE", "1200 x 1400", None, None, None, None, None, ".WINDOW.", ".SINGLE_PANEL.", None, None)
    # Both windows are drawn from the same numbers.
    pane = f.rectangle(1200, 60, (600, 150))
    windows = []
    for name, at in (("Window 1", 1700), ("Window 2", 5800)):
        place, h = hole(south, south_at, name, at, 900, 1200, 1400, 300)
        shape = f.shape(f.extrusion(pane, f.axes(), 1400))
        windows.append(f.filled("IFCWINDOW", name, h, f.placement(place), shape, 1200, 1400, ".WINDOW.", ".SINGLE_PANEL.", None))
        f.quantities(windows[-1], "Qto_WindowBaseQuantities", [("Width", 1, 1200), ("Height", 1, 1400), ("Perimeter", 1, 5200), ("Area", 2, 1.68)])
        f.quantities(h, "Qto_OpeningElementBaseQuantities", [("Width", 1, 1200), ("Height", 1, 1400), ("Depth", 1, 300), ("Area", 2, 1.68), ("Volume", 3, 0.504)])
    f.rooted("IFCRELDEFINESBYTYPE", None, windows, window_type, key="typed windows")
    # The door is drawn by its type, leaf and frame.
    parts = [f.extrusion(f.rectangle(800, 40, (400, 20)), f.axes(), 2100), f.extrusion(f.rectangle(50, 100, (25, 50)), f.axes(), 2100)]
    drawn = f.add("IFCSHAPEREPRESENTATION", f.context, "'Body'", "'SweptSolid'", parts)
    shared = f.add("IFCREPRESENTATIONMAP", f.axes(), drawn)
    door_type = f.rooted("IFCDOORTYPE", "800 x 2100", None, None, [shared], None, None, ".DOOR.", ".SINGLE_SWING_LEFT.", None, None)
    place, h = hole(middle, middle_at, "Door", 1100, 0, 800, 2100, 100)
    put = f.add("IFCCARTESIANTRANSFORMATIONOPERATOR3D", None, None, f.point(0, 0, 0), 1.0, None)
    door = f.filled("IFCDOOR", "Door", h, f.placement(place), f.shape(f.add("IFCMAPPEDITEM", shared, put), kind="MappedRepresentation"), 800, 2100, ".DOOR.", None, None)
    f.rooted("IFCRELDEFINESBYTYPE", None, [door], door_type, key="typed door")
    f.quantities(south, "Qto_WallBaseQuantities", [("Length", 1, 8700), ("GrossSideArea", 2, 23.49), ("NetSideArea", 2, 20.13), ("GrossVolume", 3, 7.047), ("NetVolume", 3, 6.039)])
    f.properties([living, bed], "Pset_SpaceOccupancyRequirements", [("OccupancyType", "IFCLABEL('Dwelling')"), ("OccupancyNumber", "IFCCOUNTMEASURE(2)")])
    f.properties([bed], "Rooms", [("Room", "IFCLABEL('Bedroom')")])
    f.properties([windows[0]], "Sizes", [("Ordered width", "IFCLENGTHMEASURE(1200.)")])
    plane = f.add("IFCPLANE", f.axes((0, 0, 0), (0, 1, 0), (1, 0, 0)))
    edge = f.add("IFCPOLYLINE", [f.add("IFCCARTESIANPOINT", [f.size(a), f.size(b)]) for a, b in ((1400, 900), (2600, 900), (2600, 2300), (1400, 2300), (1400, 900))])
    where = f.add("IFCCONNECTIONSURFACEGEOMETRY", f.add("IFCCURVEBOUNDEDPLANE", plane, edge, []), None)
    f.rooted("IFCRELSPACEBOUNDARY", "1stLevel", living, windows[0], where, ".PHYSICAL.", ".EXTERNAL.", key="bound")
    f.finish()
    return f.text()


def flat_2x3():
    f = File("IFC2X3", 0.001, share=True)
    f.start()
    box = lambda x0, y0, x1, y1: f.outline([(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
    f.space("1", "Soggiorno", box(0, 0, 4000, 3000), f.axes())
    f.space("2", "Camera", box(4100, 0, 8100, 3000), f.axes())
    at = lambda: f.placement(f.level)
    wall = lambda name, *corners: f.wall(name, at(), f.extrusion(box(*corners), f.axes(), 2700))
    south = wall("South", -300, -300, 8400, 0)
    wall("North", -300, 3000, 8400, 3300)
    wall("West", -300, 0, 0, 3000)
    wall("East", 8100, 0, 8400, 3000)
    middle = wall("Middle", 4000, 0, 4100, 3000)
    style = f.rooted("IFCWINDOWSTYLE", "1200 x 1400", None, None, None, None, ".NOTDEFINED.", ".SINGLE_PANEL.", False, False)
    windows = []
    for name, x in (("Window 1", 1400), ("Window 2", 5500)):
        hole = f.hole(south, name, at(), f.extrusion(box(x, -300, x + 1200, 0), f.axes((0, 0, 900)), 1400))
        windows.append(f.filled("IFCWINDOW", name, hole, at(), f.shape(f.extrusion(box(x, -200, x + 1200, -100), f.axes((0, 0, 900)), 1400)), 1200, 1400))
    f.rooted("IFCRELDEFINESBYTYPE", None, windows, style, key="typed windows")
    lining = f.rooted("IFCDOORLININGPROPERTIES", "Lining", 0.05, 0.03, None, None, None, None, None, None, None, None, None)
    panel = f.rooted("IFCDOORPANELPROPERTIES", "Panel", 0.04, ".SWINGING.", None, ".MIDDLE.", None)
    leaf = f.add("IFCSHAPEREPRESENTATION", f.context, "'Body'", "'SweptSolid'", [f.extrusion(f.outline([(0, 0), (800, 0), (800, 40), (0, 40)]), f.axes(), 2100)])
    shared = f.add("IFCREPRESENTATIONMAP", f.axes(), leaf)
    style = f.rooted("IFCDOORSTYLE", "800 x 2100", None, [lining, panel], [shared], None, ".SINGLE_SWING_LEFT.", ".WOOD.", True, False)
    put = f.add("IFCCARTESIANTRANSFORMATIONOPERATOR3D", None, None, f.point(0, 0, 0), 1.0, None)
    doors = []
    # In the middle wall, and from the living room to the outside.
    for name, w, corners, stands in (
        ("Door", middle, (4000, 1100, 4100, 1900), ((4050, 1900, 0), (0, 0, 1), (0, -1, 0))),
        ("House door", south, (200, -300, 1000, 0), ((200, -150, 0), (0, 0, 1), (1, 0, 0))),
    ):
        hole = f.hole(w, name, at(), f.extrusion(box(*corners), f.axes(), 2100))
        place = f.placement(f.level, *stands)
        doors.append(f.filled("IFCDOOR", name, hole, place, f.shape(f.add("IFCMAPPEDITEM", shared, put), kind="MappedRepresentation"), 800, 2100))
    f.rooted("IFCRELDEFINESBYTYPE", None, doors, style, key="typed doors")
    f.finish()
    return f.text()


def row_2x3():
    """Three rooms in a row, 4 x 3 m, with no door or window: a stretch of the long walls in the
    middle, between two walls across."""
    f = File("IFC2X3", 0.001, share=True)
    f.start()
    box = lambda x0, y0, x1, y1: f.outline([(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
    for name, x in (("1", 0), ("2", 4100), ("3", 8200)):
        f.space(name, "Room " + name, box(x, 0, x + 4000, 3000), f.axes())
    at = lambda: f.placement(f.level)
    wall = lambda name, *corners: f.wall(name, at(), f.extrusion(box(*corners), f.axes(), 2700))
    wall("South", -300, -300, 12500, 0)
    wall("North", -300, 3000, 12500, 3300)
    wall("West", -300, 0, 0, 3000)
    wall("East", 12200, 0, 12500, 3000)
    wall("Left", 4000, 0, 4100, 3000)
    wall("Right", 8100, 0, 8200, 3000)
    f.finish()
    return f.text()


def tee_2x3(window=None, rooms="polyline"):
    """A big room, and across a partition two small ones, side by side: a stretch of the
    partition is the border of the big room and one of the small ones."""
    f = File("IFC2X3", 0.001, share=True)
    f.start()
    box = lambda x0, y0, x1, y1: f.outline([(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
    # The rooms as polygons, or as rectangles, with or without a roof that slopes over them.
    shape = lambda x0, y0, x1, y1: f.rectangle(x1 - x0, y1 - y0, ((x0 + x1) / 2, (y0 + y1) / 2)) if "rectangle" in rooms else box(x0, y0, x1, y1)
    clip = "clipped" in rooms
    f.space("Big", "Big room", shape(0, 0, 8100, 3000), f.axes(), clip=clip)
    f.space("A", "Room A", shape(0, 3200, 4000, 6200), f.axes(), clip=clip)
    f.space("B", "Room B", shape(4100, 3200, 8100, 6200), f.axes(), clip=clip)
    at = lambda: f.placement(f.level)
    wall = lambda name, *corners: f.wall(name, at(), f.extrusion(box(*corners), f.axes(), 2700))
    wall("South", -300, -300, 8400, 0)
    wall("Top", -300, 6200, 8400, 6500)
    wall("West", -300, 0, 0, 6200)
    wall("East", 8100, 0, 8400, 6200)
    partition = wall("Partition", 0, 3000, 8100, 3200)
    wall("Cross", 4000, 3200, 4100, 6200)
    if window is not None:
        # A window in the part of the partition that is not moved, from `window` along it.
        hole = f.hole(partition, "Window", at(), f.extrusion(box(window, 3000, window + 1000, 3200), f.axes((0, 0, 900)), 1400))
        f.filled("IFCWINDOW", "Window", hole, at(), f.shape(f.extrusion(box(window, 3050, window + 1000, 3150), f.axes((0, 0, 900)), 1400)), 1000, 1400)
    f.finish()
    return f.text()


def fork_2x3():
    """A long room, and across a partition two small ones, one above the other, with a wall
    between them that ends at the partition: a stretch of the partition is the border of the
    long room and one of the small ones, and ends at the wall across (the sides of the walls
    are 100 thick, the partition and the wall across alike)."""
    f = File("IFC2X3", 0.001, share=True)
    f.start()
    box = lambda x0, y0, x1, y1: f.outline([(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
    f.space("Long", "Long room", box(0, 0, 5000, 4000), f.axes())
    f.space("South", "South room", box(5100, 0, 7100, 1600), f.axes())
    f.space("North", "North room", box(5100, 1700, 7100, 4000), f.axes())
    at = lambda: f.placement(f.level)
    wall = lambda name, *corners: f.wall(name, at(), f.extrusion(box(*corners), f.axes(), 2700))
    wall("South wall", -300, -300, 7400, 0)
    wall("North wall", -300, 4000, 7400, 4300)
    wall("West wall", -300, 0, 0, 4000)
    wall("East wall", 7100, 0, 7400, 4000)
    wall("Partition", 5000, 0, 5100, 4000)
    wall("Cross", 5100, 1600, 7100, 1700)
    f.finish()
    return f.text()


def flat_4x3():
    f = File("IFC4X3_ADD2", 1 / 304.8, share=False)
    f.start(turn=30)
    box = lambda x0, y0, x1, y1: f.listed([(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
    f.space("1", "K\\X2\\00FC\\X0\\che", box(0, 0, 4000, 3000), f.axes())
    f.space("2", "Schlafzimmer", box(4100, 0, 8100, 3000), f.axes())
    at = f.placement(f.level)
    walls = {}
    for name, *corners in (("South", -300, -300, 8400, 0), ("North", -300, 3000, 8400, 3300), ("Middle", 4000, 0, 4100, 3000)):
        walls[name] = f.wall(name, at, f.extrusion(box(*corners), None, 2700))
    for name, x in (("Window 1", 1400), ("Window 2", 5500)):
        hole = f.hole(walls["South"], name, at, f.extrusion(box(x, -300, x + 1200, 0), f.axes((0, 0, 900)), 1400))
        # Its body a box moved down from its head.
        solid = f.extrusion(box(x, -200, x + 1200, -100), f.axes((0, 0, 2300)), 1400, (0, 0, -1))
        f.filled("IFCWINDOW", name, hole, at, f.shape(solid), 1200, 1400, ".WINDOW.", ".SINGLE_PANEL.", None)
    hole = f.hole(walls["Middle"], "Door", at, f.extrusion(box(4000, 1100, 4100, 1900), None, 2100))
    f.filled("IFCDOOR", "Door", hole, at, f.shape(f.extrusion(box(4030, 1100, 4070, 1900), None, 2100)), 800, 2100, ".DOOR.", ".SINGLE_SWING_LEFT.", None)
    f.finish()
    lines = []
    for i, line in enumerate(f.lines):
        # Lines as people and programs leave them.
        if i % 17 == 3:
            line = line.replace("=", " = ", 1).replace("(", " (\n\t", 1)
        if i % 23 == 5:
            line += "  /* checked; #1 = nothing('*/"
        lines.append(line)
    n = len(lines)
    lines += [
        "",
        "/* A thing its version does not write so, and one number twice. */",
        f"#{n + 1}=IFCWALL('{guid('odd wall')}',$,'Odd',$,$,$,$,$);",
        f"#{n + 2}=IFCPROPERTYSINGLEVALUE('a',$,IFCLABEL('caff\u00e8'),$);",
        f"#{n + 2}=IFCPROPERTYSINGLEVALUE('b',$,IFCLABEL('x'),$);",
    ]
    return f.text(lines)


def house(schema, scale, share, by_room):
    """The same two rooms with floors, ceilings and a roof: room by room, where each ends at the
    walls or half way under them, or as one slab that goes through. Beams, a column, a lintel,
    cladding, furniture and a wall upstairs, some of which meet a wall that moves."""
    f = File(schema, scale, share)
    f.start()
    box = lambda x0, y0, x1, y1: f.outline([(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
    at = lambda: f.placement(f.level)
    solid = lambda corners, low, high: f.extrusion(box(*corners), f.axes((0, 0, low)), high - low)
    rooms = [f.space("1", "Living room", box(0, 0, 4000, 3000), f.axes()), f.space("2", "Bedroom", box(4100, 0, 8100, 3000), f.axes())]
    wall = lambda name, *corners: f.wall(name, at(), f.extrusion(box(*corners), f.axes(), 2700))
    # Where a slab goes through, the north wall is two, end to end behind the wall between the rooms.
    north = {"North": (-300, 3000, 8400, 3300)} if by_room else {"North": (-300, 3000, 4050, 3300), "North 2": (4050, 3000, 8400, 3300)}
    corners = {"South": (-300, -300, 8400, 0), **north, "West": (-300, 0, 0, 3000), "East": (8100, 0, 8400, 3000), "Middle": (4000, 0, 4100, 3000)}
    walls = {n: wall(n, *c) for n, c in corners.items()}

    def thing(kind, name, solids, *more, shape_kind="SweptSolid"):
        t = f.rooted(kind, name, None, at(), f.shape(*solids, kind=shape_kind), None, *more)
        f.things.append(t)
        return t

    slab = lambda name, of, corners, low, high: thing("IFCSLAB", name, [solid(corners, low, high)], of)
    covering = lambda name, of, corners, low, high: thing("IFCCOVERING", name, [solid(corners, low, high)], of)
    nets = ((0, 0, 4000, 3000), (4100, 0, 8100, 3000))
    # To the middle of the wall between them, and to the outer faces.
    halves = ((-300, -300, 4050, 3300), (4050, -300, 8400, 3300))
    if by_room:
        for i, (name, net, half) in enumerate(zip(("living", "bed"), nets, halves)):
            floor = slab(f"Floor {name}", ".FLOOR.", half, -200, 0)
            finish = covering(f"Tiles {name}", ".FLOORING.", net, 0, 15)
            ceiling = covering(f"Ceiling {name}", ".CEILING.", net, 2500, 2520)
            roof = slab(f"Roof {name}", ".ROOF.", half, 2700, 2900)
            width, depth = (half[2] - half[0]) / 1000, 3.6
            f.quantities(floor, "BaseQuantities", [("GrossArea", 2, width * depth), ("GrossVolume", 3, width * depth * 0.2), ("Perimeter", 1, 2000 * (width + depth)), ("Depth", 1, 200)])
            f.rooted("IFCRELCOVERSSPACES", None, rooms[i], [finish, ceiling], key=f"covers {name}")
            if name == "bed":
                f.properties([roof], "Roof", [("Area", f"IFCAREAMEASURE({real(width * depth)})")])
        # A strip under the wall itself, a slab upstairs that a wall stands on.
        covering("Strip under the wall", ".FLOORING.", (4000, 0, 4100, 3000), -10, 0)
        thing("IFCBEAM", "Beam over the wall", [solid((3950, 0, 4150, 3000), 2700, 2690 + 210)], *f.newer(None))
    else:
        through = slab("Slab under all", ".FLOOR.", (-300, -300, 8400, 3300), -200, 0)
        above = slab("Slab over all", ".FLOOR.", (-300, -300, 8400, 3300), 2700, 2900)
        # A hole in the upper one, away from every wall.
        o = f.rooted("IFCOPENINGELEMENT", "Hatch", None, at(), f.shape(solid((1000, 1000, 1600, 1600), 2690, 2910)), None, *f.newer(".OPENING."))
        f.rooted("IFCRELVOIDSELEMENT", None, above, o, key="voids slab")
        for s in (through, above):
            f.quantities(s, "Qto_SlabBaseQuantities", [("GrossArea", 2, 31.32)])
        beam = f.extrusion(f.rectangle(200, 300), f.axes((-300, 2000, 2550), (1, 0, 0), (0, 1, 0)), 8700)
        thing("IFCBEAM", "Beam across the walls", [beam], *f.newer(None))
        thing("IFCWALL", "Wall upstairs", [solid((4000, 0, 4100, 3000), 2900, 5600)], *f.newer(None))
        # A stair by its faces, against the wall.
        corners = [f.point(x, y, z) for z in (0, 1000) for x, y in ((3000, 2000), (4000, 2000), (4000, 2900), (3000, 2900))]
        sides = ((3, 2, 1, 0), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7))
        faces = [f.add("IFCFACE", [f.add("IFCFACEOUTERBOUND", f.add("IFCPOLYLOOP", [corners[i] for i in s]), True)]) for s in sides]
        stair = f.add("IFCFACETEDBREP", f.add("IFCCLOSEDSHELL", faces))
        thing("IFCSTAIR", "Stair", [stair], ".STRAIGHT_RUN_STAIR.", shape_kind="Brep")
    pipe = f.add("IFCCIRCLEPROFILEDEF", ".AREA.", None, f.add("IFCAXIS2PLACEMENT2D", f.point(0, 0), None), f.size(50))
    column = f.extrusion(pipe, f.axes((4050, -50, 0)), 2700)
    thing("IFCCOLUMN", "Column in the south wall", [column], *f.newer(None))
    thing("IFCCOLUMN", "Column at the end", [f.extrusion(pipe, f.axes((4300, 50, 0)), 2700)], *f.newer(None))
    furniture = "IFCFURNISHINGELEMENT" if schema == "IFC2X3" else "IFCFURNITURE"
    piece = lambda name, corners, high: thing(furniture, name, [solid(corners, 0, high)], *f.newer(None))
    piece("Wardrobe", (4100, 2000, 4700, 2990), 2200)
    piece("Bed", (6500, 1000, 8000, 2800), 500)
    piece("Bookcase", (3700, 200, 4000, 1000), 1800)
    piece("Chest", (2700, 20, 3300, 400), 1200)
    # A window in the south wall for each room, a lintel over the first, a door between the rooms.
    for name, x in (("Window 1", 1400), ("Window 2", 5500)):
        hole = f.hole(walls["South"], name, at(), solid((x, -300, x + 1200, 0), 900, 2300))
        f.filled("IFCWINDOW", name, hole, at(), f.shape(solid((x, -200, x + 1200, -100), 900, 2300)), 1200, 1400, *f.newer(".WINDOW.", ".SINGLE_PANEL.", None))
    hole = f.hole(walls["Middle"], "Door", at(), solid((4000, 1100, 4100, 1900), 0, 2100))
    f.filled("IFCDOOR", "Door", hole, at(), f.shape(solid((4030, 1100, 4070, 1900), 0, 2100)), 800, 2100, *f.newer(".DOOR.", ".SINGLE_SWING_LEFT.", None))
    thing("IFCBEAM", "Lintel", [solid((1200, -300, 2800, 0), 2300, 2500)], *f.newer(None))
    # Cladding before the south wall, with a hole of its own for each window.
    outer = f.add("IFCPOLYLINE", [f.add("IFCCARTESIANPOINT", [f.size(a), f.size(b)]) for a, b in ((-300, 0), (8400, 0), (8400, 2700), (-300, 2700), (-300, 0))])
    inner = [f.add("IFCPOLYLINE", [f.add("IFCCARTESIANPOINT", [f.size(a), f.size(b)]) for a, b in ((x, 900), (x + 1200, 900), (x + 1200, 2300), (x, 2300), (x, 900))]) for x in (1400, 5500)]
    face = f.add("IFCARBITRARYPROFILEDEFWITHVOIDS", ".AREA.", None, outer, inner)
    thing("IFCCOVERING", "Cladding", [f.extrusion(face, f.axes((0, -300, 0), (0, -1, 0), (1, 0, 0)), 50)], ".CLADDING.")
    f.finish()
    return f.text()


FILES = {
    "rooms-2x3.ifc": lambda: house("IFC2X3", 0.001, True, True).encode("ascii"),
    "slab-4.ifc": lambda: house("IFC4", 1, False, False).encode("ascii"),
    "flat-4.ifc": lambda: flat_4().encode("ascii"),
    "twin-4.ifc": lambda: flat_4(twin=True).encode("ascii"),
    "twin-uneven-4.ifc": lambda: flat_4(twin="uneven").encode("ascii"),
    "flat-2x3.ifc": lambda: flat_2x3().encode("ascii"),
    "row-2x3.ifc": lambda: row_2x3().encode("ascii"),
    "tee-2x3.ifc": lambda: tee_2x3().encode("ascii"),
    "tee-rectangle-2x3.ifc": lambda: tee_2x3(rooms="rectangle").encode("ascii"),
    "tee-clipped-2x3.ifc": lambda: tee_2x3(rooms="clipped").encode("ascii"),
    "tee-clipped-rectangle-2x3.ifc": lambda: tee_2x3(rooms="clipped rectangle").encode("ascii"),
    "tee-window-2x3.ifc": lambda: tee_2x3(4150).encode("ascii"),
    "tee-near-2x3.ifc": lambda: tee_2x3(4050).encode("ascii"),
    "fork-2x3.ifc": lambda: fork_2x3().encode("ascii"),
    "flat-4x3.ifc": lambda: flat_4x3().encode("latin-1").replace(b"\n", b"\r\n"),
}


def main():
    wrong = []
    for name, make in FILES.items():
        path = HERE / "files" / name
        data = make()
        if "--check" in sys.argv:
            if not path.exists() or path.read_bytes() != data:
                wrong.append(name)
        else:
            path.parent.mkdir(exist_ok=True)
            path.write_bytes(data)
    if wrong:
        sys.exit(f"not what make.py writes: {', '.join(wrong)}")


if __name__ == "__main__":
    main()
