// The size, compile and coverage reports of one version, as tables.
import type { Counts, Coverage, Shards } from './dataset.ts';
import { fmtNum, fmtUnit } from './format.ts';

interface Table {
	cols: string[];
	rows: string[][];
	note: string;
}

const count = (c: Counts | undefined) => (c ? `${fmtNum(c.covered)} / ${fmtNum(c.total)}` : '–');
const coverage = (name: string, c: Coverage) => [name, count(c.lines), count(c.functions), count(c.branches)];

export const TABLES: { [K in 'size' | 'compile' | 'coverage']: (s: Shards[K]) => Table } = {
	size(s) {
		// An artifact's own sizes, when it has them, then each target's.
		const all = Object.entries(s.artifacts).flatMap(([name, a]) => [
			...(a.bytes !== undefined || !a.targets ? [{ name, target: '', of: a }] : []),
			...Object.entries(a.targets ?? {}).map(([target, of]) => ({ name, target, of }))
		]);
		const perTarget = all.some((x) => x.target);
		return {
			cols: ['artifact', ...(perTarget ? ['target'] : []), 'bytes', 'gzip'],
			rows: all.map(({ name, target, of }) => [
				name,
				...(perTarget ? [target] : []),
				fmtUnit(of.bytes, 'bytes'),
				fmtUnit(of.gzip_bytes, 'bytes')
			]),
			note: ''
		};
	},
	compile: (s) => ({
		cols: ['crate', 'seconds'],
		rows: [
			['total', fmtUnit(s.total_seconds, 's')],
			...Object.entries(s.units).map(([name, u]) => [name, fmtUnit(u.seconds, 's')])
		],
		note: [s.runner && `runner ${s.runner}`, s.profile && `profile ${s.profile}`].filter(Boolean).join(' · ')
	}),
	coverage: (s) => ({
		cols: ['unit', 'lines', 'functions', 'branches'],
		rows: [coverage('total', s.totals), ...Object.entries(s.units).map(([name, c]) => coverage(name, c))],
		note: ''
	})
};

export const isTableKind = (k: string): k is keyof typeof TABLES => Object.hasOwn(TABLES, k);
