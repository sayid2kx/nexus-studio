import { defineConfig, globalIgnores } from "eslint/config";
import nextVitals from "eslint-config-next/core-web-vitals";
import nextTs from "eslint-config-next/typescript";

const eslintConfig = defineConfig([
  ...nextVitals,
  ...nextTs,
  // Override default ignores of eslint-config-next.
  globalIgnores([
    // Default ignores of eslint-config-next:
    ".next/**",
    "out/**",
    "build/**",
    "next-env.d.ts",
    // Browser-automation harnesses (Playwright) are scripts, not app code:
    // they bridge `any` across the page.evaluate boundary on purpose.
    // Unit tests (*.test.ts) stay linted.
    "test/**/*.ts",
    "!test/**/*.test.ts",
  ]),
]);

export default eslintConfig;
