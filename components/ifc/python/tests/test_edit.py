import pathlib

import pytest

import qedra_ifc

FLAT = (pathlib.Path(__file__).parents[2] / "tests/files/flat-4.ifc").read_bytes()


def window() -> dict[str, object]:
    return next(f for f in qedra_ifc.look(FLAT)["fills"] if f["name"] == "Window 1")


def test_an_edit_gives_the_file_and_the_report() -> None:
    element = window()["globalId"]
    done = qedra_ifc.edit(FLAT, [{"Widen": {"element": element, "byMm": 300}}])
    assert done.data != FLAT
    assert done.report["format"] == "qedra.ifc.report.v1"
    assert [d["said"] for d in done.report["done"]] == ["the window 'Window 1' (#143) made wider by 300 mm"]
    new = next(f for f in qedra_ifc.look(done.data)["fills"] if f["globalId"] == element)
    assert (new["width"], new["height"]) == (1500.0, 1400.0)
    assert qedra_ifc.edit(FLAT, []).data == FLAT


def test_a_refusal_says_why() -> None:
    with pytest.raises(qedra_ifc.Refused) as e:
        qedra_ifc.edit(FLAT, [{"Widen": {"element": window()["globalId"], "byMm": 9000}}])
    assert len(e.value.reasons) == 1
    assert "beyond its end" in e.value.reasons[0]
    with pytest.raises(qedra_ifc.Refused, match="no IFC file"):
        qedra_ifc.look(b"PK")
    with pytest.raises(qedra_ifc.Refused, match="no kind of Edit"):
        qedra_ifc.edit(FLAT, [{"Demolish": {}}])


def test_a_question_has_its_choices_as_data() -> None:
    door = next(f for f in qedra_ifc.look(FLAT)["fills"] if f["name"] == "Door")
    with pytest.raises(qedra_ifc.Refused) as e:
        qedra_ifc.edit(FLAT, [{"Widen": {"element": door["globalId"], "byMm": 100}}])
    assert e.value.choices == [qedra_ifc.Choice("drawing", ("Stretch", "Leave"))]
    with pytest.raises(qedra_ifc.Refused) as other:
        qedra_ifc.edit(FLAT, [{"Widen": {"element": door["globalId"], "byMm": 0}}])
    assert other.value.choices == []
