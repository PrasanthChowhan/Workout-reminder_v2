import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

const devPort = Number(process.env.KODON_DEV_PORT) || 1420;

// https://vitejs.dev/config/
export default defineConfig({
  plugins: [react()],

  test: {
    projects: [
      {
        extends: true,
        test: {
          name: "unit",
          environment: "node",
          include: [
            "src/utils/time.test.js",
            "src/utils/track.test.js",
            "src/utils/youtube.test.js",
            "src/utils/bridge-boundary.test.js",
          ],
        },
      },
      {
        extends: true,
        test: {
          name: "dom",
          environment: "jsdom",
          setupFiles: ["./vitest.setup.js"],
          include: ["src/**/*.test.{js,jsx}"],
          exclude: [
            "src/utils/time.test.js",
            "src/utils/track.test.js",
            "src/utils/youtube.test.js",
            "src/utils/bridge-boundary.test.js",
          ],
        },
      },
    ],
  },

  // Vite options tailored for Tauri development
  clearScreen: false,
  server: {
    port: devPort,
    strictPort: true,
    host: true, // Listen on all local interfaces
    hmr: {
      protocol: "ws",
      host: "localhost",
      port: devPort,
    },
    watch: {
      // Tell Vite to ignore watching src-tauri
      ignored: ["**/src-tauri/**"],
    },
  },
});
