// GitDiff 使用固定配色。Shiki 按主题描述加载，Highlights 按名称加载。
const theme = "github-dark-dimmed";

export const themes = {
  getTheme(name: string) {
    if (name === theme) return { load: () => import("@shikijs/themes/github-dark-dimmed") };
  },
  [theme]: () => import("@pierre/highlights/themes/github-dark-dimmed"),
};
