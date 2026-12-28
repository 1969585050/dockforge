// 只打包 DockForge 配置和脚本常用的语法，其他文件仍可按纯文本对比。
export const bundledLanguages = {
  yaml: () => import("@shikijs/langs/yaml"),
  dockerfile: () => import("@shikijs/langs/dockerfile"),
  dotenv: () => import("@shikijs/langs/dotenv"),
  ini: () => import("@shikijs/langs/ini"),
  json: () => import("@shikijs/langs/json"),
  toml: () => import("@shikijs/langs/toml"),
  nginx: () => import("@shikijs/langs/nginx"),
  shellscript: () => import("@shikijs/langs/shellscript"),
  powershell: () => import("@shikijs/langs/powershell"),
  markdown: () => import("@shikijs/langs/markdown"),
  sql: () => import("@shikijs/langs/sql"),
  rust: () => import("@shikijs/langs/rust"),
};
