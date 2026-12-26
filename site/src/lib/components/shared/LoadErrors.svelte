<script lang="ts">
	// What didn't load of the sources, and why.
	import type { Source } from '#lib/source.svelte.ts';

	let { srcs }: { srcs: Source[] } = $props();
</script>

{#each srcs as s (s.index.id)}
	{#each s.errors as [path, why] (path)}<p class="error">{s.index.title}: {why}</p>{/each}
{/each}
