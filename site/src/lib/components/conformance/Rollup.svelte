<script lang="ts">
	// How many of a column's features have each verdict, as a bar, and how many are proven.
	import { provenOf, totalOf } from '#lib/conformance.ts';
	import { VERDICT_FILL } from './VerdictHistory.svelte';

	let { tally }: { tally: Map<string, number> } = $props();
</script>

<span class="rollup" title={[...tally].map(([k, v]) => `${v} ${k === 'none' ? 'not listed' : k}`).join(', ')}>
	<span class="bar">
		{#each Object.entries(VERDICT_FILL) as [k, fill] (k)}{#if tally.get(k)}<i
					class={{ regressed: k === 'regressed' }}
					style:background={fill}
					style:flex-grow={tally.get(k)}
				></i>{/if}{/each}
	</span>
	{provenOf(tally)}/{totalOf(tally)}
</span>

<style>
	.rollup {
		display: inline-grid;
		gap: 3px;
		justify-items: center;
		font-size: 11px;
		font-weight: normal;
		color: var(--text-muted);
		font-variant-numeric: tabular-nums;
	}
	.bar {
		display: flex;
		gap: 1px;
		width: 96px;
		height: 8px;
		border-radius: 2px;
		overflow: hidden;
		background: var(--grid);
	}
	.bar i {
		flex-basis: 0;
	}
	/* Ringed as its tile is: unsupported is the same red. */
	.bar .regressed {
		border: 2px solid var(--warning);
	}
</style>
