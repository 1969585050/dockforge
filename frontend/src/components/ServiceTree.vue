<script setup lang="ts">
import { computed, toRefs } from "vue";
import { useWorkspaceState } from "../composables/useWorkspaceState";
import { Box, ChevronDown, ChevronRight, HardDrive, Layers, LayoutGrid, Network, Server } from "lucide-vue-next";
import type { ContainerInfo, DockerOverview, DockerView, ServiceSelection, SidebarSectionsState, StackSummary } from "../types/dockforge";
import type { ContextMenuTarget } from "../utils/contextMenu";
import { groupContainersByProject } from "../utils/grouping";
import ContainerIndicator from "./ContainerIndicator.vue";

const props = defineProps<{
  overview: DockerOverview;
  stacks?: StackSummary[];
  selected: ServiceSelection;
  menuProject?: string;
}>();
const sections = defineModel<SidebarSectionsState>("sections", { required: true });
const emit = defineEmits<{
  select: [item: ServiceSelection];
  openView: [view: DockerView];
  locate: [project: string];
  stopProject: [project: string];
  contextMenu: [payload: { x: number; y: number; target: ContextMenuTarget }];
}>();

type Resource = Exclude<ServiceSelection, { kind: "compose" } | null>;
interface TreeItem {
  label: string;
  selection: Resource;
  target: ContextMenuTarget;
}

const { dockerExpanded, expandedProjects } = toRefs(useWorkspaceState());

function containerItem(container: ContainerInfo): TreeItem {
  return {
    label: container.name,
    selection: { kind: "container", id: container.id },
    target: { kind: "container", container },
  };
}

const groups = computed(() => {
  const { containers, images, networks, volumes } = props.overview;
  const managed = props.stacks?.filter(stack => stack.composeFiles.length).map(stack => stack.name);
  const projects = groupContainersByProject(containers, managed).filter((group) => group.isCompose);
  return [
    ...projects.map((group) => ({
      key: group.key, label: `Compose: ${group.label}`, project: group.label, icon: LayoutGrid,
      running: group.runningCount > 0,
      state: !props.overview.connected ? "未连接" : group.runningCount ? "运行中" : "已停止",
      count: `${group.runningCount}/${group.containers.length}`,
      items: group.containers.map(containerItem),
    })),
    {
      key: "containers", label: "容器", icon: Box,
      items: containers.map(containerItem),
    },
    {
      key: "images", label: "镜像", icon: Layers,
      items: images.map((image): TreeItem => ({
        label: image.repoTags[0] || image.shortId,
        selection: { kind: "image", id: image.id },
        target: { kind: "image", image },
      })),
    },
    {
      key: "networks", label: "网络", icon: Network,
      items: networks.map((network): TreeItem => ({
        label: network.name,
        selection: { kind: "network", id: network.id },
        target: { kind: "network", network },
      })),
    },
    {
      key: "volumes", label: "卷", icon: HardDrive,
      items: volumes.map((volume): TreeItem => ({
        label: volume.name,
        selection: { kind: "volume", name: volume.name },
        target: { kind: "volume", volume },
      })),
    },
  ] as const;
});

type Group = (typeof groups.value)[number];

function isExpanded(group: Group) {
  return "project" in group ? expandedProjects.value.includes(group.project) : sections.value[group.key];
}

function toggle(group: Group) {
  if ("project" in group) {
    const projects = expandedProjects.value;
    const index = projects.indexOf(group.project);
    if (index >= 0) projects.splice(index, 1);
    else projects.push(group.project);
  } else {
    sections.value = { ...sections.value, [group.key]: !sections.value[group.key] };
  }
}

function openGroup(group: Group) {
  if ("project" in group) return emit("select", { kind: "compose", project: group.project });
  if (group.key === "images" || group.key === "networks") {
    emit("openView", group.key);
    if (!isExpanded(group)) toggle(group);
  } else toggle(group);
}

function resourceKey(item: Resource): string {
  return item.kind === "volume" ? item.name : item.id;
}

function isSelected(item: Resource) {
  const selected = props.selected;
  return selected?.kind === item.kind && resourceKey(selected) === resourceKey(item);
}

function openMenu(event: MouseEvent, item: TreeItem) {
  emit("select", item.selection);
  emit("contextMenu", { x: event.clientX, y: event.clientY, target: item.target });
}

function projectMenu(event: MouseEvent, group: Group) {
  if (!("project" in group)) return;
  event.preventDefault();
  emit("contextMenu", { x: event.clientX, y: event.clientY, target: { kind: "compose", project: group.project } });
}
</script>

<template>
  <aside class="services-tree" aria-label="Docker 资源">
    <button class="services-tree-row" :aria-expanded="dockerExpanded" @click="dockerExpanded = !dockerExpanded">
      <component :is="dockerExpanded ? ChevronDown : ChevronRight" :size="13" />
      <Server :size="14" class="docker-icon" />
      <span class="services-tree-text">Docker</span>
      <span class="dot" :class="overview.connected ? 'ok' : 'err'" />
    </button>
    <div v-if="dockerExpanded" class="services-tree-children">
      <div v-for="group in groups" :key="group.key">
        <div
          class="services-tree-row"
          :class="{ active: 'project' in group && selected?.kind === 'compose' && selected.project === group.project }"
          :data-menu-target="'project' in group && menuProject === group.project"
          @contextmenu="projectMenu($event, group)"
          @keydown.f4.exact.prevent="'project' in group && emit('locate', group.project)"
          @keydown.ctrl.f2.exact.prevent="'project' in group && group.running && emit('stopProject', group.project)"
        >
          <button
            class="services-tree-caret"
            :aria-label="group.label"
            :aria-expanded="isExpanded(group)"
            @click="toggle(group)"
          >
            <component :is="isExpanded(group) ? ChevronDown : ChevronRight" :size="13" />
          </button>
          <button
            class="services-tree-label"
            :aria-haspopup="'project' in group ? 'menu' : undefined"
            :aria-keyshortcuts="'project' in group ? 'F4 Control+F2' : undefined"
            :title="'project' in group ? group.label + ' · ' + group.state + ' · 双击定位 Compose 文件'
              : group.key === 'images' ? '查看全部镜像' : group.key === 'networks' ? '查看网络拓扑' : group.label"
            @dblclick="'project' in group && emit('locate', group.project)"
            @click="openGroup(group)"
          >
            <component :is="group.icon" :size="13" :class="{ 'compose-running': 'running' in group && group.running }" />
            <span class="services-tree-text">{{ group.label }}</span>
            <span class="tree-count">{{ 'count' in group ? group.count : group.items.length }}</span>
          </button>
        </div>
        <div v-if="isExpanded(group)" class="services-tree-children">
          <button
            v-for="item in group.items"
            :key="resourceKey(item.selection)"
            class="services-tree-row"
            :class="{ active: isSelected(item.selection) }"
            :title="item.label"
            @click="emit('select', item.selection)"
            @contextmenu.prevent="openMenu($event, item)"
          >
            <ContainerIndicator v-if="item.target.kind === 'container'" :container="item.target.container" />
            <component v-else :is="group.icon" :size="12" />
            <span class="services-tree-text">{{ item.label }}</span>
            <span v-if="item.target.kind === 'container' && item.target.container.health" class="tree-count">
              {{ item.target.container.health === "healthy" ? "正常" : item.target.container.health }}
            </span>
          </button>
          <div v-if="!group.items.length" class="services-tree-empty">
              {{ !overview.connected ? "未连接" : 'project' in group ? "暂无容器" : `暂无${group.label}` }}
          </div>
        </div>
      </div>
    </div>
  </aside>
</template>
