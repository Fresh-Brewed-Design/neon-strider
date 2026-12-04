import js from "@eslint/js";
import globals from "globals";
import reactHooks from "eslint-plugin-react-hooks";
import reactRefresh from "eslint-plugin-react-refresh";
import tseslint from "typescript-eslint";

/** Class-string patterns the layout rules ban, each with what to do instead. */
const LAYOUT_CLASSES = [
  [String.raw`@(?:max|min)-\[`, "a container-query width threshold: wrap intrinsically (lineup, side row, auto-fit grid)"],
  // Shadows, radii, borders, rings and blurs are drawn shapes: px is theirs.
  [
    String.raw`(?<!(?:shadow|rounded|border|ring|outline|blur)-(?:[a-z]+-)?)\[[^\]\s]*\dpx[^\]\s]*\]`,
    "an arbitrary px value: use the rem scale (text-2xs is the 11 px floor), em or ch, or let content size the box",
  ],
  [String.raw`(?:^|[\s:])-m[xytrblse]?-`, "a negative margin: put the sibling on the shared grid line"],
  [String.raw`(?:^|\s)![a-z]|[a-z\])]!(?:\s|$)`, "the ! modifier: add a variant to the component"],
  [String.raw`\[&[>_ ]`, "a child override: style the child itself or add a variant"],
];
const LAYOUT_CLASS_RULES = LAYOUT_CLASSES.flatMap(([pattern, why]) => [
  { selector: `Literal[value=/${pattern}/]`, message: `Class string has ${why}.` },
  { selector: `TemplateElement[value.raw=/${pattern}/]`, message: `Class string has ${why}.` },
]);
/** Files not yet moved to the structural layout rules; remove a file once it is clean. */
const LAYOUT_LEGACY = [];

export default tseslint.config(
  { ignores: ["dist", "src-tauri/target", ".claude", "android"] },
  {
    extends: [js.configs.recommended, ...tseslint.configs.recommended],
    files: ["**/*.{ts,tsx}"],
    languageOptions: {
      ecmaVersion: 2020,
      globals: globals.browser,
    },
    plugins: {
      "react-hooks": reactHooks,
      "react-refresh": reactRefresh,
    },
    rules: {
      ...reactHooks.configs.recommended.rules,
      "react-refresh/only-export-components": ["warn", { allowConstantExport: true }],
      "@typescript-eslint/no-explicit-any": "error",
      "@typescript-eslint/no-unused-vars": ["error", { argsIgnorePattern: "^_" }],
      // Native dialogs are unthemed OS boxes: confirm through the store's `confirm`
      // (ConfirmDialog) and show results under the control with <ActionStatus>.
      "no-alert": "error",
      "no-restricted-globals": [
        "error",
        ...["alert", "confirm", "prompt"].map((name) => ({
          name,
          message: "Use the store's `confirm` (ConfirmDialog) or <ActionStatus>, not a native dialog.",
        })),
      ],
    },
  },
  {
    // Layout is structural (CLAUDE.md, Conventions): a class string never switches layout at a
    // measured width, sizes in px, nudges with a negative margin, forces with `!` or reaches into
    // children. Use the lineup and side row (src/dashboard/lineup.tsx) or a component variant.
    files: ["src/**/*.{ts,tsx}"],
    ignores: ["src/**/*.test.{ts,tsx}", "src/dev/**", ...LAYOUT_LEGACY],
    rules: {
      "no-restricted-syntax": ["error", ...LAYOUT_CLASS_RULES],
    },
  },
);
