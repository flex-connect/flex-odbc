# `.claude/` line-ending normalization — operator draft

- Targets: the 18 CRLF files under `.claude/` in the primary checkout
  (`DEF-2026-12-18-gitattributes-normalize`).
- Status: applied 2026-12-20 (#801, `149ae8f5`); `git ls-files --eol` shows
  every tracked file LF in the index, including `.claude/` (0 non-LF).
- Why: `.gitattributes` now normalizes every text file to LF
  (`* text=auto eol=lf` plus explicit extension rules). The lane renormalized
  every path outside `.claude/`; the 18 CRLF files under `.claude/` remain in
  the primary checkout's working tree and index until the operator runs the
  commands below.

## Commands

Run from the primary checkout root (not a lane worktree), in PowerShell 7:

```powershell
git add --renormalize .claude
git checkout -- .claude
```

`git add --renormalize .claude` re-applies the attributes to the tracked files
under `.claude/` and stages the normalized LF content in the index; it does not
rewrite the working tree. `git checkout -- .claude` copies the staged index
content back to the working tree so the 18 files become LF.

## Warnings

- Run from the primary checkout root; a lane worktree has no CRLF files under
  `.claude/` and its `.claude/` is not the primary checkout's.
- Commit or stash unrelated `.claude/` edits first. `git checkout -- .claude`
  discards unstaged working-tree changes under `.claude/`.
- Do not use `git rm --cached -r .claude && git reset --hard`; `git reset --hard`
  discards working-tree changes repo-wide.

## Verification

```powershell
git ls-files --eol .claude
```

Every tracked text file under `.claude/` should report `i/lf w/lf`; no `crlf`
or `mixed` entries should remain. Then commit the renormalized `.claude/` files
and close `DEF-2026-12-18-gitattributes-normalize`.
