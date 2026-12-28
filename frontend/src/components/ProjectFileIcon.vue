<script setup lang="ts">
import { Braces, Container, FileCode2, FileText, Settings2 } from "lucide-vue-next";
import { isComposeFile, isDockerfile, isEnvFile } from "../utils/editorSyntax";
defineProps<{ name: string }>();
</script>

<template>
    <Container v-if="isComposeFile(name) || isDockerfile(name)" :size="15" color="#669bff" />
    <Settings2 v-else-if="isEnvFile(name)" :size="15" color="#afbd8a" />
    <Braces v-else-if="/\.jsonc?$/i.test(name)" :size="15" color="#c4a2ed" />
    <svg v-else-if="/\.md$/i.test(name)" viewBox="0 0 18 14" width="16" height="14" fill="#5995ff">
      <path d="M0 12V2h2.6l2.6 4 2.6-4h2.6v10H8V6l-2.8 4L2.4 6v6zm13.4-10h2v6H18l-3.6 4-3.6-4h2.6z" />
    </svg>
    <FileText v-else-if="/\.(txt|log)$/i.test(name)" :size="15" />
    <FileCode2 v-else :size="15" />
</template>
