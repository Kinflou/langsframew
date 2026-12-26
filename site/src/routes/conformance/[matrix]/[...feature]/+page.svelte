<script lang="ts">
	import { page } from '$app/state';
	import FeaturePage from '#lib/components/conformance/FeaturePage.svelte';
	let matrix = $derived(page.params.matrix ?? '');
	// A rest parameter keeps the trailing slash.
	let feature = $derived((page.params.feature ?? '').replace(/\/$/, ''));
</script>

{#key `${matrix}/${feature}`}
	<FeaturePage {matrix} {feature} />
{/key}
