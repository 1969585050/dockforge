<script setup lang="ts">
import { onBeforeUnmount, onMounted, useTemplateRef, watch } from "vue";
import { Compartment, EditorState } from "@codemirror/state";
import { defaultKeymap, history, historyKeymap, indentWithTab, isolateHistory, undo } from "@codemirror/commands";
import { Decoration, EditorView, keymap, lineNumbers } from "@codemirror/view";
import { editorText, ideaDarkTheme, ideaSyntaxExtension, languageForFile } from "../utils/cmSetup";
import type { TextRange } from "../utils/gitMerge";

const props = defineProps<{
  path: string;
  label: string;
  text: string;
  active?: TextRange;
  editable?: boolean;
}>();
const emit = defineEmits<{ edit: [value: string] }>();
const host = useTemplateRef<HTMLElement>("host");
const highlight = new Compartment();
let view: EditorView | undefined;

function markBlock() {
  if (!view) return;
  const range = props.active;
  const doc = view.state.doc;
  if (!range || range.to > doc.length || range.from >= range.to) {
    view.dispatch({ effects: highlight.reconfigure([]) });
    return;
  }
  const start = doc.lineAt(range.from).number;
  const end = doc.lineAt(range.to - 1).number;
  const line = Decoration.line({ class: "conflict-line" });
  const marks = [];
  for (let n = start; n <= end; n++) marks.push(line.range(doc.line(n).from));
  view.dispatch({ effects: [
    highlight.reconfigure(EditorView.decorations.of(Decoration.set(marks))),
    EditorView.scrollIntoView(range.from, { y: "center" }),
  ] });
}

onMounted(() => {
  view = new EditorView({
    parent: host.value!,
    doc: props.text,
    extensions: [
      lineNumbers(), languageForFile(props.path), ideaSyntaxExtension, ideaDarkTheme,
      EditorView.contentAttributes.of({ "aria-label": props.label, spellcheck: "false" }),
      highlight.of([]),
      props.editable ? [
        history(), keymap.of([indentWithTab, ...defaultKeymap, ...historyKeymap]),
        EditorView.updateListener.of(update => {
          if (update.docChanged) emit("edit", editorText(update.state.doc));
        }),
      ] : [EditorState.readOnly.of(true), EditorView.editable.of(false)],
    ],
  });
  markBlock();
});

watch(() => props.text, value => {
  if (!view || editorText(view.state.doc) === value) return;
  view.dispatch({
    changes: { from: 0, to: view.state.doc.length, insert: value },
    annotations: isolateHistory.of("full"),
  });
});
watch(() => [props.active?.from, props.active?.to], markBlock, { flush: "post" });
defineExpose({ undo: () => view && undo(view) });
onBeforeUnmount(() => view?.destroy());
</script>

<template>
  <div ref="host" class="pane" />
</template>

<style scoped>
.pane { min-width: 0; min-height: 0; overflow: hidden; }
.pane :deep(.cm-editor) { font-size: 12px; }
.pane :deep(.cm-line.conflict-line) { background: var(--block-color); }
.pane :deep(.cm-focused) { outline: none; }
</style>
