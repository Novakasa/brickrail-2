import { defineConfig, type Plugin } from "vite";

/**
 * The page asks whoever served it for a daemon's socket, and hosts its own
 * session when that fails. The dev server leaves a socket it does not know
 * open without an answer, so the page would wait for good: refuse it.
 */
const refuseDaemonSocket: Plugin = {
  name: "refuse-daemon-socket",
  configureServer(server) {
    server.httpServer?.on("upgrade", (request, socket) => {
      if (request.url === "/socket") socket.destroy();
    });
  },
};

export default defineConfig({
  // Relative asset URLs, so the build runs from any path, such as a GitHub Pages project site.
  base: "./",
  // Top-level await, for loading the wasm module before anything runs.
  build: { target: "es2022" },
  plugins: [refuseDaemonSocket],
});
