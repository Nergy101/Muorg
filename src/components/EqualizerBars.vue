<template>
  <div class="eq-bars" aria-hidden="true">
    <div
      v-for="(delay, i) in DELAYS"
      :key="i"
      class="eq-bar"
      :class="props.class"
      :style="{
        animation: `${props.paused ? 'eq-idle 900ms' : 'eq 380ms'} cubic-bezier(0.4,0,0.2,1) ${delay}ms infinite alternate`,
        ...(props.color ? { color: props.color } : {}),
      }"
    />
  </div>
</template>

<script setup lang="ts">
const DELAYS = [0, 160, 80];

/** `paused` switches the bars to a gentle low idle animation (all three bars
    stay low but keep moving) instead of freezing, so a paused track still
    reads as the current one without looking alive. `color` overrides the
    inherited/`class` color per bar (inline style wins over the class). */
const props = defineProps<{ class?: string; paused?: boolean; color?: string }>();
</script>

<style>
/* Deliberately not `scoped`: the animation is applied through an inline
   `:style` binding, which the SFC compiler cannot rewrite, so a scoped
   `@keyframes eq` would be renamed out from under it. The layout rules live
   here too (not as Tailwind utilities in the template) because this component
   sits in the shared ../src tree, which the desktop client's Tailwind scan
   does not cover — utility classes used only here would never be generated
   and the bars would render with zero size. */
.eq-bars {
  display: flex;
  height: 14px;
  align-items: flex-end;
  gap: 2px;
}
.eq-bar {
  width: 3px;
  border-radius: 1px;
  background: currentColor;
}
@keyframes eq {
  from { height: 25%; }
  to { height: 100%; }
}
/* Paused idle: all three bars stay very low but visibly breathing. */
@keyframes eq-idle {
  from { height: 10%; }
  to { height: 22%; }
}
</style>
