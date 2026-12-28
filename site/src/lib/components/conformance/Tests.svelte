<script lang="ts">
	// A claim's tests, comma-separated, each linked to its file when its shard says where it is.
	import Code from '#lib/components/shared/Code.svelte';
	import { testsOf, type Tested } from '#lib/conformance.ts';
	import type { Location } from '#lib/dataset.ts';

	let { claim, locs, dash = false }: { claim: Tested; locs?: Record<string, Location>; dash?: boolean } = $props();
	let items = $derived(testsOf(claim));
</script>

{#if items.length}
	<div class="tests">
		{#each items as x, i (x.t)}<span>
				<Code text={x.text} cls={x.cls} loc={locs?.[x.t]} />{#if i < items.length - 1},{/if}
			</span>{/each}
	</div>
{:else if dash}<span class="muted">–</span>{/if}

<style>
	.tests {
		display: flex;
		flex-wrap: wrap;
		gap: 2px 6px;
		font-size: 12px;
	}
</style>
