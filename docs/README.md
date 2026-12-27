# MockPilot website

The public website uses Material for MkDocs, matching the documentation layout
of [MockAgents](https://mockagents.github.io/mockagents/). Its source is the
existing Markdown documentation in `docs/src`; `mkdocs.yml` defines the website
navigation and appearance. The original mdBook configuration and chapter list
remain available for existing contributors.

## Website onboarding

The website starts with `index.md`, `quickstart.md`, and `installation.md`.
These pages describe the current source-build workflow and provide a small
HTTP mock example. Configuration and security guides follow them in the
website navigation.

The older `introduction.md` and `getting-started.md` remain in the mdBook, but
are excluded from the website build and search index because their setup and
performance claims need a separate review. `SUMMARY.md` is also excluded from
MkDocs. Preserve these source files and the existing mdBook chapter list when
updating the website. Desktop documentation is labeled **in development** in
the website navigation.

## Preview locally

Run these commands from the repository root with Python 3.12 or newer:

```sh
python -m venv .venv-docs
```

Activate the environment in your shell:

```sh
# macOS / Linux
. .venv-docs/bin/activate
```

```powershell
# Windows PowerShell
.\.venv-docs\Scripts\Activate.ps1
```

Then install the pinned documentation packages and start the preview:

```sh
python -m pip install -r requirements-docs.txt
python -m mkdocs serve
```

Open the local URL printed by MkDocs (normally `http://127.0.0.1:8000`). Changes
to the Markdown, theme stylesheet, or configuration reload the preview.

## Validate a change

```sh
python -m mkdocs build --strict
```

The static website is written to `site/`, which is ignored by Git. A strict
build fails on missing navigation pages, broken internal page links, and broken
anchor links. Preview the home page, a nested guide, search results, the theme
toggle, and the mobile navigation before submitting a change.

The existing mdBook remains buildable independently with mdBook 0.4.40:

```sh
mdbook build docs
```

Its output stays in `docs/book/`, with Introduction as its first chapter.
Existing chapter paths and the chapter list remain unchanged. Add new shared
chapters to both navigation configurations when they should appear in both
versions; the website-specific onboarding pages are not mdBook chapters.

## Publish with GitHub Pages

The workflow in `.github/workflows/docs.yml` builds both formats for pull
requests and uploads review artifacts. Pull requests cannot deploy the website.
Pushes to `main`, or a manual run on `main`, deploy the validated MkDocs output
through the dedicated `github-pages` environment.

Repository setup (once, by a maintainer):

1. Open **Settings → Pages → Build and deployment** in `mockagents/mockpilot`.
2. Set **Source** to **GitHub Actions**.
3. Check the `github-pages` environment's deployment rules allow `main`.
4. After merging the website changes, wait for the **Docs** workflow to pass.
   If no documentation file changed in a later merge, run **Docs** manually
   with `main` selected.

The configured public address is `https://mockagents.github.io/mockpilot/`.
Creating or building the files locally does not publish that address. The
deployment job reports the actual Pages URL after a successful deployment.

The build job has read-only repository access. Only the deployment job receives
`pages: write` and `id-token: write`; it runs only on `main`, and it deploys the
artifact built in the same workflow run. No personal access token is required.

## Website verification (2026-12-27)

Strict MkDocs and mdBook 0.4.40 builds passed. Generated output contains 23
HTML pages; 3,315 local targets and 2,504 anchors were checked with no broken
links or assets. The search index has 321 entries across 22 pages, including
the quickstart and all five protocol guides. Assets and fonts are local.

Browser verification remains pending: the preview server started, but the
connected browser and a separate shell could not reach its local port in this
execution environment. Check desktop/mobile layout, search, the theme toggle,
copy buttons and mobile navigation using the preview command before publishing.
No GitHub deployment or MockPilot runtime qualification was performed.
