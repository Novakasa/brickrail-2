import { defineConfig } from "vite";

export default defineConfig({
  // Relative asset URLs, so the build runs from any path, such as a GitHub Pages project site.
  base: "./",
  // Top-level await, for loading the wasm module before anything runs.
  build: { target: "es2022" },
});
