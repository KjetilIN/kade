# CLAUDE.md

## Creating GitHub issues

- **Repo scope: `KjetilIN/kade` only.** Never create, edit, or otherwise touch issues, project items, or project boards in any other repository or owner, even if explicitly asked. Every `gh issue create` call must include `--repo KjetilIN/kade`.

When asked to create a GitHub issue in this repo:

1. Always use one of the templates in `.github/ISSUE_TEMPLATE/` (`bug_report.md`, `feature_request.md`, `chore.md`) — pick whichever matches the issue. Never create a blank/freeform issue.
2. Prefix the title exactly as the chosen template specifies (`[BUG] `, `[Feature] `, `[Chore] `), and fill in every heading from that template's body.
3. Apply the label from the template's front matter (`bug`, `enhancement`, or `chore`).
4. If the request references another issue by description rather than number (e.g. "the nav bar coloring issue"), never guess the number. Search for it first (`gh issue list --repo KjetilIN/kade --search "<keywords>"`), then confirm with the user which issue was found (its number and title) before including it as a reference (e.g. `#12`) in the body.
5. Every issue needs a Size estimate: `XS`, `S`, `M`, `L`, or `XL`. Judge it from scope — XS/S for a single-file or config-only change, M for a typical feature touching a handful of files, L/XL for larger multi-file or architectural work. Include the proposed size alongside the rest of the draft so the user can adjust it before creation.
6. Every issue must always be assigned to an existing milestone — never create one with no milestone. If it's unclear which milestone a new issue belongs to (e.g. more than one is open and it could plausibly fit either), ask the user rather than guessing. See the Milestones section below for how milestones work in this repo.
7. Render the full issue as it will actually look on GitHub — title, label, size, milestone, and the body with real Markdown headings (not inside a code fence, not summarized) — directly in the chat response, and wait for explicit user confirmation before running `gh issue create`. The user must be able to visually read the finished issue beforehand, not just be told what it will contain.
8. After creating the issue, assign its milestone, add it to the project board, set its status to Backlog, and set its size:
   ```
   gh issue edit <issue-number> --repo KjetilIN/kade --milestone "<milestone-title>"
   gh project item-add 8 --owner KjetilIN --url <issue-url-from-step-7>
   gh project item-edit 8 --owner KjetilIN --url <issue-url-from-step-7> --field "Status" --value "Backlog"
   gh project item-edit 8 --owner KjetilIN --url <issue-url-from-step-7> --field "Size" --value "<XS|S|M|L|XL>"
   ```
   (Project 8 is "Kanban" at https://github.com/users/KjetilIN/projects/8 — the board already used for this repo's issues.)

## Milestones

- **One milestone per issue.** GitHub only allows an issue to belong to a single milestone (confirmed via `gh issue edit --help`) — milestones here form one **linear, sequential track** of project phases, not an overlapping/multi-tag system.
- **Cross-cutting themes go on labels, not milestones.** If something spans multiple issues in a topic-based way (e.g. "customization") rather than a phase-based way, use a label for that — labels can apply to many issues and span multiple milestones freely; milestones can't.
- **A milestone does not need to reach 100% before the next one starts.** Sitting at 90% (or any partial state) while later work is already underway elsewhere is expected, not a problem.
- **Every issue must have a milestone**, per the hard rule in step 6 above — there is no such thing as an issue with no milestone in this repo.
- Current milestones: **"M1: Project Foundations"** (open) — covers all foundational work so far: initial dark UI setup, CI/CD, the project/workspace feature set, the local Docker test database, polish items, and contributor docs. All 14 issues created before this milestone existed were retroactively assigned to it.
- To create a new milestone (there's no dedicated `gh milestone create` subcommand — use the REST API directly):
  ```
  gh api repos/KjetilIN/kade/milestones -f title="<title>" -f state="open"
  ```

## Editing GitHub issues

Editing is currently limited to title and description (body) only — no labels, status, assignees, or other fields unless asked to extend this.

1. Same repo scope rule as above: `--repo KjetilIN/kade` only.
2. Fetch the current title/body first (`gh issue view <number> --repo KjetilIN/kade --json title,body`) so the diff is against the real current content, not an assumption.
3. Render both the current and proposed new title/body as real Markdown directly in the chat response, and wait for explicit user confirmation before running anything.
4. Apply with `gh issue edit <number> --repo KjetilIN/kade --title "..." --body "..."`.

## Showcase media (docs/showcase)

The videos, GIF previews, posters and screenshots in `docs/showcase/` are **rendered, not screen-recorded**. HTML scenes rebuild kade's UI from the real component markup, strings and design tokens, and every number on screen comes from read-only `SELECT`s against the docker sample DB. Videos and GIFs are stored with Git LFS (`.gitattributes`).

- **Prompts:** `docs/showcase/prompts/{long,short}/<id>.md` holds the `/brag` prompt for each video, the queries behind its numbers, a beat sheet and the music settings. To make a new or revised video, edit or add a prompt there and run `/brag` with it.
- **Render sources are not in the repo.** They live in the gitignored local folder `brag-output/showcase-src/`; see its `README.md`. If that folder is gone, the videos can only be regenerated from the prompts.
  - `kit/`: shared CSS, timeline engine (camera, cursor, captions, typing, hook/outro) and diagram builders.
  - `scenes/<id>.html`: one scene per video (`SCENE` config + `renderState(t)`).
  - `tools/build.sh <id> [video|shots|all]`: renders one scene into `docs/showcase/` (MP4, poster, GIF, 2× screenshots). `tools/gallery.py` regenerates `docs/showcase/README.md`.
- **To re-render:** start the sample DB (`docker compose -f docker/docker-compose.yml up -d`), then run `brag-output/showcase-src/tools/build.sh <id>`. It needs Node, Python 3, ffmpeg and a Playwright Chromium; the first run creates `.venv/` and `node_modules/`. Review frames with `node tools/shoot.js scenes/<id>.html stills .work/<id> <t> …`.
- **Rules when rendering:** never write to the DB (read-only queries only); don't invent numbers; don't show the unbuilt Local provider, Connections or Advanced settings pages; check the real component strings before changing a scene.
