# @qedra/core

[qed](https://github.com/Alter-Ego-Eng/qedra) as a library for Node.js, in TypeScript:
models in controlled language as named texts, checked by a Lean gate, changed by
patches, and code generated from them. The gate is inside the package.

```typescript
import { Workspace } from "@qedra/core";

const workspace = new Workspace({ "box.tuml": "Model Box, version 1.\n" });
const checked = await workspace.check("box.tuml");
console.log(checked.verdict); // Passes
```

The guide: [qed as a library](https://alter-ego-eng.github.io/qedra/guide/library.html).
Generated from `model/self/library.tuml`, types included; `native/src/runtime.rs`,
`src/runtime.ts` and `src/index.ts` are the hand-written part.
