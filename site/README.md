# Site

Renders the dataset the collector writes (`static/data/`), as a static
SvelteKit site. Its configuration is in [`vite.config.ts`](vite.config.ts)
(SvelteKit 3 has no `svelte.config.js`).


## Development

Install the dependencies, with a dataset in `static/data/` (see the
[collector](../crates/langsframew/README.md)):

```sh
npm ci
```

Then run the site:

```sh
npm run dev
```

- `npm run check`: type-check.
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
