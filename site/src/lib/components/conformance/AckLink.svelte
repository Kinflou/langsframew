<script lang="ts">
	// The pull request or commit that acknowledged a regression.
	import type { AckEntry } from '#lib/dataset.ts';
	import type { Source } from '#lib/source.svelte.ts';
	import { shortCommit } from '#lib/format.ts';

	let { ack, src }: { ack: AckEntry; src: Source } = $props();
</script>

{#if ack.pr !== null}<a href="{src.index.repo_url}/pull/{ack.pr}">#{ack.pr}</a>{:else}<a
		href="{src.index.repo_url}/commit/{ack.commit}"
	>
		{shortCommit(ack.commit!)}
	</a>{/if}
