import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";
import { isSurface } from "./src/routes";

const target = process.env.AXL_URL ?? "http://127.0.0.1:8080";
const vite = /^\/(@|src\/|node_modules\/|index\.html)/;

// Same origin for browser and AXL, so the session cookie stays HttpOnly.
// `/_axl/*` is data; other paths are pages of this host or AXL routes (login).
export default defineConfig({
  plugins: [react()],
  server: {
    host: "127.0.0.1",
    port: 5173,
    strictPort: true,
    proxy: {
      "/_axl": { target, rewrite: (path) => path.replace(/^\/_axl/, "") },
      "/": {
        target,
        bypass(request) {
          const path = (request.url ?? "/").split("?")[0];
          if (vite.test(path)) return request.url;
          if (path === "/" || isSurface(path)) return "/index.html";
        },
      },
    },
  },
});
