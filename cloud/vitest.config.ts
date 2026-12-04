import { fileURLToPath } from "node:url";
import { defineConfig } from "vitest/config";

// The Firestore rules tests. They need the Firestore emulator (Java), so the main
// `npx vitest run` leaves them out; `npm run test:rules` starts the emulator and runs them.
export default defineConfig({
  root: fileURLToPath(new URL(".", import.meta.url)),
  test: {
    environment: "node",
    include: ["test/**/*.test.ts"],
    // One emulator, one rules file: the files share it, so run them one at a time.
    fileParallelism: false,
    testTimeout: 30_000,
    hookTimeout: 60_000,
  },
});
