<script lang="ts" generics="K extends Kind">
	// Loads one version's shard (only when that version is opened).
	import type { Snippet } from 'svelte';
	import type { Kind, Shards } from '#lib/dataset.ts';
	import { errText } from '#lib/load.ts';
	import type { Source } from '#lib/source.svelte.ts';
	let { src, vi, children }: { src: Source<K>; vi: number; children: Snippet<[Shards[K]]> } = $props();
	let data = $state<Shards[K] | null>(null);
	let err = $state('');
	$effect(() => {
		data = null;
		err = '';
		const v = vi;
		src.shard(v).then(
			(d) => v === vi && (data = d),
			(e) => v === vi && (err = errText(e))
		);
	});
</script>

{#if err}<p class="error">{err}</p>{:else if data}{@render children(data)}{:else}<p class="muted">loading…</p>{/if}
