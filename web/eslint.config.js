import js from "@eslint/js";
import { defineConfig, globalIgnores } from "eslint/config";
import reactHooks from "eslint-plugin-react-hooks";
import tseslint from "typescript-eslint";

export default defineConfig(globalIgnores(["dist", "dev"]), {
  files: ["**/*.{ts,tsx}"],
  extends: [js.configs.recommended, tseslint.configs.recommended, reactHooks.configs.flat.recommended],
  // Destructuring a field away (`const { id: _, ...rest }`) is how it is left out.
  rules: { "@typescript-eslint/no-unused-vars": ["error", { ignoreRestSiblings: true }] },
});
