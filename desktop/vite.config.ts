import { defineConfig } from "vite";

export default defineConfig({
  build: {
    target: ["safari15", "chrome105"],
    cssTarget: ["safari15", "chrome105"],
  },
});
