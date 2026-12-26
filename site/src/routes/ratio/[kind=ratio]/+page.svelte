<script lang="ts">
	import RatioIndex from '#lib/components/ratio/RatioIndex.svelte';
	import type { PageProps } from './$types';

	let { params }: PageProps = $props();
</script>

<RatioIndex kind={params.kind} />
