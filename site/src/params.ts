import { defineParams } from '@sveltejs/kit/params';
import { isRatioKind, isSourceKind } from '#lib/kinds.ts';
import { isTableKind } from '#lib/tables.ts';

/** The kinds a route is for: every one, those compared, and those whose page is a chart and a table. */
export const params = defineParams({
	kind: (p) => (isSourceKind(p) ? p : undefined),
	ratio: (p) => (isRatioKind(p) ? p : undefined),
	table: (p) => (isTableKind(p) ? p : undefined)
});
