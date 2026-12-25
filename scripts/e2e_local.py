"""Checks of the generated shop service through its HTTP API.

Every expectation comes from the model (model/domain/shop.tuml) and the
`local` profile: authentication, rules, the order life cycle and references.
"""

import json
import sys
import time
import urllib.error
import urllib.request

BASE = "http://127.0.0.1:8080"
TOKEN = open(sys.argv[1]).read().strip()
AFTER_RESTART = "--after-restart" in sys.argv
failures = []


def call(method, path, body=None, token=TOKEN):
    data = None if body is None else json.dumps(body).encode()
    request = urllib.request.Request(BASE + path, data=data, method=method)
    if data is not None:
        request.add_header("Content-Type", "application/json")
    if token is not None:
        request.add_header("Authorization", "Bearer " + token)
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
        failures.append(what)
        print("     ", detail)


def wait_until_healthy():
    deadline = time.time() + 180
    while time.time() < deadline:
        try:
            status, body = call("GET", "/health", token=None)
            if status == 200:
                return body
        except (urllib.error.URLError, ConnectionError, OSError):
            pass
        time.sleep(1)
    sys.exit("the service did not become healthy")


body = wait_until_healthy()
check("health answers without a token", body == {"status": "ok"}, body)

if AFTER_RESTART:
    status, orders = call("GET", "/api/orders")
    check("orders survive a restart", status == 200 and len(orders["items"]) == 1, orders)
    if failures:
        sys.exit(1)
    sys.exit(0)

status, _ = call("GET", "/api/customers", token=None)
check("no token: 401", status == 401, status)
status, _ = call("GET", "/api/customers", token="wrong-token-0123456789")
check("wrong token: 401", status == 401, status)

status, customer = call("POST", "/api/customers", {"name": "Ada", "email": "ada@example.org"})
check("create a customer: 201", status == 201, customer)
cid = customer["id"]

order = {
    "total": "10.00",
    "item_count": 0,
    "paid_amount": "0",
    "currency": "EUR",
    "customer_id": cid,
}
status, o = call("POST", "/api/orders", order)
check("create an order: 201, in its initial state", status == 201 and o["lifecycle"] == "Draft", o)
oid = o["id"]

status, body = call("POST", "/api/orders", dict(order, total="-1"))
check(
    "rule 'non negative total' refuses a negative total: 422",
    status == 422 and body["violations"][0]["element"] == "Order.nonNegativeTotal",
    body,
)
status, body = call("POST", "/api/orders", dict(order, currency="GBP"))
check("an unknown currency is refused: 422", status == 422, body)
status, body = call(
    "POST", "/api/orders", dict(order, customer_id="00000000-0000-4000-8000-000000000000")
)
check("an order of a missing customer is refused: 409", status == 409 and body["error"] == "reference", body)
# A rule reads the customer (step 28d): checked when the order is written
# and again when the customer changes.
# Every rule broken is reported at once.
def broken(body):
    return sorted(v["element"] for v in body.get("violations", []))
status, body = call("POST", "/api/orders", dict(order, total="2000.00"))
check(
    "an order above the customer's credit limit is refused: 422 naming the order's rule and the customer's",
    status == 422 and broken(body) == ["Customer.withinTotalCredit", "Order.withinCredit"],
    body,
)
status, body = call("PATCH", f"/api/customers/{cid}", {"credit_limit": "5.00"})
check(
    "lowering the credit limit below an order's total is refused: 422 naming the order's rule and the customer's",
    status == 422 and broken(body) == ["Customer.withinTotalCredit", "Order.withinCredit"],
    body,
)
status, c = call("GET", f"/api/customers/{cid}")
check("the refused change was not stored", status == 200 and c["credit_limit"] in ("1000", 1000, "1000.0"), c)
# A rule of the customer reads its orders (step 28d): checked when the
# customer changes and when an order is added.
status, body = call("PATCH", f"/api/customers/{cid}", {"order_limit": 0})
check(
    "an order limit below the customer's orders is refused: 422",
    status == 422 and body["violations"][0]["element"] == "Customer.withinOrderLimit",
    body,
)
status, c = call("PATCH", f"/api/customers/{cid}", {"order_limit": 1})
check("an order limit of one, with one order: 200", status == 200 and c["order_limit"] == 1, c)
status, body = call("POST", "/api/orders", order)
check(
    "a second order beyond the limit is refused: 422 naming the customer's rule",
    status == 422 and body["violations"][0]["element"] == "Customer.withinOrderLimit",
    body,
)
status, c = call("PATCH", f"/api/customers/{cid}", {"order_limit": 20})
check("the order limit restored: 200", status == 200 and c["order_limit"] == 20, c)
# A rule of the customer sums the totals of its orders (step 28d): checked
# again when an order is added.
status, body = call("POST", "/api/orders", dict(order, total="995.00"))
check(
    "a second order within the credit limit alone but not with the first: 422 naming the customer's rule",
    status == 422 and broken(body) == ["Customer.withinTotalCredit"],
    body,
)

