/** The rules of the generated page and of the team's files, with their types. */

import hooks from "eslint-plugin-react-hooks";
import { defineConfig } from "eslint/config";
import tseslint from "typescript-eslint";

export default defineConfig({
  // The types of the data are checked by scripts/check-typescript-types.sh.
  files: ["generated/**/src/{*,runtime/*}.{ts,tsx}", "model/**/*.ts"],
  extends: [tseslint.configs.strictTypeChecked],
  plugins: { "react-hooks": hooks },
  languageOptions: {
    parserOptions: {
      project: "generated/web/house_planner/web-app/tsconfig.json",
    },
  },
  linterOptions: { reportUnusedDisableDirectives: "error" },
  rules: {
    "react-hooks/rules-of-hooks": "error",
    "react-hooks/exhaustive-deps": "error",
    // Which values are shown is said by their schemas, not by their types.
    "@typescript-eslint/no-base-to-string": "off",
    // A number in a text is what it looks like.
    "@typescript-eslint/restrict-template-expressions": [
      "error",
      { allowNumber: true },
    ],
  },
});
