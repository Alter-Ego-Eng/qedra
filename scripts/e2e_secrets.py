"""Checks of the generated clinic service (model/fixtures/patients.tuml): what
the marks `secret` and `personal data` promise, on a real database.
"""

from concurrent.futures import ThreadPoolExecutor
import json
import socket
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


def call(method, path, body=None, timeout=10):
    data = None if body is None else json.dumps(body).encode()
    request = urllib.request.Request(BASE + path, data=data, method=method)
    if data is not None:
        request.add_header("Content-Type", "application/json")
    request.add_header("Authorization", "Bearer " + TOKEN)
    try:
        with urllib.request.urlopen(request, timeout=timeout) as r:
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
    return subprocess.run(
        COMPOSE + ["exec", "-T", "database", "psql", "-U", "postgres", "-d", "clinic",
                   "-v", "ON_ERROR_STOP=1", "-qAt", "-c", statement],
        check=True, capture_output=True, text=True,
    ).stdout.strip()


def wait():
    for _ in range(120):
        try:
            with urllib.request.urlopen(BASE + "/health", timeout=2):
                return
        except Exception:
            time.sleep(1)
    sys.exit("the service did not start")


CODE = "correct horse 7"
PHRASE = "a phrase nobody says"
PERSON = "ada@example.org"
CHECK = "/access-code/check"


def patient(**more):
    body = {"email": PERSON, "born": "1990-02-03", "access_code": CODE,
            "contact": {"name": "Byron Surname", "relation": "father"}, **more}
    return call("POST", "/api/patients", body)


def guess(id, text, path=CHECK):
    return call("POST", f"/api/patients/{id}{path}", {"guess": text})


wait()
status, first = patient(recovery_phrase=PHRASE)
check("a patient is created with its secrets", status == 201, (status, first))
id = first["id"]
answers = [first, call("GET", f"/api/patients/{id}")[1], call("GET", "/api/patients")[1],
           call("PATCH", f"/api/patients/{id}", {"visits": 3})[1]]
check("no answer holds a secret, a hash or their names",
      not any(x in json.dumps(answers) for x in (CODE, PHRASE, "argon2", "access_code", "recovery")),
      answers)
check("the personal data is given to who may read it", first["email"] == PERSON, first)

# A kind of text (`email address`) brings its format; a query asked with
# personal data takes it in the body, since an address is logged on its way.
BY_EMAIL = "/api/patients/queries/patients-by-email"
status, found = call("POST", BY_EMAIL, {"wanted": PERSON})
check("a query is asked with personal data in its body",
      status == 200 and [p["id"] for p in found] == [id], (status, found))
check("not in its address", call("GET", BY_EMAIL + "?wanted=nobody")[0] == 405)
for wrong in ("no-at-sign.example", "two@at@signs", "a space@example.org", "a@" + "x" * 260):
    for status, answer in (patient(email=wrong), call("POST", BY_EMAIL, {"wanted": wrong})):
        check(f"a text of another form is refused, not repeated ({wrong[:20]})",
              status in (409, 422) and wrong not in json.dumps(answer), (status, answer))

hashes = sql('SELECT "hash" FROM "patient_access_code_secret"')
check("the database holds an Argon2id hash", hashes.startswith("$argon2id$v=19$m=19456,t=2,p=1$"), hashes)
dump = subprocess.run(COMPOSE + ["exec", "-T", "database", "pg_dump", "-U", "postgres", "clinic"],
                      check=True, capture_output=True, text=True).stdout
check("the database holds no secret", CODE not in dump and PHRASE not in dump)

for wrong, body in [("too short", {"access_code": "short"}), ("too long", {"access_code": "x" * 65}),
                    ("empty", {"recovery_phrase": ""})]:
    status, answer = call("PATCH", f"/api/patients/{id}", body)
    check(f"a secret {wrong} is refused, not repeated",
          status == 422 and "x" * 65 not in json.dumps(answer), (status, answer))
status, answer = call("POST", "/api/patients", {"email": PERSON, "born": "1990-02-03",
                                              "contact": {"name": "B", "relation": "father"}})
