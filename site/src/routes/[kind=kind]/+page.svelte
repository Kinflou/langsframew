<script lang="ts">
	import KindIndex from '#lib/components/source/KindIndex.svelte';
	import type { PageProps } from './$types';

	let { params }: PageProps = $props();
</script>

<KindIndex kind={params.kind} />
