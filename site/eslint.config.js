import js from '@eslint/js';
import svelte from 'eslint-plugin-svelte';
import { defineConfig, globalIgnores } from 'eslint/config';
import ts from 'typescript-eslint';

export default defineConfig(
	globalIgnores(['.svelte-kit/', 'build/', 'static/', 'test-results/', 'playwright-report/']),
	js.configs.recommended,
	ts.configs.recommendedTypeChecked,
	svelte.configs.recommended,
	{
		languageOptions: {
			parserOptions: {
				projectService: true,
				tsconfigRootDir: import.meta.dirname,
				extraFileExtensions: ['.svelte']
			}
		},
		rules: {
			// `npm run check` reports undefined names, and knows the DOM's and Svelte's.
			'no-undef': 'off',
			// Maps and Sets here are filled once inside a `$derived`, or followed through `Source.rev`.
			'svelte/prefer-svelte-reactivity': 'off',
			// Links are made with `under()`, which calls `resolve()`; the rule only knows a direct call.
			'svelte/no-navigation-without-resolve': 'off',
			// `{' '}` keeps a space that Svelte would trim at a block's edge.
			'svelte/no-useless-mustaches': 'off'
		}
	},
	{
		files: ['**/*.svelte', '**/*.svelte.ts'],
		languageOptions: { parserOptions: { parser: ts.parser } }
	},
	{
		// ESLint can't resolve a type imported from a `.svelte` file, so these take it for `any`; `npm run check` can.
		files: ['**/*.svelte'],
		rules: {
			'@typescript-eslint/no-redundant-type-constituents': 'off',
			'@typescript-eslint/no-unsafe-argument': 'off',
			'@typescript-eslint/no-unsafe-assignment': 'off',
			'@typescript-eslint/no-unsafe-call': 'off',
			'@typescript-eslint/no-unsafe-member-access': 'off',
			'@typescript-eslint/no-unsafe-return': 'off'
		}
	}
);
