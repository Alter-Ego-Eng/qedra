"""Checks of the recursive and ordered queries of the generated bom service.

Every expectation comes from the model (model/fixtures/bom.tuml): a query
that follows an association gives every object reached in one or more
steps, each once, ordered by id, even when the links go round in a circle.
The links of the many-to-many association are written with psql, as the
API does not change them.
"""

import json
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

BASE = "http://127.0.0.1:8080"
TOKEN = open(sys.argv[1]).read().strip()
COMPOSE = sys.argv[2].split()
failures = []


def call(method, path, body=None):
    data = None if body is None else json.dumps(body).encode()
    request = urllib.request.Request(BASE + path, data=data, method=method)
    if data is not None:
        request.add_header("Content-Type", "application/json")
    request.add_header("Authorization", "Bearer " + TOKEN)
    try:
        with urllib.request.urlopen(request, timeout=10) as r:
            text = r.read().decode()
            return r.status, json.loads(text) if text else None
    except urllib.error.HTTPError as e:
        text = e.read().decode()
        try:
            return e.code, json.loads(text)
        except ValueError:
            return e.code, text


def check(what, condition, detail=""):
    print(("ok   " if condition else "FAIL ") + what)
    if not condition:
        print("     " + str(detail))
        failures.append(what)


def sql(statement):
    subprocess.run(
        COMPOSE + ["exec", "-T", "database", "psql", "-U", "postgres", "-d", "bom",
                   "-v", "ON_ERROR_STOP=1", "-qAt", "-c", statement],
        check=True,
    )


def wait():
    for _ in range(120):
        try:
            with urllib.request.urlopen(BASE + "/health", timeout=2):
                return
        except Exception:
            time.sleep(1)
    sys.exit("the service did not start")


def part(name, stock, assembly=None):
    body = {"name": name, "stock": stock}
    if assembly is not None:
        body["assembly_id"] = assembly
    status, p = call("POST", "/api/parts", body)
    assert status == 201, (status, p)
    return p["id"]


def query(pid, name, **params):
    path = f"/api/parts/{pid}/queries/{name}"
    if params:
        path += "?" + urllib.parse.urlencode(params)
    return call("GET", path)


def ids(answer):
    return [p["id"] for p in answer]


wait()
product = part("product", 1)
a = part("frame", 10, product)
b = part("wheel", 0, product)
c = part("hub", 3, a)
d = part("bolt", 7, c)
other = part("other", 4)

status, answer = query(product, "parts-below")
check("parts below: every part at any depth", status == 200 and sorted(ids(answer)) == sorted([a, b, c, d]), answer)
check("parts below: ordered by id", status == 200 and ids(answer) == sorted(ids(answer)), answer)
status, answer = query(other, "parts-below")
check("parts below a part without components: none", (status, answer) == (200, []), answer)
status, answer = query(product, "missing-parts", needed=5)
check("missing parts: the condition on each part reached", status == 200 and sorted(ids(answer)) == sorted([b, c]), answer)
status, _ = query(product, "missing-parts", needed=0)
check("missing parts: a parameter outside its range is refused: 409", status == 409, status)
status, answer = query(d, "assemblies-above")
check("assemblies above: the names up to the product", status == 200 and sorted(answer) == ["frame", "hub", "product"], answer)
status, _ = query("00000000-0000-0000-0000-000000000000", "parts-below")
check("a part that does not exist is not found", status == 404, status)

# A circle: the product becomes a component of the bolt.
status, _ = call("PATCH", f"/api/parts/{product}", {"assembly_id": d})
check("a link that closes a circle is accepted", status == 200, status)
status, answer = query(product, "parts-below")
check("parts below in a circle: each part once, the part itself included", status == 200 and sorted(ids(answer)) == sorted([product, a, b, c, d]), answer)
status, answer = query(d, "assemblies-above")
check("assemblies above in a circle: each once", status == 200 and sorted(answer) == ["bolt", "frame", "hub", "product"], answer)

# The many-to-many association, in a circle: wheel -> x -> y -> wheel.
x = part("wheel two", 0)
y = part("wheel three", 5)
sql(f"INSERT INTO succession (replaced_id, replacements_id) VALUES ('{b}', '{x}'), ('{x}', '{y}'), ('{y}', '{b}')")
status, answer = query(b, "successors")
check("successors through a join table: those in stock", status == 200 and ids(answer) == [y], answer)
status, answer = query(y, "successors")
check("successors in a circle: the part itself, in stock, once", status == 200 and ids(answer) == [y], answer)

# Orderings (step 27): by a key, equal keys by id; texts by their bytes,
# so "Zeta" comes before "bolt" whatever the database's collation.
part("Zeta", 2)
part("hub", 3)
status, everything = call("GET", "/api/parts")
assert status == 200 and everything["next"] is None, (status, everything)
everything = everything["items"]
status, answer = call("GET", "/api/parts/queries/stocked-parts?minimum=3")
expected = [p["id"] for p in sorted((p for p in everything if p["stock"] >= 3), key=lambda p: (-p["stock"], p["id"]))]
check("stocked parts: highest stock first, equal stocks by id", status == 200 and ids(answer) == expected, answer)
status, answer = call("GET", "/api/parts/queries/part-names")
expected = sorted({p["name"] for p in everything}, key=lambda n: n.encode())
check("part names: each once, in the order of their bytes", status == 200 and answer == expected, answer)
status, below = query(a, "parts-below")
status2, answer = query(a, "parts-below-by-stock")
expected = [p["id"] for p in sorted(below, key=lambda p: (p["stock"], p["id"]))]
check("parts below by stock: the least stocked first", status == status2 == 200 and ids(answer) == expected, answer)

if failures:
    sys.exit(f"{len(failures)} checks failed")
