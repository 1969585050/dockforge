<script setup lang="ts">
import type { ReplyTable } from "../utils/aiStream";

defineProps<{ table: ReplyTable; expanded?: boolean }>();
</script>

<template>
  <div class="table-scroll" :class="{ responsive: !expanded && table.rows.length }">
    <table aria-label="AI 回复表格">
      <thead><tr>
        <th v-for="(label, i) in table.headers" :key="i" scope="col" :style="{ textAlign: table.align[i] ?? 'left' }">
          {{ label || '第 ' + (i + 1) + ' 列' }}
        </th>
      </tr></thead>
      <tbody>
        <tr v-for="(row, r) in table.rows" :key="r">
          <td v-for="(cell, i) in row" :key="i" :style="{ '--align': table.align[i] ?? 'left' }">
            <span class="field" aria-hidden="true">{{ table.headers[i] || '第 ' + (i + 1) + ' 列' }}</span>
            <span class="value"><component :is="part.tag" v-for="(part, j) in cell" :key="j">{{ part.text }}</component></span>
          </td>
        </tr>
      </tbody>
    </table>
  </div>
</template>

<style scoped>
.table-scroll { max-width: 100%; min-width: 0; overflow: auto; user-select: text; }
table { width: 100%; border-spacing: 0; text-align: left; font-size: 13px; line-height: 1.55; }
th, td { min-width: 90px; max-width: 330px; padding: 8px 10px; vertical-align: top; overflow-wrap: anywhere; }
th { position: sticky; top: 0; z-index: 1; background: #2b2e34; font-size: 12px; color: #c1c9d6; font-weight: 600; }
td { border-top: 1px solid var(--border); text-align: var(--align); }
tbody tr:nth-child(even) { background: #ffffff04; }
tbody tr:hover { background: #ffffff08; }
.field { display: none; }
.value { white-space: pre-wrap; }
.value:empty::before { content: "—"; color: var(--text-muted); }
strong { color: #f0f2f5; font-weight: 600; }
code { color: #b4d4ff; font: 12px/1.55 var(--font-mono); }
@container reply (max-width: 490px) {
  .responsive table, .responsive tbody, .responsive tr { display: block; }
  .responsive thead { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  .responsive tbody tr { padding: 8px 10px 9px; border-top: 1px solid var(--border); }
  .responsive td { display: grid; grid-template-columns: 30% minmax(0, 1fr); gap: 9px; padding: 2px 0;
    max-width: none; border: 0; font-size: 12.5px; text-align: left; }
  .responsive .field { display: block; font-size: 12px; color: #a0a9b8; }
  .responsive td:first-child { display: block; padding: 0 0 4px; font-weight: 600; color: #e1e8f5; }
  .responsive td:first-child .field { display: none; }
  .responsive td:first-child code { font-weight: 600; }
}
</style>
