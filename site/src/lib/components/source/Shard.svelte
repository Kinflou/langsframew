<script lang="ts" generics="T">
	// Loads one version's shard (only when that version is opened).
	import type { Snippet } from 'svelte';
	import { errText, type Source } from '#lib/data.svelte.ts';
	let { src, vi, children }: { src: Source; vi: number; children: Snippet<[T]> } = $props();
	let data = $state<T | null>(null);
	let err = $state('');
	$effect(() => {
		data = null;
		err = '';
		const v = vi;
		src.shard<T>(v).then(
			(d) => v === vi && (data = d),
			(e) => v === vi && (err = errText(e))
		);
	});
</script>

{#if err}<p class="error">{err}</p>{:else if data}{@render children(data)}{:else}<p class="muted">loading…</p>{/if}