status, body = call("POST", f"/api/orders/{oid}/place")
check(
    "place needs items: 409 naming the transition",
    status == 409 and body["element"] == "Order.Lifecycle[Draft->Placed on place]",
    body,
)
status, body = call("PATCH", f"/api/orders/{oid}", {"lifecycle": "Paid"})
check("the state cannot be set directly: 422", status == 422, body)
status, o = call("PATCH", f"/api/orders/{oid}", {"item_count": 2})
check("update the item count: 200", status == 200 and o["item_count"] == 2, o)
# The guard reads the customer through the association (step 28d): the
# service loads it before the event.
check("a new customer is not blocked (initial value)", customer["blocked"] is False, customer)
status, c = call("PATCH", f"/api/customers/{cid}", {"blocked": True})
check("block the customer: 200", status == 200 and c["blocked"] is True, c)
status, body = call("POST", f"/api/orders/{oid}/place")
check(
    "a blocked customer's order cannot be placed: 409 naming the transition",
    status == 409 and body["element"] == "Order.Lifecycle[Draft->Placed on place]",
    body,
)
status, found = call("GET", "/api/orders/queries/orders-of-blocked-customers")
check("a finder reads the customer: the blocked customer's order", status == 200 and [x["id"] for x in found] == [oid], found)
status, c = call("PATCH", f"/api/customers/{cid}", {"blocked": False})
check("unblock the customer: 200", status == 200 and c["blocked"] is False, c)
status, found = call("GET", "/api/orders/queries/orders-of-blocked-customers")
check("no order of a blocked customer once unblocked", status == 200 and found == [], found)
status, o = call("POST", f"/api/orders/{oid}/place")
check("place: Placed", status == 200 and o["lifecycle"] == "Placed", o)
status, body = call("POST", f"/api/orders/{oid}/pay", {"amount": "5"})
check("pay a wrong amount: 409", status == 409 and body["error"] == "refused", body)
status, o = call("POST", f"/api/orders/{oid}/pay", {"amount": "10.00"})
check(
    "pay the total: Paid, paid amount set by the effect",
    status == 200 and o["lifecycle"] == "Paid" and o["paid_amount"] == "10.00",
    o,
)
status, body = call("POST", f"/api/orders/{oid}/cancel")
check("cancel a paid order: 409", status == 409 and "cannot happen" in body["message"], body)
status, o = call("POST", f"/api/orders/{oid}/deliver")
check("deliver: Delivered", status == 200 and o["lifecycle"] == "Delivered", o)
status, _ = call("DELETE", f"/api/orders/{oid}")
check("orders are never deleted: 405", status == 405, status)
status, body = call("DELETE", f"/api/customers/{cid}")
check("a customer with orders cannot be deleted: 409", status == 409, body)
status, body = call("GET", "/api/customers/00000000-0000-4000-8000-000000000000")
check("a missing customer: 404", status == 404, body)
status, orders = call("GET", "/api/orders")
check("list the orders", status == 200 and len(orders["items"]) == 1 and orders["next"] is None, orders)

# Queries of the model (step 24): SQL in the service, GET with parameters.
status, found = call("GET", "/api/orders/queries/large-orders?minimum=10")
check("query large orders: the order of 10.00 is at least 10", status == 200 and [x["id"] for x in found] == [oid], found)
status, found = call("GET", "/api/orders/queries/large-orders?minimum=10.01")
check("query large orders: none at least 10.01", status == 200 and found == [], found)
status, found = call("GET", "/api/orders/queries/large-orders")
check("query large orders without its parameter: 400", status == 400, found)
status, found = call("GET", "/api/orders/queries/currencies-in-use")
check("query currencies in use, each once", status == 200 and found == ["EUR"], found)
status, found = call("GET", "/api/orders/queries/currencies-in-use", token="wrong")
check("queries need authentication: 401", status == 401, found)

if failures:
    print(f"{len(failures)} checks failed")
    sys.exit(1)
