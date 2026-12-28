# Edits of a building in its own IFC file, for Python

```python
import qedra_ifc

with open("house.ifc", "rb") as f:
    data = f.read()

for fill in qedra_ifc.look(data)["fills"]:
    print(fill["globalId"], fill["kind"], fill.get("width"), fill.get("height"))

try:
    done = qedra_ifc.edit(data, [{"Widen": {"element": "2TnxZ…", "byMm": 300}}])
except qedra_ifc.Refused as e:
    print(e.reasons)
else:
    done.data      # the new file, bytes
    done.report    # what was changed, added, and is no longer certain
```

The edits, the report and what is refused: [the guide](https://alter-ego-eng.github.io/qedra/guide/ifc.html).

*buildingSMART* and *IFC* are trademarks of buildingSMART International, which has no part in this package.
