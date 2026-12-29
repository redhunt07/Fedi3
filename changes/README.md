# Changelog fragments

To avoid merge conflicts, a pull request does **not** edit the
`## [Unreleased]` section of `CHANGELOG.md` directly. Instead, for a
user-visible change, add **one new file in this folder**. Because every change
lives in its own file, two pull requests never touch the same lines, so they no
longer conflict or have to be merged one after another.

## Adding a fragment

Create `changes/<short-name>.md`, named after your change so it stays unique,
for example `changes/fix-safari-export.md` or `changes/android-qr-scanner.md`.

Its body is one or more Markdown bullets, written exactly as they should read in
the changelog (plain, user-facing language, in English):

```markdown
- Posts: hashtags and web addresses are now tappable links, and a bold `**word**`
  closed on the next line no longer leaves the asterisks visible.
```

A fragment may open with a single `### Group` heading when the change belongs
under one (for example `### Security`). Its bullets are collected under that
heading, after the ungrouped ones, and fragments that share a heading are merged
under one copy of it:

```markdown
### Security
- SSRF guard on all peer-controlled fetches, with body caps against exhaustion.
```

No date, no version, no `## [Unreleased]` line — the release step adds those.

## What the release step does

When a release is cut, `scripts/assemble_changelog.py release <version>` collects
every fragment in this folder, writes them into `CHANGELOG.md` under a new
`## [X.Y.Z] - DATE` heading (just below the empty `## [Unreleased]` one) and
removes the fragment files. Preview the assembled block any time with:

```sh
python3 scripts/assemble_changelog.py preview
```

CI runs `python3 scripts/assemble_changelog.py check` on every pull request, so a
malformed fragment (empty, a stray merge-conflict marker, or not a bullet) fails
the build.
