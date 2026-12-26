<script lang="ts">
	import RatioPage from '#lib/components/ratio/RatioPage.svelte';
	import type { PageProps } from './$types';

	let { params }: PageProps = $props();
</script>

{#key `${params.kind}/${params.id}`}
	<RatioPage id={params.id} kind={params.kind} />
{/key}
