import { defineConfig } from "vite";

// Tauri expects a fixed dev-server port and must not clear the console.
export default defineConfig({
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: "127.0.0.1",
    watch: {
      ignored: [
        "**/src-tauri/**",
        "**/*.tmpdir/**",
        "**/.~*",
      ],
    },
  },
  envPrefix: ["VITE_", "TAURI_ENV_"],
  build: {
    target: "chrome120",
    minify: "esbuild",
    sourcemap: false,
    emptyOutDir: true,
  },
});
