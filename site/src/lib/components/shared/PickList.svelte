<script lang="ts">
	// The versions of an N-versions view, `?v=`: each can be removed, and others added, in the items' order.
	import { itemLabel, type PickItem } from '#lib/pick.ts';
	import type { UrlState } from '#lib/url.svelte.ts';
	import VersionPicker from './VersionPicker.svelte';

	let { items, keys, url }: { items: PickItem[]; keys: string[]; url: UrlState } = $props();

	const show = (want: Set<string>) =>
		url.set({ v: items.flatMap((i) => (want.has(i.key) ? [i.key] : [])).join(',') || null });
	function allReleases() {
		const releases = items.filter((i) => i.release);
		show(new Set((releases.length ? releases : items.slice(-1)).map((i) => i.key)));
	}
</script>

<div class="row">
	<button onclick={allReleases}>all releases</button>
	<span>add</span>
	<VersionPicker name="add" {items} value={null} onpick={(k) => show(new Set([...keys, k]))} />
	{#each items.filter((i) => keys.includes(i.key)) as i (i.key)}
		<span class="chip">
			{itemLabel(i)}
			<button aria-label="remove {itemLabel(i)}" onclick={() => show(new Set(keys.filter((k) => k !== i.key)))}>
				×
			</button>
		</span>
	{/each}
</div>

<style>
	.chip {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		padding: 0 0 0 8px;
		border: 1px solid var(--border);
		border-radius: 12px;
		font-size: 12px;
	}
	.chip button {
		border: 0;
		padding: 0 6px;
		background: transparent;
	}
</style>
