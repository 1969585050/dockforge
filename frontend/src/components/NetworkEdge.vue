<script setup lang="ts">
import { computed } from "vue";
import { BaseEdge, EdgeLabelRenderer, getBezierPath, getSmoothStepPath, useVueFlow, type EdgeProps } from "@xyflow/vue";

const props = defineProps<{ edge: EdgeProps; color: string; running: boolean; active: boolean; dim: boolean; gap: number }>();
const { getNode } = useVueFlow();
const curve = computed(() => {
  const { edge } = props;
  const dy = edge.targetY - edge.sourceY;
  if (dy > 0 && dy < 100) return getBezierPath(edge);
  const target = getNode(edge.target);
  if (dy < 100 || !target?.width) return getSmoothStepPath({ ...edge, borderRadius: 9, offset: 18 });
  // 容器跨行时让两段折线在列间空隙汇合，避开上方容器。
  const lane = target.position.x + (edge.targetX < edge.sourceX ? target.width + props.gap / 2 : -props.gap / 2);
  const mid = (edge.sourceY + edge.targetY) / 2;
  const options = { ...edge, borderRadius: 8, offset: 6 };
  const [out] = getSmoothStepPath({ ...options, targetX: lane, targetY: mid, centerY: edge.sourceY + 15 });
  const [into, labelX, labelY] = getSmoothStepPath({ ...options, sourceX: lane, sourceY: mid, centerY: edge.targetY - 15 });
  return [out + " " + into, labelX, labelY] as const;
});
</script>

<template>
  <BaseEdge :id="edge.id" :path="curve[0]" :interaction-width="14"
    :style="{ stroke: color, strokeWidth: active ? 2.4 : 1.6, opacity: active ? 1 : dim ? .13 : .85,
      strokeDasharray: running ? undefined : '5 4' }" />
  <EdgeLabelRenderer v-if="active">
    <div class="edge-action nodrag nopan" :style="{ left: curve[1] + 'px', top: curve[2] + 'px' }">
      <slot />
    </div>
  </EdgeLabelRenderer>
</template>

<style scoped>
.edge-action { position: absolute; transform: translate(-50%, -50%); pointer-events: all; }
</style>
