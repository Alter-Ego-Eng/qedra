"""The generated types of Contacts and Parcels while a program runs: what an object
refuses when it is made, what personal data shows, JSON both ways; and pydantic,
which reads the types as they are, when it is installed."""

from __future__ import annotations

import copy
import datetime as dt
import json
import logging
import pickle
from collections.abc import Callable
from decimal import Decimal
from io import StringIO
from typing import Any

import contacts_types as c
import parcels_types as p

SECRET = "ada@example.org"
UTC = dt.timezone.utc


def refused(make: Callable[[], object], *words: str) -> str:
    try:
        make()
    except ValueError as e:
        text = f"{e!r} {e}"
        for word in words:
            assert word in text, (word, text)
        assert SECRET not in text, text
        assert e.__context__ is None or SECRET not in repr(e.__context__), text
        return text
    raise AssertionError(f"accepted, not refused for {words}")


def contact(**values: Any) -> c.Contact:
    given: dict[str, Any] = {
        "id": c.ContactId("7"),
        "name": c.Personal(c.PersonName("Ada")),
        "email": c.Personal(c.EmailAddress(SECRET)),
        "country": c.CountryCode("IT"),
        "employer": "Analytical Engines",
        "notes": c.LongText(""),
    }
    return c.Contact(**{**given, **values})


def parcel(**values: Any) -> p.Parcel:
    label = p.Label(code=p.TrackingCode("AA123456789IT"), lines=(p.Personal("Ada"),))
    given: dict[str, Any] = {
        "id": p.ParcelId("1"),
        "wrapping": p.Box(width=p.Millimetres(300)),
        "label": label,
        "sent": dt.datetime(2026, 12, 24, 9, 30, tzinfo=UTC),
        "booked": dt.date(2026, 12, 23),
        "depot_id": p.DepotId("d1"),
    }
    return p.Parcel(**{**given, **values})


def values() -> None:
    contact()
    refused(lambda: contact(country="Italy"), "Contact.country", "at most 2")
    refused(lambda: contact(country="it"), "must be written as CountryCode")
    refused(lambda: contact(name=SECRET), "personal data", "Personal(...)")
    refused(lambda: contact(name=c.Personal(3)), "must be a text")
    bad = c.Personal(c.EmailAddress(SECRET + " "))
    refused(lambda: contact(email=bad), "written as EmailAddress")
    refused(lambda: contact(life="Active"), "must be a ContactLife")
    # Every value at fault is named at once.
    text = refused(lambda: contact(country="Italy", employer=3))
    assert "Contact.country" in text and "Contact.employer" in text

    made = parcel()
    assert made.price == Decimal("1.5") and made.class_ is p.Speed.Slow
    refused(lambda: p.Box(width=p.Millimetres(0)), "Box.width must be at least 1")
    refused(lambda: p.Box(width=True), "must be a whole number")
    refused(lambda: parcel(price=1.5), "Parcel.price must be a Decimal")
    refused(lambda: parcel(price=Decimal("NaN")), "finite")
    refused(lambda: parcel(discount=Decimal(0)), "greater than 0")
    refused(lambda: parcel(weights=[1]), "Parcel.weights must be a tuple")
    refused(lambda: parcel(weights=(1,) * 6), "at most 5 values")
    refused(lambda: parcel(weights=(1, 0)), "Parcel.weights[1] must be at least 1")
    refused(lambda: parcel(sent=dt.datetime(2026, 1, 1)), "UTC")
    refused(lambda: parcel(booked=made.sent), "Parcel.booked must be a date")
    refused(lambda: parcel(wrapping=made.label), "one of the classes Box, Tube")
    refused(lambda: p.Label(code=made.label.code, lines=()), "at least 1 values")


def rules() -> None:
    dear = Decimal(501)
    refused(lambda: parcel(value=dear), "Parcel.insuredWhenValuable")
    parcel(value=dear, insured=True)
    # Exact: rounded to 28 digits, the product would be 1000.
    price = Decimal("1000." + "0" * 40 + "1")
    refused(lambda: parcel(price=price), "Parcel.discountedPrice")
    refused(lambda: parcel(due=dt.date(2026, 12, 23)), "Parcel.dueAfterBooked")
    parcel(due=dt.date(2026, 12, 24))
    refused(lambda: parcel(weights=(1, 30000)), "Parcel.nothingTooHeavy")
    refused(lambda: parcel(contact=p.Personal("nobody")), "Parcel.namedContact")
    refused(lambda: parcel(depot_id=None), "exactly one: depot_id or van_id")
    refused(lambda: parcel(van_id=p.VanId("v")), "exactly one")
    # What is not checked is said, with the reason: never left to be found out.
    assert p.UNCHECKED_RULES == {
        "Parcel.aFullDepotName": "reads other objects",
        "Parcel.returnedAfterBooked": "reads a value that may be absent",
    }
    for rule in p.UNCHECKED_RULES:
        assert rule in " ".join((p.Parcel.__doc__ or "").split()), rule
    parcel(due=dt.date(2026, 12, 24), returned=dt.date(2026, 1, 1))


