<script lang="ts">
	// A column's axes as tags, e.g. its target; the axis's name on hover.
	let { axes }: { axes: [string, string][] } = $props();
</script>

{#each axes as [k, v] (k)}{' '}<span class="axis" title="{k}: {v}">{v}</span>{/each}

<style>
	.axis {
		font-family: ui-monospace, 'SF Mono', Menlo, monospace;
		font-size: 11px;
		font-weight: normal;
		color: var(--text-secondary);
		border: 1px solid var(--border);
		border-radius: 3px;
		padding: 0 4px;
	}
</style>
