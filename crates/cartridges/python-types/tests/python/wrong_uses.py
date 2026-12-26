"""Wrong uses of the generated types of Contacts and Parcels. A line that ends in
`# mypy: CODE` must be an error of that code, and no other line one
(`check_uses.py`)."""

from __future__ import annotations

import logging
from decimal import Decimal

from contacts_types import (
    Contact,
    ContactId,
    CountryCode,
    EmailAddress,
    PersonName,
    TaxCode,
    decode,
)
from parcels_types import (
    Box,
    DepotId,
    Label,
    MetresWith2Decimals,
    Millimetres,
    Parcel,
    Speed,
    Wrapping,
)


def by_code(code: TaxCode) -> None: ...


def send(address: str) -> None: ...


def look(contact: Contact, parcel: Parcel, email: EmailAddress) -> None:
    # One kind of text where another is asked.
    by_code(email)  # mypy: arg-type
    by_code("RSSMRA80A01H501U")  # mypy: arg-type
    # Personal data where a text is asked.
    send(contact.email)  # mypy: arg-type
    line: str = contact.name  # mypy: assignment
    line = "to " + contact.email  # mypy: operator
    line = ", ".join([contact.email])  # mypy: list-item
    contact.email.lower()  # mypy: attr-defined
    logging.getLogger(contact.name)  # mypy: arg-type
    # A value that may be absent.
    contact.phone.reveal()  # mypy: union-attr
    # The identifier of another class.
    owner: DepotId = contact.id  # mypy: assignment
    # An object is never changed.
    contact.country = CountryCode("IT")  # mypy: misc
    # A name the model does not have.
    _ = parcel.colour  # mypy: attr-defined
    _ = Speed.Quick  # mypy: attr-defined
    _ = line, owner


def widest(wrapping: Wrapping) -> Millimetres:  # mypy: return
    # The kind Tube is missing.
    match wrapping:
        case Box():
            return wrapping.width


def days(speed: Speed) -> int:  # mypy: return
    # Speed.None_ is missing.
    match speed:
        case Speed.Slow:
            return 9
        case Speed.Fast:
            return 1


def make() -> None:
    # A unit for another, and a number without a unit.
    Box(width=MetresWith2Decimals(3))  # mypy: arg-type
    Box(width=300)  # mypy: arg-type
    # A value of the class left out, and one it does not have.
    Box()  # mypy: call-arg
    Box(width=Millimetres(3), height=3)  # mypy: call-arg
    # A name that is not marked as personal, and a list that is no tuple.
    Label(code="AA123456789AA", lines=())  # mypy: arg-type
    decode(Contact, 3)  # mypy: call-overload
    price: Decimal = 1.5  # mypy: assignment
    name: PersonName = ContactId("7")  # mypy: assignment
    _ = price, name


# What a type checker does not see: these lines are no error, for a logger and an
# f-string take any object. There the value is protected when it is printed: it
# shows as `[personal data]`.
def unseen(contact: Contact) -> None:
    logging.info(contact.email)
    logging.info("wrote to %s", contact.email)
    print(f"wrote to {contact.email}")
    # Nor these, once revealed: nothing protects a text.
    logging.info("wrote to %s", contact.email.reveal())
