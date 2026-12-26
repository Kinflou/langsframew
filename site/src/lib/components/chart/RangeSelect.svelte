<script lang="ts">
	// A chart's range: a cycle (its index), `all`, or `zoom` once the chart was dragged.
	import type { Index } from '#lib/data.svelte.ts';

	let { cycles, value, onpick }: { cycles: Index['cycles']; value: string; onpick: (v: string) => void } = $props();
</script>

<label>
	range
	<select {value} onchange={(e) => onpick(e.currentTarget.value)}>
		{#each cycles as c, ci (c.id)}
			<option value={String(ci)}>
				{c.id === 'unreleased' ? 'unreleased (since the last release)' : `cycle → ${c.id}`}
			</option>
		{/each}
		<option value="all">all history</option>
		{#if value === 'zoom'}<option value="zoom">zoomed</option>{/if}
	</select>
</label>
