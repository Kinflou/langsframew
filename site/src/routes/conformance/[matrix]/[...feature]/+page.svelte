<script lang="ts">
	import FeaturePage from '#lib/components/conformance/FeaturePage.svelte';
	import type { PageProps } from './$types';

	let { params }: PageProps = $props();
	// A rest parameter keeps the trailing slash.
	let feature = $derived(params.feature.replace(/\/$/, ''));
</script>

{#key `${params.matrix}/${feature}`}
	<FeaturePage matrix={params.matrix} {feature} />
{/key}
