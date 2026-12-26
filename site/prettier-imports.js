// Prettier gives each name of an import that is too long for one line a line of its own, and has no
// option for it. This fills each line up to the width instead; everything else is Prettier's own.
import { doc } from 'prettier';
import { printers as builtin } from 'prettier/plugins/estree';

const { fill, group, indent, join, line } = doc.builders;
const base = builtin.estree;

/** @type {import('prettier').Printer<import('estree').ImportDeclaration & { importKind?: string }>} */
const printer = {
	...base,
	print(path, options, print, args) {
		const { node } = path;
		if (node.type !== 'ImportDeclaration' || node.attributes?.length) return base.print(path, options, print, args);
		const names = node.specifiers.filter((s) => s.type === 'ImportSpecifier').length;
		if (names < 2) return base.print(path, options, print, args);
		const all = node.specifiers.map((_, i) => print(['specifiers', i]));
		const named = all.slice(-names).map((x, i) => (i < names - 1 ? [x, ','] : x));
		return [
			node.importKind === 'type' ? 'import type ' : 'import ',
			...all.slice(0, -names).flatMap((x) => [x, ', ']),
			group(['{', indent([line, fill(join(line, named))]), line, '}']),
			' from ',
			print('source'),
			';'
		];
	}
};

export const printers = { estree: printer };
