import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react()],
  clearScreen: false, // keeps cargo's output in view
  server: {
    port: 5190,
    strictPort: true,
    watch: { ignored: ["**/target/**"] },
    proxy: { "/api/": "http://127.0.0.1:5191" },
  },
  build: { target: ["safari17", "chrome120"], chunkSizeWarningLimit: 700 },
});
