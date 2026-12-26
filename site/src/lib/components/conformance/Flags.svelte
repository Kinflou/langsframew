<script lang="ts">
	// The marks of a claim's flags (DATA.md "Verdicts"), each titled with what it says.
	import { FLAGS, isFlag } from '#lib/data.svelte.ts';

	let { flags }: { flags: string[] } = $props();
</script>

{#each flags.filter(isFlag) as f (f)}<span class="flag f-{f}" title="{f}: {FLAGS[f].text}" aria-label={f}>
		{FLAGS[f].glyph}
	</span>{/each}
