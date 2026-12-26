# Site

Renders the dataset the collector writes (`static/data/`), as a static
SvelteKit site. Its configuration is in [`vite.config.ts`](vite.config.ts)
(SvelteKit 3 has no `svelte.config.js`).


## Development

Install the dependencies, then run the site:

```sh
npm ci
npm run dev
```

It reads the dataset in `static/data/`. When there is none, `npm run dev`
first writes an example one: every kind of source, two conformance matrices
with grouped features, and a few release cycles of synthetic history (it needs
cargo). `npm run example` rewrites it. For real data, run the
[collector](../crates/langsframew/README.md) into `static/data/` instead.

- `npm run check`: type-check.
- `npm run lint`: ESLint, with the Svelte and type-aware TypeScript rules
  ([`eslint.config.js`](eslint.config.js)); `npm run lint -- --fix` applies the
  fixes it can.
- `npm run format`: Prettier, with [`.prettierrc.yaml`](.prettierrc.yaml).
  CI runs the type-check, the linter and `npm run format:check`.
- `npm run build`: the static site, in `build/`. `BASE_PATH=/<repository>`
  serves it under a path, as GitHub Pages does for a project site;
  `npm run preview` reads the same variable.


## Budget tests

Performance budgets (first paint, initial data, switching versions) on a
synthetic dataset ten times today's size:

```sh
cargo run --release -- synthetic --scale 10 --out static/data
npm run build
npx playwright install chromium
npm run test:budget
```

The same command runs `tests/counts.spec.ts`: a conformance column's chart and
its table header have to count the same features.
