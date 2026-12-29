<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { closeBrackets, closeBracketsKeymap } from "@codemirror/autocomplete";
import {
  defaultKeymap,
  history,
  historyKeymap,
  indentWithTab,
  redo,
  selectAll,
  undo,
} from "@codemirror/commands";
import {
  bracketMatching,
  foldGutter,
  foldKeymap,
  indentOnInput,
  indentUnit,
} from "@codemirror/language";
import {
  highlightSelectionMatches,
  openSearchPanel,
  search,
  searchKeymap,
} from "@codemirror/search";
import { EditorState } from "@codemirror/state";
import {
  EditorView,
  highlightActiveLine,
  highlightActiveLineGutter,
  keymap,
  lineNumbers,
} from "@codemirror/view";
import {
  createRunGutter,
  editorText,
  ideaDarkTheme,
  ideaSyntaxExtension,
  languageForFile,
  languageLabelForFile,
  runTargetsFor,
} from "../utils/cmSetup";

const props = defineProps<{
  modelValue: string;
  stackName: string;
  fileName: string;
  disabled?: boolean;
  busy?: boolean;
}>();

const emit = defineEmits<{
  (e: "update:modelValue", value: string): void;
  (e: "save"): void;
  (e: "run-compose-all"): void;
  (e: "run-compose-service", serviceName: string): void;
  (e: "run-dockerfile"): void;
  (e: "cursor-change", payload: { line: number; col: number; language: string; selected: number }): void;
  (
    e: "editor-context-menu",
    payload: { x: number; y: number; serviceName: string | null; hasSelection: boolean },
  ): void;
}>();

const hostEl = ref<HTMLElement | null>(null);
let view: EditorView | null = null;
let syncingFromProp = false;

const getTargets = computed(() => runTargetsFor(props.fileName));
const languageLabel = computed(() => languageLabelForFile(props.fileName));

function emitCursor(line: number, col: number, selected: number) {
  emit("cursor-change", { line, col, language: languageLabel.value, selected });
}

function buildEditorState(doc: string, fileName: string, disabled: boolean): EditorState {
  const saveKeymap = keymap.of([
    {
      key: "Mod-s",
      preventDefault: true,
      run: () => {
        emit("save");
        return true;
      },
    },
  ]);

  return EditorState.create({
    doc,
    extensions: [
      lineNumbers(),
      createRunGutter(getTargets.value, {
        onComposeAll: () => emit("run-compose-all"),
        onComposeService: (svc) => emit("run-compose-service", svc),
        onDockerfileBuild: () => emit("run-dockerfile"),
        isBusy: () => Boolean(props.busy),
      }),
      foldGutter({
        openText: "▾",
        closedText: "▸",
      }),
      highlightActiveLineGutter(),
      highlightActiveLine(),
      history(),
      bracketMatching(),
      closeBrackets(),
      indentOnInput(),
      indentUnit.of("  "),
      search({ top: true }),
      highlightSelectionMatches(),
      languageForFile(fileName),
      ideaSyntaxExtension,
      ideaDarkTheme,
      EditorState.readOnly.of(disabled),
      EditorView.editable.of(!disabled),
      saveKeymap,
      keymap.of([
        indentWithTab,
        ...closeBracketsKeymap,
        ...searchKeymap,
        ...foldKeymap,
        ...historyKeymap,
        ...defaultKeymap,
      ]),
      EditorView.updateListener.of((update) => {
        if (update.selectionSet || update.docChanged) {
          const sel = update.state.selection.main;
          const line = update.state.doc.lineAt(sel.head);
          emitCursor(line.number, sel.head - line.from + 1, Math.abs(sel.to - sel.from));
        }

        if (update.docChanged && !syncingFromProp) {
          emit("update:modelValue", editorText(update.state.doc));
        }
      }),
    ],
  });
}

onMounted(() => {
  if (!hostEl.value) return;
  view = new EditorView({
    state: buildEditorState(props.modelValue, props.fileName, Boolean(props.disabled)),
    parent: hostEl.value,
  });
  emitCursor(1, 1, 0);
});

watch(
  () => [props.stackName, props.fileName, props.disabled],
  () => {
    if (!view) return;
    syncingFromProp = true;
    view.setState(buildEditorState(props.modelValue, props.fileName, Boolean(props.disabled)));
    emitCursor(1, 1, 0);
    syncingFromProp = false;
  },
);

watch(
  () => props.modelValue,
  (next) => {
    if (!view) return;
    const current = view.state.doc;
    if (next === editorText(current)) return;
    syncingFromProp = true;
    view.dispatch({
      changes: { from: 0, to: current.length, insert: next },
    });
    syncingFromProp = false;
  },
);

function handleContextMenu(e: MouseEvent) {
  if (!view) return;
  const hitPos = view.posAtCoords({ x: e.clientX, y: e.clientY });
  const targetPos = hitPos ?? view.state.selection.main.head;
  const lineNo = view.state.doc.lineAt(targetPos).number;
  const serviceName = getTargets.value(view.state.doc).serviceAtLine(lineNo);
  const sel = view.state.selection.main;
  const hasSelection = Math.abs(sel.to - sel.from) > 0;
  emit("editor-context-menu", {
    x: e.clientX,
    y: e.clientY,
    serviceName,
    hasSelection,
  });
}

function openFind() {
  if (!view) return;
  view.focus();
  openSearchPanel(view);
}

function getSelectedText(): string {
  if (!view) return "";
  const sel = view.state.selection.main;
  return view.state.sliceDoc(sel.from, sel.to);
}

function pasteText(text: string) {
  if (!view || props.disabled) return;
  const sel = view.state.selection.main;
  view.dispatch({
    changes: { from: sel.from, to: sel.to, insert: text },
    selection: { anchor: sel.from + text.length },
  });
  view.focus();
}

function undoEdit() {
  if (!view || props.disabled) return;
  view.focus();
  undo(view);
}

function redoEdit() {
  if (!view || props.disabled) return;
  view.focus();
  redo(view);
}

function selectAllText() {
  if (!view) return;
  view.focus();
  selectAll(view);
}

function cutSelection(): string {
  if (!view || props.disabled) return "";
  const sel = view.state.selection.main;
  if (sel.from === sel.to) return "";
  const text = view.state.sliceDoc(sel.from, sel.to);
  view.dispatch({
    changes: { from: sel.from, to: sel.to, insert: "" },
    selection: { anchor: sel.from },
  });
  view.focus();
  return text;
}

defineExpose({
  openFind,
  getSelectedText,
  pasteText,
  undoEdit,
  redoEdit,
  selectAllText,
  cutSelection,
});

onBeforeUnmount(() => {
  if (view) {
    view.destroy();
    view = null;
  }
});
</script>

<template>
  <div ref="hostEl" class="idea-cm-host" @contextmenu.prevent="handleContextMenu" />
</template>
