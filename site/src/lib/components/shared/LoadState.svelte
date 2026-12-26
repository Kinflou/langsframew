<script lang="ts">
	// That it is still loading, or why it didn't load; nothing once it has.
	import type { Loading } from '#lib/loading.svelte.ts';

	let { of }: { of: Loading<unknown> } = $props();
</script>

{#if of.err}<p class="error">{of.err}</p>{:else if of.value === null}<p class="muted">loading…</p>{/if}
