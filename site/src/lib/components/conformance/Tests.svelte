<script lang="ts">
	// A claim's tests, comma-separated: those that ran, ✕ those that failed, and ∅ the catalog's
	// it didn't run (DATA.md "Verdicts"); each linked to its file when its shard says where it is.
	import Code from '#lib/components/shared/Code.svelte';
	import type { Claim, Location } from '#lib/data.svelte.ts';

	let {
		claim,
		locs,
		dash = false
	}: {
		claim: Partial<Pick<Claim, 'proven_by' | 'failing' | 'absent'>> | null | undefined;
		locs?: Record<string, Location>;
		dash?: boolean;
	} = $props();
	let items = $derived([
		...(claim?.proven_by ?? []).map((t) => ({ t, text: t, cls: '' })),
		...(claim?.failing ?? []).map((t) => ({ t, text: `✕ ${t}`, cls: 'failing' })),
		...(claim?.absent ?? []).map((t) => ({ t, text: `∅ ${t}`, cls: 'absent' }))
	]);
</script>

{#if items.length}
	<div class="tests">
		{#each items as x, i (x.cls + x.t)}<span>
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
