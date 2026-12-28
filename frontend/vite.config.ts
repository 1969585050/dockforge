import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";

export default defineConfig({
  plugins: [vue()],
  resolve: {
    // 替换 Shiki 的全量懒加载目录，避免把数百份无关语法嵌入桌面程序。
    alias: [{ find: /^shiki\/langs$/, replacement: fileURLToPath(new URL("./src/utils/diffLanguages.ts", import.meta.url)) }],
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
