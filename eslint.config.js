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
const LAYOUT_LEGACY = [
  "src/components/ActionStatus.tsx",
  "src/dashboard/DashboardApp.tsx",
  "src/dashboard/StatusPill.tsx",
  "src/dashboard/guided/GuidedPinMarker.tsx",
  "src/dashboard/history/ProgramTag.tsx",
  "src/dashboard/history/SessionRow.tsx",
  "src/dashboard/history/Summary.tsx",
  "src/dashboard/history/TcxModal.tsx",
  "src/dashboard/link/BleDiscoveryModal.tsx",
  "src/dashboard/link/LinkControl.tsx",
  "src/dashboard/live/Axis.tsx",
  "src/dashboard/live/LiveStats.tsx",
  "src/dashboard/live/PinToggle.tsx",
  "src/dashboard/live/StepMap.tsx",
  "src/dashboard/live/StylizedSlider.tsx",
  "src/dashboard/live/TargetReadout.tsx",
  "src/dashboard/live/Transport.tsx",
  "src/dashboard/live/WalkReadout.tsx",
  "src/dashboard/live/ZoneReadout.tsx",
  "src/dashboard/pages/HistoryPage.tsx",
  "src/dashboard/pages/HudPage.tsx",
  "src/dashboard/pages/LivePage.tsx",
  "src/dashboard/pages/SystemPage.tsx",
  "src/dashboard/programs/ActiveProgramCard.tsx",
  "src/dashboard/programs/FitToDeck.tsx",
  "src/dashboard/programs/ProgramEditor.tsx",
  "src/dashboard/programs/ProgramRow.tsx",
  "src/dashboard/system/CommandCycler.tsx",
  "src/dashboard/system/DeckProfile.tsx",
  "src/dashboard/system/DeskSection.tsx",
  "src/dashboard/system/FootfallSetting.tsx",
  "src/dashboard/system/MaintenanceBanner.tsx",
  "src/dashboard/system/MaintenanceSection.tsx",
  "src/dashboard/system/PermissionsSection.tsx",
  "src/dashboard/system/ShortcutsSection.tsx",
  "src/dashboard/system/TrafficRecorder.tsx",
  "src/dashboard/system/TreadmillSection.tsx",
  "src/dashboard/system/TypingSpeedTable.tsx",
  "src/dashboard/system/calibration/CalibrateOffer.tsx",
  "src/dashboard/system/calibration/GuidePanel.tsx",
  "src/dashboard/system/calibration/GuidedCalibration.tsx",
  "src/dashboard/system/calibration/StepPanel.tsx",
  "src/dashboard/system/fields.tsx",
  "src/dashboard/system/strava/Sync.tsx",
  "src/dashboard/system/strava/TemplateEditor.tsx",
  "src/dashboard/system/updates/Markdown.tsx",
  "src/dashboard/ui.tsx",
];

export default tseslint.config(
  { ignores: ["dist", "src-tauri/target", ".claude"] },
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
