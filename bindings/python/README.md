# qedra

[qed](https://github.com/Alter-Ego-Eng/qedra) as a Python library: models in
controlled language as named texts, checked by a Lean gate, changed by
patches, and code generated from them. The gate is inside the wheel.

```python
import qedra

workspace = qedra.Workspace({"box.tuml": "Model Box, version 1.\n"})
assert workspace.check("box.tuml").verdict is qedra.Verdict.Passes
```

The guide: [qed as a library](https://alter-ego-eng.github.io/qedra/guide/library.html).
Generated from `model/self/library.tuml`, types included; `src/runtime.rs` and
`python/qedra/_documents.py` are the hand-written part.