def protected() -> None:
    made = contact()
    log = StringIO()
    logger = logging.getLogger("types")
    logger.addHandler(logging.StreamHandler(log))
    logger.warning(made.email)
    logger.warning("wrote to %s, %r", made.email, made)
    shown = [
        log.getvalue(),
        f"{made.email} {made.email:>40} {made.email!r}",
        str(made),
        repr(made),
        repr([made.email]),
        format(made.email, "s"),
        repr(copy.deepcopy(made)),
    ]
    assert all(SECRET not in s for s in shown), shown
    try:
        json.dumps({"email": made.email})
        raise AssertionError("personal data in JSON unasked")
    except TypeError as e:
        assert SECRET not in str(e)
    assert made.email.reveal() == SECRET
    assert made == contact() and hash(made) == hash(contact())
    assert pickle.loads(pickle.dumps(made)) == made


def in_json() -> None:
    made = contact(phone=c.Personal(c.PhoneNumber("+390212345678")))
    data = json.loads(c.encode(made))
    # The shape rust-axum answers with: snake case, the id, the state, null.
    assert list(data) == [
        "id",
        "name",
        "email",
        "office_email",
        "phone",
        "tax_code",
        "site",
        "country",
        "employer",
        "notes",
        "life",
    ]
    assert data["email"] == SECRET and data["site"] is None
    assert data["life"] == "Active"
    assert c.decode(c.Contact, c.encode(made)) == made

    sent = dt.datetime(2026, 12, 24, 9, 30, 0, 120000, tzinfo=UTC)
    sent_parcel = parcel(
        sent=sent,
        wrapping=p.Tube(diameter=p.Millimetres(50)),
        class_=p.Speed.None_,
        import_=True,
    )
    data = json.loads(p.encode(sent_parcel))
    assert data["wrapping"] == {"kind": "Tube", "diameter": 50}
    assert data["class"] == "None" and data["import"] is True
    assert data["price"] == "1.5" and data["sent"] == "2026-12-24T09:30:00.12Z"
    assert data["booked"] == "2026-12-23"
    assert p.decode(p.Parcel, p.encode(sent_parcel)) == sent_parcel
    tube = p.decode(p.Wrapping, b'{"kind": "Tube", "diameter": 50}')
    assert tube == sent_parcel.wrapping

    def read(**changed: Any) -> Callable[[], object]:
        return lambda: c.decode(c.Contact, json.dumps({**contact_data, **changed}))

    contact_data = json.loads(c.encode(made))
    read()()
    refused(read(country=SECRET), "Contact.country")
    refused(read(email=3), "Contact.email: expected a text")
    refused(read(**{SECRET: 1}), "has a key that is none of id, name")
    refused(read(life=SECRET), "expected one of Active, Closed")
    refused(lambda: c.decode(c.Contact, "{}"), "has no id")
    refused(lambda: c.decode(c.Contact, f'"{SECRET}'), "not JSON")
    refused(lambda: c.decode(c.Contact, f'{{"a": "{SECRET}", "a": 1}}'), "twice")
    # Too deep for some versions of Python; others read to its end, and find no JSON.
    refused(lambda: c.decode(c.Contact, "[" * 100_000), "the text is ")
    refused(lambda: c.decode(c.Contact, '{"id": NaN}'), "finite")
    refused(lambda: p.decode(p.Wrapping, '{"kind": "Bag"}'), "among Box, Tube")
    data["sent"] = "2026-12-24T09:30:00.1234567Z"
    refused(lambda: p.from_data(p.Parcel, data), "to the microsecond")
    data["sent"] = "2026-13-24T09:30:00Z"
    refused(lambda: p.from_data(p.Parcel, data), "a moment in UTC")


def with_pydantic() -> None:
    try:
        from pydantic import BaseModel, ConfigDict, TypeAdapter, ValidationError
    except ImportError:
        print("skipped: pydantic is not installed")
        return

    def told(call: Callable[[], object], *words: str) -> str:
        try:
            call()
        except ValidationError as e:
            assert all(w in str(e) for w in words), str(e)
            return str(e)
        raise AssertionError(f"pydantic accepts {words}")

    contacts = TypeAdapter(c.Contact)

    class Quiet(BaseModel):
        model_config = ConfigDict(hide_input_in_errors=True)
        contact: c.Contact

    # An error of pydantic repeats what it was given, unless a model that holds
    # the object says otherwise.
    wrong = {"email": SECRET}
    assert SECRET in told(lambda: contacts.validate_python(wrong), "name")
    assert SECRET not in told(lambda: Quiet.model_validate({"contact": wrong}), "name")

    made = contact()
    text = c.encode(made)
    assert contacts.validate_json(text) == made
    assert contacts.validate_python(made) == made
    assert json.loads(contacts.dump_json(made)) == json.loads(text)
    schema = contacts.json_schema()
    assert schema["additionalProperties"] is False
    assert schema["properties"]["country"]["maxLength"] == 2

    data = json.loads(text)
    told(lambda: contacts.validate_python({**data, "email": SECRET + " "}), "email")
    told(lambda: contacts.validate_python({**data, "country": SECRET}), "country")
    told(lambda: contacts.validate_python({**data, "nickname": SECRET}), "nickname")

    parcels = TypeAdapter(p.Parcel)
    sent = parcel(due=dt.date(2026, 12, 24), class_=p.Speed.None_)
    assert parcels.validate_json(p.encode(sent)) == sent
    assert json.loads(parcels.dump_json(sent))["class"] == "None"
    data = json.loads(p.encode(sent))
    told(lambda: parcels.validate_python({**data, "due": "2026-01-01"}), "dueAfter")
    told(lambda: parcels.validate_python({**data, "price": "-1"}), "price")
    print("pydantic reads the types as they are")


values()
rules()
protected()
in_json()
with_pydantic()
print("the generated types hold what the models say")
