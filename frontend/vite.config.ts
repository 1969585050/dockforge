import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";

export default defineConfig({
  plugins: [vue()],
  resolve: {
    // Tauri 会嵌入每个懒加载文件，只保留差异视图实际用到的语法和主题。
    alias: [
      {
        find: /^shiki\/langs$/,
        replacement: fileURLToPath(new URL("./src/utils/diffLanguages.ts", import.meta.url)),
      },
      {
        find: /^@pierre\/(theming\/themes|highlights\/themes\/loader)$/,
        replacement: fileURLToPath(new URL("./src/utils/diffThemes.ts", import.meta.url)),
      },
    ],
  },
  clearScreen: false,
  server: {
    port: 15173,
    strictPort: true,
  },
  envPrefix: ["VITE_", "TAURI_"],
  build: {
    target: "es2022",
    outDir: "dist",
    emptyOutDir: true,
  },
});
