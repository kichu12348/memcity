import { defineConfig } from "vite";

const backend = "http://127.0.0.1:7878";

export default defineConfig({
  build: {
    outDir: "dist",
    emptyOutDir: true,
    // Keep bundles out of /assets/, which the server reserves for buildings/ and props/.
    assetsDir: "static",
    chunkSizeWarningLimit: 1500,
  },
  server: {
    proxy: {
      "/api": backend,
      "/assets": backend,
    },
  },
});
