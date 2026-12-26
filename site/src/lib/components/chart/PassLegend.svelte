<script lang="ts">
	// What a `VerdictStrip` of passes and failures shows; the children say the rest.
	import type { Snippet } from 'svelte';

	let { children }: { children: Snippet } = $props();
</script>

<p class="muted small">
	<span class="state"><span class="swatch s-pass"></span>pass</span>
	<span class="state"><span class="swatch s-fail"></span>fail</span>
	<span class="state"><span class="swatch s-none"></span>no verdict</span>
	{@render children()}
</p>
