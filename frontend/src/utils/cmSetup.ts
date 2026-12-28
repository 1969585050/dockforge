import { HighlightStyle, StreamLanguage, syntaxHighlighting } from "@codemirror/language";
import { yaml } from "@codemirror/lang-yaml";
import { dockerFile } from "@codemirror/legacy-modes/mode/dockerfile";
import { properties } from "@codemirror/legacy-modes/mode/properties";
import type { Extension, Text } from "@codemirror/state";
import { EditorView, GutterMarker, gutter } from "@codemirror/view";
import { tags } from "@lezer/highlight";
import {
  extractGutterActions,
  isComposeFile,
  isDockerfile,
  isEnvFile,
  type GutterAction,
} from "./editorSyntax";

export function languageForFile(fileName: string): Extension {
  const lower = fileName.toLowerCase();
  if (isComposeFile(fileName) || lower.endsWith(".yaml") || lower.endsWith(".yml")) {
    return yaml();
  }
  if (isDockerfile(fileName)) {
    return StreamLanguage.define(dockerFile);
  }
  if (isEnvFile(fileName) || lower.endsWith(".properties") || lower.endsWith(".conf")) {
    return StreamLanguage.define(properties);
  }
  return [];
}

export function languageLabelForFile(fileName: string): string {
  const lower = fileName.toLowerCase();
  if (isComposeFile(fileName) || lower.endsWith(".yaml") || lower.endsWith(".yml")) {
    return "YAML";
  }
  if (isDockerfile(fileName)) {
    return "Dockerfile";
  }
  if (isEnvFile(fileName)) {
    return "ENV";
  }
  if (lower.endsWith(".json")) {
    return "JSON";
  }
  if (lower.endsWith(".md")) {
    return "Markdown";
  }
  return "纯文本";
}

export const ideaHighlightStyle = HighlightStyle.define([
  { tag: [tags.keyword, tags.operatorKeyword, tags.modifier], color: "#cf8e6d", fontWeight: "600" },
  { tag: [tags.propertyName, tags.attributeName, tags.definition(tags.variableName)], color: "#cf8e6d" },
  { tag: [tags.string, tags.special(tags.string)], color: "#6aab73" },
  { tag: [tags.number, tags.integer, tags.float], color: "#2aacb8" },
  { tag: [tags.bool, tags.null, tags.atom], color: "#cf8e6d" },
  { tag: [tags.variableName, tags.special(tags.variableName)], color: "#c77dbb" },
  { tag: [tags.comment, tags.lineComment, tags.blockComment], color: "#7a7e85", fontStyle: "italic" },
  { tag: [tags.punctuation, tags.separator], color: "#bcbec4" },
  { tag: [tags.url, tags.link], color: "#548af7", textDecoration: "underline" },
]);

export const ideaDarkTheme = EditorView.theme(
  {
    "&": {
      height: "100%",
      backgroundColor: "var(--bg-root)",
      color: "var(--text)",
      fontFamily: "var(--font-mono)",
      fontSize: "13px",
    },
    ".cm-scroller": {
      overflow: "auto",
      fontFamily: "var(--font-mono)",
      lineHeight: "22px",
    },
    ".cm-content": {
      padding: "8px 0",
      caretColor: "#ced0d6",
    },
    ".cm-line": {
      padding: "0 12px 0 8px",
    },
    ".cm-activeLine": {
      backgroundColor: "#26282e",
    },
    ".cm-gutters": {
      backgroundColor: "var(--bg-root)",
      color: "#4b5059",
      borderRight: "1px solid var(--bg-panel)",
    },
    ".cm-lineNumbers .cm-gutterElement": {
      padding: "0 6px 0 10px",
      minWidth: "36px",
      fontSize: "11.5px",
    },
    ".cm-activeLineGutter": {
      backgroundColor: "#26282e",
      color: "#a9b7c6",
    },
    ".cm-foldGutter .cm-gutterElement": {
      padding: "0 2px",
      color: "#6f737a",
      cursor: "pointer",
    },
    ".cm-selectionBackground, &.cm-focused .cm-selectionBackground, ::selection": {
      backgroundColor: "rgba(53, 116, 240, 0.35) !important",
    },
    ".cm-cursor": {
      borderLeftColor: "#ced0d6",
      borderLeftWidth: "2px",
    },
    ".cm-panels": {
      backgroundColor: "var(--bg-panel)",
      color: "var(--text)",
      borderBottom: "1px solid #393b40",
    },
    ".cm-panels.cm-panels-top": {
      borderBottom: "1px solid #393b40",
    },
    ".cm-search": {
      padding: "6px 10px",
      fontSize: "12px",
    },
    ".cm-textfield": {
      backgroundColor: "var(--bg-root)",
      color: "#dfe1e5",
      border: "1px solid #4e5157",
      borderRadius: "4px",
      padding: "3px 6px",
    },
    ".cm-button": {
      backgroundImage: "none",
      backgroundColor: "#313438",
      color: "#dfe1e5",
      border: "1px solid #4e5157",
      borderRadius: "4px",
      padding: "3px 8px",
      cursor: "pointer",
    },
    ".cm-button:hover": {
      backgroundColor: "#35383f",
    },
    ".cm-matchingBracket": {
      backgroundColor: "rgba(87, 150, 92, 0.25)",
      outline: "1px solid rgba(87, 150, 92, 0.65)",
      color: "#f8fafc !important",
    },
    ".cm-searchMatch": {
      backgroundColor: "rgba(217, 163, 74, 0.28)",
      outline: "1px solid rgba(217, 163, 74, 0.6)",
    },
    ".cm-searchMatch.cm-searchMatch-selected": {
      backgroundColor: "rgba(53, 116, 240, 0.45)",
    },
    "&.cm-focused": {
      outline: "none",
    },
    ".cm-dockforge-run-gutter": {
      width: "24px",
    },
  },
  { dark: true },
);

