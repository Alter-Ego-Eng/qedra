"""Uses of the generated types of Contacts and Parcels that a type checker
accepts: `check_uses.py` runs mypy on this file and expects nothing."""

from __future__ import annotations

import logging

from contacts_types import Contact, EmailAddress, Personal, decode, encode
from parcels_types import Box, Millimetres, Parcel, Speed, Tube, Wrapping


def recipient(contact: Contact) -> EmailAddress:
    return contact.email.reveal()


def widest(wrapping: Wrapping) -> Millimetres:
    match wrapping:
        case Box():
            return wrapping.width
        case Tube():
            return wrapping.diameter


def days(speed: Speed) -> int:
    match speed:
        case Speed.Slow:
            return 9
        case Speed.None_:
            return 30
        case Speed.Fast:
            return 1


def again(contact: Contact) -> Contact:
    logging.info("read %s", contact.id)
    return decode(Contact, encode(contact))


def is_box(parcel: Parcel) -> bool:
    return isinstance(parcel.wrapping, Box) and parcel.wrapping.width > 10


def known(contact: Contact, email: Personal[EmailAddress]) -> bool:
    return contact.email == email