check("a required secret is asked for", status == 422, (status, answer))

check("the right guess matches", guess(id, CODE) == (200, {"matches": True}))
check("the optional secret too", guess(id, PHRASE, "/recovery-phrase/check") == (200, {"matches": True}))
check("a wrong guess does not", guess(id, "wrong horse") == (200, {"matches": False}))
check("a right guess starts the count again", guess(id, CODE)[1] == {"matches": True}
      and sql('SELECT "misses" FROM "patient_access_code_secret"') == "0")

# Together: the row is locked, so no guess is free.
with ThreadPoolExecutor(20) as pool:
    many = list(pool.map(lambda k: guess(id, f"wrong {k}")[0], range(20)))
check("of twenty wrong guesses at once, five are answered",
      many.count(200) == 5 and many.count(429) == 15, many)
check("then even the right one waits", guess(id, CODE)[0] == 429, guess(id, CODE))
check("the other secret of the patient does not",
      guess(id, PHRASE, "/recovery-phrase/check")[1] == {"matches": True})
_, second = patient(access_code="another code 9")
other = second["id"]
check("nor does another patient", guess(other, "another code 9")[1] == {"matches": True})
sql("UPDATE \"patient_access_code_secret\" SET \"missed\" = now() - interval '16 minutes'"
    f" WHERE \"patient_id\" = '{id}'")
check("after the wait, a wrong guess is answered", guess(id, "wrong again") == (200, {"matches": False}))
check("and counts from one", sql(f"SELECT \"misses\" FROM \"patient_access_code_secret\" WHERE \"patient_id\" = '{id}'") == "1")

call("PATCH", f"/api/patients/{id}", {"access_code": "a new code 11"})
check("a changed secret is the new one", guess(id, "a new code 11")[1] == {"matches": True}
      and guess(id, CODE)[1] == {"matches": False})
check("a patient without the optional secret matches nothing",
      guess(other, PHRASE, "/recovery-phrase/check") == (200, {"matches": False}))
call("PATCH", f"/api/patients/{id}", {"recovery_phrase": None})
check("a removed secret matches nothing",
      guess(id, PHRASE, "/recovery-phrase/check") == (200, {"matches": False}))
missing = "00000000-0000-4000-8000-000000000000"
check("no patient, no answer", guess(missing, CODE)[0] == 404, guess(missing, CODE))
check("a deleted patient leaves no hash", call("DELETE", f"/api/patients/{id}")[0] == 204
      and sql('SELECT count(*) FROM "patient_access_code_secret"') == "1")

# What one request may take.
status, answer = call("PATCH", f"/api/patients/{other}", {"email": "x" * 2_000_000})
check("a request too large is refused", status == 413, (status, answer))
hold = subprocess.Popen(COMPOSE + ["exec", "-T", "database", "psql", "-U", "postgres", "-d", "clinic", "-qAt",
                                   "-c", 'BEGIN; SELECT 1 FROM "patient" FOR UPDATE; SELECT pg_sleep(45)'],
                        stdout=subprocess.DEVNULL)
time.sleep(2)
start = time.time()
status, answer = call("PATCH", f"/api/patients/{other}", {"visits": 5}, timeout=60)
took = time.time() - start
check("a request that waits too long is given up", status == 503 and 20 < took < 31, (status, answer, took))
waiting = "SELECT count(*) FROM pg_stat_activity WHERE state = 'active' AND query LIKE '%FOR UPDATE%' AND query NOT LIKE '%pg_sleep%' AND pid <> pg_backend_pid()"
check("and leaves nothing waiting in the database", sql(waiting) == "0", sql(waiting))
hold.wait()
check("its change is not made", call("GET", f"/api/patients/{other}")[1]["visits"] == 0)
check("the next request is served", call("PATCH", f"/api/patients/{other}", {"visits": 5})[0] == 200)

# A client that never finishes its request.
with socket.create_connection(("127.0.0.1", 8080), timeout=60) as slow:
    slow.sendall(f"POST /api/patients HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {TOKEN}\r\n"
                 "Content-Type: application/json\r\nContent-Length: 500\r\n\r\n{".encode())
    start = time.time()
    first_line = slow.recv(100).decode().split("\r\n")[0]
    took = time.time() - start
