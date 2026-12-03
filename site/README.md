# Ipse website

The public site, a single static page: `index.html` with its screenshots in `img/`, in English and French, light and dark. No build step.

The page follows `docs/design/charter.md`: one red thread runs down it, and each chapter is a knot with one idea and one live demo (the hero conversation, a proposal to accept or refuse, the rights switches). The knot of the chapter in view fills; the last one, the download, is always filled. English is the text in the HTML; the French strings sit in the `FR` object of the page's script.

- **Published** by `.github/workflows/pages.yml` on every push to `main` that touches `site/`.
- **Visits** are counted by [GoatCounter](https://www.goatcounter.com), without cookies; the script tag sits in the page's `<head>`.
- **Trailer** in `video/`: `trailer-en.mp4` and `trailer-fr.mp4` (1080p H.264, about 1 min, `faststart`), each with a poster `.webp`; the page picks the file of its language and plays it in a dialog, only when the visitor asks. The short loop in the README is `docs/images/trailer.gif`.
- **Domain**: https://getipse.com, served by a Cloudflare Worker with static assets, configured in `wrangler.jsonc` at the root of the repository. Workers Builds deploys `main` on every push and builds a preview for other branches; `.assetsignore` keeps this README off the site. `og:image`, `og:url`, the canonical link, `robots.txt` and `sitemap.xml` name it. `_headers` sets response headers on Cloudflare; other hosts ignore it. A copy stays on GitHub Pages at `loren844.github.io/ipse`.
- **Language**: English by default, French when the browser prefers it; `?lang=fr` or `?lang=en` forces one, and the choice is remembered.
- **Downloads** link to the installers of the latest release, read from the GitHub API when the page loads; without it they lead to the release page. GoatCounter counts the clicks as `download-*` events.
- **Sharing image** `og.png` (1200 × 630).
- **Fonts** in `fonts/` (Bricolage Grotesque and Atkinson Hyperlegible Next, SIL Open Font License, from Fontsource): the page asks nothing of Google.
- **On a phone** the main button shares the link instead of offering a download.
- **404.html** is the page for a missing address.

To preview, open `index.html` in a browser.
