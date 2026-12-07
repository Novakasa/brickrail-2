import { defineConfig } from "vite";

export default defineConfig({
  // Top-level await, for loading the wasm module before anything runs.
  build: { target: "es2022" },
});
