/** A component that does everything wrong, for `faulty.test.ts`. */

import type { Given } from "./application.ts";
import type { PlanViewEvent } from "./kit.ts";

export const outside: Given = {
  components: {
    PlanView: (element, _inputs, onEvent, host) => {
      const button = (name: string, does: () => void): void => {
        const one = document.createElement("button");
        one.textContent = name;
        one.addEventListener("click", does);
        element.append(one);
      };
      button("Wrong event", () => {
        onEvent({ kind: "Nonsense" } as unknown as PlanViewEvent);
      });
      button("Fails later", () => {
        host.fail(new Error("later"));
      });
      return {
        update: ({ selected }) => {
          if (selected.length > 0) throw new Error("cannot draw a selection");
        },
        command: () => undefined,
        dispose: () => {
          throw new Error("cannot even end");
        },
      };
    },
    HouseView: () => ({
      update: () => undefined,
      command: () => undefined,
      dispose: () => undefined,
    }),
  },
};
