<script lang="ts">
	// A verdict's swatch and name, inside a `.state`; `none` is the text when there is no verdict.
	import type { Value } from '#lib/data.svelte.ts';

	let { v, none = 'not listed' }: { v: Value | undefined; none?: string } = $props();
</script>

<span class="swatch s-{v ?? 'none'}"></span>{v ?? none}
