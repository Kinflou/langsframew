<script lang="ts">
	// What a page of a matrix lacks: the sources not published yet, and what didn't load.
	import LoadErrors from '#lib/components/shared/LoadErrors.svelte';
	import type { Unpublished } from '#lib/dataset.ts';
	import type { Source } from '#lib/source.svelte.ts';

	let { unpublished, failed, srcs }: { unpublished: Unpublished[]; failed: string[]; srcs: Source[] } = $props();
</script>

{#each unpublished as u (u.id)}
	<p class="muted">{u.title}: not published yet ({u.reason})</p>
{/each}
{#each failed as f (f)}<p class="error">{f}</p>{/each}
<LoadErrors {srcs} />