check("a body that never ends is given up", " 503 " in first_line and 28 < took < 35, (first_line, took))

# Lists, a page at a time.
sql('INSERT INTO "patient" ("id", "email", "born", "risk", "visits", "contact")'
    " SELECT gen_random_uuid(), 'p' || n || '@example.org', '1990-02-03', 'Low', 0, '{\"name\": \"n\", \"relation\": \"r\"}'"
    " FROM generate_series(1, 204) n")
every = sql('SELECT "id" FROM "patient" ORDER BY "id"').split()
pages, after = [], ""
while after is not None and len(pages) < 9:
    status, page = call("GET", "/api/patients" + (f"?after={after}" if after else ""))
    assert status == 200, (status, page)
    pages.append([p["id"] for p in page["items"]])
    after = page["next"]
check("pages of at most a hundred", [len(p) for p in pages] == [100, 100, len(every) - 200], [len(p) for p in pages])
check("together they hold every patient once, in order", sum(pages, []) == every)
sql(f"DELETE FROM \"patient\" WHERE \"id\" IN (SELECT \"id\" FROM \"patient\" WHERE \"id\" <> '{other}' ORDER BY \"id\" DESC LIMIT {len(every) - 200})")
status, page = call("GET", f"/api/patients?after={pages[0][-1]}")
check("exactly a full page is the last", len(page["items"]) == 100 and page["next"] is None, (len(page["items"]), page["next"]))
check("a place that is no id is refused", call("GET", "/api/patients?after=x")[0] == 400)
check("so is a parameter it does not have", call("GET", "/api/patients?limit=9999")[0] == 400)

# A query in pages, with many patients equal in order: none twice, none lost.
sql('UPDATE "patient" SET "visits" = (\'x\' || substr("id"::text, 1, 1))::bit(4)::int % 3')
FREQUENT = "/api/patients/queries/frequent-patients"
in_order = sql('SELECT "id" FROM "patient" WHERE "visits" >= 1 OR "risk" = \'High\' ORDER BY "visits" DESC, "id"').split()
found, after, sizes = [], "", set()
while after is not None and len(found) <= len(in_order):
    status, page = call("GET", FREQUENT + "?least=1" + (f"&after={after}" if after else ""))
    assert status == 200, (status, page)
    found += [p["id"] for p in page["items"]]
    after = page["next"]
    sizes.add(len(page["items"]))
check("a query in pages gives every answer once, in order", len(found) > 20 and found == in_order,
      (len(found), len(in_order)))
check("in pages of three", max(sizes) == 3, sizes)
status, page = call("GET", FREQUENT + "?least=1")
# The last object of a page goes away: the next page starts where it was.
gone = page["items"][-1]["id"]
if gone != other:
    sql(f"DELETE FROM \"patient\" WHERE \"id\" = '{gone}'")
rest = call("GET", FREQUENT + f"?least=1&after={page['next']}")[1]
check("a page goes on after an object that is gone", [p["id"] for p in rest["items"]] == in_order[3:6], rest)
check("the place of no page is refused", call("GET", FREQUENT + "?least=1&after=x")[0] == 400)

# A failure the database explains with the row.
sql('ALTER TABLE "patient" ADD CONSTRAINT "never" CHECK ("visits" < 7)')
status, answer = call("PATCH", f"/api/patients/{other}", {"visits": 9})
check("an internal error tells the client nothing", status == 500 and PERSON not in json.dumps(answer),
      (status, answer))
logs = subprocess.run(COMPOSE + ["logs", "--no-color", "clinic"], check=True,
                      capture_output=True, text=True).stdout
check("the log names the constraint", "23514" in logs and "never" in logs, logs[-2000:])
marked = [CODE, PHRASE, PERSON, "Byron Surname", "1990-02-03", "wrong horse", "a new code 11", "argon2"]
check("the log holds no marked value", not any(x in logs for x in marked),
      [x for x in marked if x in logs])

if failures:
    sys.exit(f"{len(failures)} checks failed")
