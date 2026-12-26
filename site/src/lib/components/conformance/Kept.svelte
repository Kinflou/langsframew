<script lang="ts">
	// The commit a column was measured at, when that isn't its version's.
	import { measuredAt, type Column } from '#lib/conformance.ts';
	import { shortCommit } from '#lib/format.ts';
	import { commitHref } from '#lib/links.ts';

	let { c, vi }: { c: Column; vi: number | null } = $props();
	let commit = $derived(measuredAt(c, vi));
</script>

{#if commit}<a
		class="mono"
		data-testid="kept"
		href={commitHref(c.s.index.repo_url, commit)}
		title="Measured at an earlier commit: this version has no newer result for this column"
	>
		at {shortCommit(commit)}
	</a>{/if}

<style>
	a {
		font-size: 11px;
		font-weight: normal;
	}
</style>