export const ideaSyntaxExtension = syntaxHighlighting(ideaHighlightStyle);

export interface RunGutterCallbacks {
  onComposeAll: () => void;
  onComposeService: (serviceName: string) => void;
  onDockerfileBuild: () => void;
  isBusy: () => boolean;
}

class RunArrowMarker extends GutterMarker {
  constructor(
    readonly action: GutterAction,
    readonly callbacks: RunGutterCallbacks,
  ) {
    super();
  }

  override eq(other: RunArrowMarker): boolean {
    if (this.action.kind !== other.action.kind) return false;
    if (this.action.kind === "compose_service" && other.action.kind === "compose_service") {
      return this.action.serviceName === other.action.serviceName;
    }
    return true;
  }

  override toDOM(): HTMLElement {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "cm-run-marker";
    if (this.action.kind === "compose_all") {
      btn.title = "启动全部 Compose 服务 (up -d)";
      btn.innerHTML = `<svg width="18" height="12" viewBox="0 0 18 12" fill="currentColor" aria-hidden="true"><path d="M1 1.5L8 6L1 10.5V1.5Z"/><path d="M9 1.5L16 6L9 10.5V1.5Z"/></svg>`;
    } else if (this.action.kind === "compose_service") {
      btn.title = `仅启动服务 ${this.action.serviceName}`;
      btn.innerHTML = `<svg width="12" height="12" viewBox="0 0 12 12" fill="currentColor" aria-hidden="true"><path d="M2 1.5L10 6L2 10.5V1.5Z"/></svg>`;
    } else {
      btn.title = "构建 Dockerfile 镜像";
      btn.innerHTML = `<svg width="12" height="12" viewBox="0 0 12 12" fill="currentColor" aria-hidden="true"><path d="M2 1.5L10 6L2 10.5V1.5Z"/></svg>`;
    }
    btn.addEventListener("mousedown", (e) => {
      e.preventDefault();
      e.stopPropagation();
      if (this.callbacks.isBusy()) return;
      if (this.action.kind === "compose_all") {
        this.callbacks.onComposeAll();
      } else if (this.action.kind === "compose_service") {
        this.callbacks.onComposeService(this.action.serviceName);
      } else {
        this.callbacks.onDockerfileBuild();
      }
    });
    return btn;
  }
}

// CodeMirror 的 Text 不可变，同一版本的行号栏和 v-model 可以共用一份字符串。
const documentText = new WeakMap<Text, string>();
export function editorText(doc: Text) {
  let value = documentText.get(doc);
  if (value === undefined) {
    value = doc.toString();
    documentText.set(doc, value);
  }
  return value;
}

export function gutterActionsFor(fileName: string) {
  const runnable = isComposeFile(fileName) || isDockerfile(fileName);
  let previous: Text | undefined;
  let actions = new Map<number, GutterAction>();
  return (doc: Text) => {
    if (runnable && previous !== doc) {
      actions = extractGutterActions(fileName, editorText(doc));
      previous = doc;
    }
    return actions;
  };
}

export function createRunGutter(fileName: string, callbacks: RunGutterCallbacks): Extension {
  const getActions = gutterActionsFor(fileName);
  return gutter({
    class: "cm-dockforge-run-gutter",
    lineMarker(view, line) {
      const actions = getActions(view.state.doc);
      const lineNo = view.state.doc.lineAt(line.from).number;
      const action = actions.get(lineNo);
      return action ? new RunArrowMarker(action, callbacks) : null;
    },
    lineMarkerChange(update) {
      return update.docChanged;
    },
  });
}
