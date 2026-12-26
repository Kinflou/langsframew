<script lang="ts">
	// A small link to a key's file (DATA.md "Locations"), beside the key's own link or name.
	import type { Location } from '#lib/dataset.ts';
	import { locTitle } from '#lib/format.ts';

	let { loc }: { loc?: Location | null } = $props();
</script>

{#if loc}<a class={['file', { unpinned: !loc.pinned }]} href={loc.url} title={locTitle(loc)}>file</a>{/if}

<style>
	.file {
		font-size: 12px;
		color: var(--text-muted);
	}
	.file:hover {
		color: var(--link);
	}
	.unpinned {
		text-decoration-style: dotted;
	}
</style>
