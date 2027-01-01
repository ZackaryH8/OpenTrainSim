# Website

The project's website: [React](https://react.dev) with [React Router](https://reactrouter.com). Every
page is written out as plain HTML when it is built, so it needs no server.

```sh
npm install
npm run dev         # http://localhost:5173, changes show at once
npm run typecheck
npm run build       # writes build/client
npm run preview     # shows what was built
```

## Adding a page

1. Write `app/routes/<name>.tsx`.
2. Add it to `app/routes.ts`.
3. Add its address to `prerender` in `react-router.config.ts`, or opening it directly gives a 404.
4. Give it a title and description of its own with `pageMeta`, and add it to `public/sitemap.xml`.
   Link to it with a trailing slash, which is how it is served.

## Keeping it true

- Only say something works if it does. The two lists are at the top of `app/routes/home.tsx`; change
  the date there when you check them.
- The keys in `app/routes/getting-started.tsx` follow the program's Controls page and `VIEWING.md`.
- `app/routes/file-formats.tsx` sums up `tsc-spec/specs/formats/`: change it when a spec changes what a file holds.

## Cloudflare

Hosted as a Worker that only serves files, set up in `wrangler.jsonc`. Connect the repository and set:

| Setting | Value |
|---|---|
| Project name | `opentrainsim` |
| Root directory | `website` |
| Build command | `npm run build` |
| Deploy command | `npx wrangler deploy` |
| Preview (non-production branch) deploy command | `npx wrangler versions upload` |
| Build watch paths | `website/*` |

The domains are in `wrangler.jsonc` and the security headers in `public/_headers`. Link previews and canonical addresses use the domain in
`app/project.ts`.
